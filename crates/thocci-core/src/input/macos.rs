//! macOS global keyboard capture via a listen-only `CGEventTap`.
//!
//! Requires Input Monitoring / Accessibility permission in System Settings ->
//! Privacy & Security. Ignores key auto-repeat and delivers both key press and
//! key release events (including modifier transitions via `FlagsChanged`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use core_foundation::runloop::{kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFRunLoop};
use core_graphics::event::{
    CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
    CallbackResult, EventField,
};

use crate::input::{KeyCallback, KeyEvent, KeyEventKind, KeyListener, MacosModifierState};
use crate::keymap;
use crate::{Error, Result};

pub struct MacosTapListener {
    stop: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    visual_callback: Option<KeyCallback>,
}

impl MacosTapListener {
    pub fn broadcast(callback: KeyCallback) -> Self {
        let mut listener = Self::new();
        listener.visual_callback = Some(callback);
        listener
    }
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            healthy: Arc::new(AtomicBool::new(false)),
            thread: None,
            visual_callback: None,
        }
    }
}

impl KeyListener for MacosTapListener {
    fn start(&mut self, on_key: KeyCallback) -> Result<()> {
        self.stop.store(false, Ordering::Release);
        let stop = Arc::clone(&self.stop);
        let healthy = Arc::clone(&self.healthy);
        let visual_callback = self.visual_callback.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();

        let handle = thread::Builder::new()
            .name("thocci-cgevent".to_owned())
            .spawn(move || tap_thread(on_key, stop, healthy, visual_callback, ready_tx))
            .map_err(|err| Error::new(format!("Could not spawn macOS event tap thread: {err}")))?;

        match ready_rx.recv() {
            Ok(Ok(())) => {
                self.thread = Some(handle);
                Ok(())
            }
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err(Error::new("macOS event tap thread exited unexpectedly"))
            }
        }
    }

    fn is_healthy(&self) -> bool {
        self.healthy.load(Ordering::Acquire)
    }

    fn stop(&mut self) {
        self.healthy.store(false, Ordering::Release);
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MacosTapListener {
    fn drop(&mut self) {
        self.stop();
    }
}

fn tap_thread(
    on_key: KeyCallback,
    stop: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
    visual_callback: Option<KeyCallback>,
    ready_tx: mpsc::Sender<Result<()>>,
) {
    let callback_health = Arc::clone(&healthy);
    let modifier_state = Arc::new(Mutex::new(MacosModifierState::new()));
    let cb_mods = Arc::clone(&modifier_state);
    let cb = on_key;
    let audio = cb.clone();
    let visual = visual_callback.clone();
    let both: KeyCallback = Arc::new(move |event| {
        audio(event);
        if let Some(visual) = &visual {
            visual(event);
        }
    });

    let tap = match CGEventTap::new(
        CGEventTapLocation::HID,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::ListenOnly,
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
        ],
        move |_proxy, etype, event| {
            if matches!(
                etype,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                callback_health.store(false, Ordering::Release);
                return CallbackResult::Keep;
            }
            if matches!(etype, CGEventType::FlagsChanged) {
                if event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID) == 0 {
                    let key =
                        event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
                    if let (Some(visual), Some(ev)) = (
                        &visual_callback,
                        crate::input::macos_visual_modifier(key, event.get_flags().bits()),
                    ) {
                        visual(ev);
                    }
                }
                handle_event(etype, event, &cb_mods, &cb);
            } else {
                handle_event(etype, event, &cb_mods, &both);
            }
            CallbackResult::Keep
        },
    ) {
        Ok(tap) => tap,
        Err(()) => {
            let _ = ready_tx.send(Err(Error::new(
                "Could not create macOS keyboard event tap. Grant Input Monitoring / Accessibility access in System Settings -> Privacy & Security.",
            )));
            return;
        }
    };

    let Ok(source) = tap.mach_port().create_runloop_source(0) else {
        let _ = ready_tx.send(Err(Error::new("Could not create CFRunLoopSource")));
        return;
    };

    let run_loop = CFRunLoop::get_current();
    // SAFETY: `kCFRunLoopCommonModes` is a CoreFoundation constant string.
    run_loop.add_source(&source, unsafe { kCFRunLoopCommonModes });
    tap.enable();

    log::info!("macOS CGEventTap keyboard listener active");
    healthy.store(true, Ordering::Release);
    let _ = ready_tx.send(Ok(()));

    while !stop.load(Ordering::Acquire) {
        // SAFETY: `kCFRunLoopDefaultMode` is a CoreFoundation constant string.
        unsafe {
            CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, Duration::from_millis(100), false);
        }
    }
}

fn handle_event(
    etype: CGEventType,
    event: &core_graphics::event::CGEvent,
    modifier_state: &Mutex<MacosModifierState>,
    on_key: &KeyCallback,
) {
    // Ignore software-synthesized keyboard events posted by user-space apps
    // (such as trackpad zoom/gesture utilities). Physical HID keyboards always
    // report source PID 0.
    if event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID) != 0 {
        return;
    }

    let raw_key = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
    let Ok(mac_key) = u16::try_from(raw_key) else {
        return;
    };

    match etype {
        CGEventType::KeyDown => {
            if event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0 {
                return;
            }
            emit_if_mapped(mac_key, KeyEventKind::Down, on_key);
        }
        CGEventType::KeyUp => {
            emit_if_mapped(mac_key, KeyEventKind::Up, on_key);
        }
        CGEventType::FlagsChanged => {
            let current = event.get_flags().bits();
            let key_event = {
                let mut state = modifier_state.lock().unwrap_or_else(|e| e.into_inner());
                state.process(mac_key, current)
            };
            if let Some(ev) = key_event {
                on_key(ev);
            }
        }
        _ => {}
    }
}

fn emit_if_mapped(mac_key: u16, kind: KeyEventKind, on_key: &KeyCallback) {
    if let Some(linux_code) = keymap::macos_to_linux(mac_key) {
        if !keymap::is_ignored(linux_code) {
            on_key(KeyEvent {
                code: linux_code,
                kind,
            });
        }
    }
}
