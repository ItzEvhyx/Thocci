//! Opt-in visual-only keyboard service. No audio, text, history, files of input, or network.
//! One capture listener is owned by this service, independent of the external audio daemon.
use crate::prefs::{self, FloatingKeyboardLayout};
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, Emitter, Wry};

#[cfg(target_os = "macos")]
pub const ACK_VERSION: u32 = 1;

fn validate_toggle_source(label: &str, acknowledged: bool) -> Result<(), String> {
    match label {
        "main" => Ok(()),
        "quick-actions" if !acknowledged => Ok(()),
        "quick-actions" => {
            Err("Acknowledge the experimental feature in application settings.".into())
        }
        _ => Err("Open application settings or Quick Actions to change this feature.".into()),
    }
}

#[tauri::command]
pub async fn set_floating_keyboard(
    app: AppHandle<Wry>,
    window: tauri::WebviewWindow<Wry>,
    enabled: bool,
    acknowledged: bool,
) -> Result<prefs::UiPrefs, String> {
    validate_toggle_source(window.label(), acknowledged)?;
    #[cfg(target_os = "macos")]
    {
        let saved = prefs::load_prefs();
        if enabled && saved.floating_keyboard_ack_version < ACK_VERSION && !acknowledged {
            return Err("Acknowledge the experimental feature disclaimer first.".into());
        }
        if enabled && acknowledged && saved.floating_keyboard_ack_version < ACK_VERSION {
            let (acknowledged_prefs, _) = prefs::update_prefs(|p| {
                p.floating_keyboard_ack_version = ACK_VERSION;
                Ok(())
            })?;
            let _ = app.emit("thocci://prefs-changed", &acknowledged_prefs);
        }
        macos::set_enabled(&app, enabled).await?;
        let saved = prefs::update_prefs(|p| {
            p.floating_keyboard = enabled;
            p.floating_keyboard_session_active = enabled;
            if acknowledged {
                p.floating_keyboard_ack_version = ACK_VERSION;
            }
            Ok(())
        });
        match saved {
            Ok((saved, _)) => {
                let _ = app.emit("thocci://prefs-changed", &saved);
                Ok(saved)
            }
            Err(e) => {
                let _ = macos::set_enabled(&app, false).await;
                Err(e)
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, enabled, acknowledged);
        Err("Floating keyboard is currently available on macOS.".into())
    }
}

#[tauri::command]
pub fn floating_keyboard_ready(
    app: AppHandle<Wry>,
    window: tauri::WebviewWindow<Wry>,
) -> Result<(), String> {
    if window.label() != "floating-keyboard" {
        return Err("Invalid overlay window.".into());
    }
    #[cfg(target_os = "macos")]
    {
        app.state::<macos::Service>()
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ready = true;
    }
    let _ = app;
    Ok(())
}

#[derive(Clone, serde::Serialize)]
pub struct LayoutState {
    pub layout: FloatingKeyboardLayout,
    pub positioning: bool,
    pub revision: u64,
}

#[tauri::command]
pub fn floating_keyboard_layout(app: AppHandle<Wry>) -> LayoutState {
    #[cfg(target_os = "macos")]
    {
        macos::layout_state(&app)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        LayoutState {
            layout: prefs::load_prefs().floating_keyboard_layout,
            positioning: false,
            revision: 0,
        }
    }
}

#[tauri::command]
pub fn configure_floating_keyboard(
    app: AppHandle<Wry>,
    window: tauri::WebviewWindow<Wry>,
    size_percent: u16,
    follow_cursor: bool,
    persist: bool,
) -> Result<LayoutState, String> {
    if window.label() != "main" {
        return Err("Open application settings to customize the keyboard.".into());
    }
    let saved_layout = prefs::load_prefs().floating_keyboard_layout;
    #[cfg(target_os = "macos")]
    let state = macos::configure(&app, saved_layout, size_percent, follow_cursor)?;
    #[cfg(not(target_os = "macos"))]
    let state = LayoutState {
        layout: FloatingKeyboardLayout {
            size_percent,
            follow_cursor,
            ..saved_layout
        }
        .sanitized(),
        positioning: false,
        revision: 0,
    };
    if persist {
        let (saved, _) = prefs::update_prefs(|p| {
            p.floating_keyboard_layout = state.layout.clone();
            Ok(())
        })?;
        let _ = app.emit("thocci://prefs-changed", saved);
    }
    Ok(state)
}

#[tauri::command]
pub fn position_floating_keyboard(
    app: AppHandle<Wry>,
    window: tauri::WebviewWindow<Wry>,
    positioning: bool,
) -> Result<LayoutState, String> {
    if window.label() != "main" && !(window.label() == "floating-keyboard" && !positioning) {
        return Err("Open application settings to position the keyboard.".into());
    }
    #[cfg(target_os = "macos")]
    {
        let state = macos::position(&app, positioning)?;
        let (saved, _) = prefs::update_prefs(|p| {
            p.floating_keyboard_layout = state.layout.clone();
            Ok(())
        })?;
        let _ = app.emit("thocci://prefs-changed", saved);
        Ok(state)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, positioning);
        Err("Positioning is available in the macOS desktop app.".into())
    }
}

#[tauri::command]
pub async fn drag_floating_keyboard(
    app: AppHandle<Wry>,
    window: tauri::WebviewWindow<Wry>,
    phase: String,
    x_ratio: f64,
    y_ratio: f64,
) -> Result<(), String> {
    if window.label() != "floating-keyboard"
        || !x_ratio.is_finite()
        || !y_ratio.is_finite()
        || !(0.0..=1.0).contains(&x_ratio)
        || !(0.0..=1.0).contains(&y_ratio)
    {
        return Err("Invalid keyboard drag.".into());
    }
    #[cfg(target_os = "macos")]
    {
        // Native cursor queries and drag completion run on AppKit's main thread.
        // Await completion so Done cannot persist a position before the final mouse-up.
        let (tx, rx) = std::sync::mpsc::channel();
        let drag_app = app.clone();
        app.run_on_main_thread(move || {
            let _ = tx.send(macos::drag(&drag_app, &phase, x_ratio, y_ratio));
        })
        .map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn_blocking(move || rx.recv().map_err(|e| e.to_string()))
            .await
            .map_err(|e| e.to_string())??
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, phase);
        Err("Positioning requires macOS.".into())
    }
}

pub fn startup(app: &AppHandle<Wry>) {
    let p = prefs::load_prefs();
    if p.floating_keyboard_session_active {
        // An unclean exit while active is evidence of a possible overlay crash.
        let _ = prefs::update_prefs(|p| {
            p.recover_floating_keyboard();
            Ok(())
        });
        return;
    }
    #[cfg(target_os = "macos")]
    if p.floating_keyboard && p.floating_keyboard_ack_version >= ACK_VERSION {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let marker = prefs::update_prefs(|p| {
                p.floating_keyboard_session_active = true;
                Ok(())
            });
            if marker.is_err() || macos::set_enabled(&app, true).await.is_err() {
                fail(&app);
            }
        });
    }
    let _ = app;
}

#[cfg(target_os = "macos")]
fn fail(app: &AppHandle<Wry>) {
    macos::stop(app);
    app.state::<macos::Service>()
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .running = false;
    let _ = prefs::update_prefs(|p| {
        p.floating_keyboard = false;
        p.floating_keyboard_session_active = false;
        Ok(())
    });
    if let Some(w) = app.get_webview_window("floating-keyboard") {
        let _ = w.destroy();
    }
    let _ = app.emit("thocci://prefs-changed", prefs::load_prefs());
    let _ = app.emit("thocci://floating-error", "Floating keyboard stopped. Check Input Monitoring in Setup guide, then try enabling it again.");
}

pub fn shutdown(app: &AppHandle<Wry>) {
    #[cfg(target_os = "macos")]
    macos::stop(app);
    if prefs::load_prefs().floating_keyboard_session_active {
        let _ = prefs::update_prefs(|p| {
            p.floating_keyboard_session_active = false;
            Ok(())
        });
    }
    let _ = app;
}

#[cfg(target_os = "macos")]
pub mod macos {
    use super::*;
    use crate::floating_motion::{
        dragged_position, keyboard_size, nearest_area, Bounds, Motion, Placement, Point,
    };
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::{NSPoint, NSRect};
    use std::{
        collections::BTreeSet,
        sync::{
            atomic::{AtomicBool, AtomicU64, Ordering},
            Arc, Mutex,
        },
        time::{Duration, Instant},
    };
    use thocci_core::{
        input::{self, KeyEventKind, KeyListener},
        keymap,
    };

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGPreflightListenEventAccess() -> bool;
        fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }
    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn IsSecureEventInputEnabled() -> bool;
    }
    fn protected() -> bool {
        unsafe { IsSecureEventInputEnabled() }
    }
    fn permitted() -> bool {
        unsafe { CGPreflightListenEventAccess() }
    }

    #[derive(Default)]
    pub struct Service {
        pub(super) inner: Mutex<Runtime>,
        pending: AtomicBool,
        changing: AtomicBool,
        interval: AtomicU64,
    }
    pub(super) struct Runtime {
        enabled: bool,
        pub(super) ready: bool,
        pub(super) running: bool,
        generation: u64,
        listener: Option<Box<dyn KeyListener>>,
        held: BTreeSet<u16>,
        last_keys: Vec<&'static str>,
        last_caps: bool,
        last_active: bool,
        revision: u64,
        placement: Placement,
        motion: Motion,
        target: Option<Point>,
        alpha: f64,
        last_tick: Instant,
        last_health: Instant,
        created: Instant,
        last_sent: Option<Point>,
        last_size: Option<Point>,
        layout: FloatingKeyboardLayout,
        layout_revision: u64,
        positioning: bool,
        drag_grab: Option<Point>,
    }
    impl Default for Runtime {
        fn default() -> Self {
            Self {
                enabled: false,
                ready: false,
                running: false,
                generation: 0,
                listener: None,
                held: BTreeSet::new(),
                last_keys: vec![],
                last_caps: false,
                last_active: false,
                revision: 0,
                placement: Placement::default(),
                motion: Motion::default(),
                target: None,
                alpha: 0.0,
                last_tick: Instant::now(),
                last_health: Instant::now(),
                created: Instant::now(),
                last_sent: None,
                last_size: None,
                layout: FloatingKeyboardLayout::default(),
                layout_revision: 0,
                positioning: false,
                drag_grab: None,
            }
        }
    }
    #[derive(Clone, serde::Serialize)]
    struct Keys {
        revision: u64,
        codes: Vec<&'static str>,
        caps_lock: bool,
        active: bool,
    }

    struct ChangeGuard(AppHandle<Wry>);
    impl Drop for ChangeGuard {
        fn drop(&mut self) {
            self.0
                .state::<Service>()
                .changing
                .store(false, Ordering::Release);
        }
    }
    pub async fn set_enabled(app: &AppHandle<Wry>, enabled: bool) -> Result<(), String> {
        if app.state::<Service>().changing.swap(true, Ordering::AcqRel) {
            return Err("Floating keyboard is still updating. Try again in a moment.".into());
        }
        let _change = ChangeGuard(app.clone());
        if !enabled {
            stop(app);
            return Ok(());
        }
        if !permitted() {
            return Err("Floating keyboard needs Input Monitoring to visualize physical keys. Open Setup guide → macOS Input Monitoring, allow Thocci in System Settings → Privacy & Security → Input Monitoring, then quit and reopen Thocci. No keyboard input is saved.".into());
        }
        if app
            .state::<Service>()
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .enabled
        {
            return Ok(());
        }
        // Start capture off the UI thread. One visual listener; it never calls audio.
        let cb_app = app.clone();
        let mut listener = tauri::async_runtime::spawn_blocking(move || {
            let mut listener = input::create_visual_listener().map_err(|e| e.to_string())?;
            listener
                .start(Arc::new(move |event| {
                    let state = cb_app.state::<Service>();
                    let mut r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if !r.enabled || protected() {
                        r.held.clear();
                        return;
                    }
                    if event.code == 0 {
                        r.held.clear();
                        publish(&cb_app, &mut r, false);
                        return;
                    }
                    if event.code == 58 {
                        return;
                    } // Caps Lock is a latching system state.
                    match event.kind {
                        KeyEventKind::Down => {
                            r.held.insert(event.code);
                        }
                        KeyEventKind::Up => {
                            r.held.remove(&event.code);
                        }
                    }
                    publish(&cb_app, &mut r, true);
                }))
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(listener)
        })
        .await
        .map_err(|e| e.to_string())??;
        if app.get_webview_window("floating-keyboard").is_none() {
            {
                let state = app.state::<Service>();
                let mut r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                r.ready = false;
                r.alpha = 0.0;
                r.target = None;
                r.motion = Motion::default();
                r.last_sent = None;
                r.last_size = None;
            }
            let built = tauri::WebviewWindowBuilder::new(
                app,
                "floating-keyboard",
                tauri::WebviewUrl::App("index.html?view=floating-keyboard".into()),
            )
            .title("Floating keyboard")
            .inner_size(380.0, 174.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .focused(false)
            .focusable(false)
            .visible(false)
            .skip_taskbar(true)
            .accept_first_mouse(true)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .build();
            let w = match built {
                Ok(w) => w,
                Err(e) => {
                    listener.stop();
                    return Err(e.to_string());
                }
            };
            if let Err(e) = w.set_ignore_cursor_events(true) {
                listener.stop();
                let _ = w.destroy();
                return Err(e.to_string());
            }
            let configure_window = w.clone();
            let configure_app = app.clone();
            // Obtain native pointers on the main thread; never retain them across turns.
            let configured = w.run_on_main_thread(move || unsafe {
                let Ok(native) = configure_window.ns_window() else {
                    fail(&configure_app);
                    return;
                };
                let win = &*(native as *const AnyObject);
                let _: () = msg_send![win, setAlphaValue: 0.0f64];
                // CanJoinAllSpaces | FullScreenAuxiliary | IgnoresCycle.
                let _: () = msg_send![win, setCollectionBehavior: (1usize | 256 | 64)];
                let _: () = msg_send![win, setHidesOnDeactivate: false];
                let _: () = msg_send![win, setLevel: 3isize];
            });
            if let Err(e) = configured {
                listener.stop();
                let _ = w.destroy();
                return Err(e.to_string());
            }
        }
        let state = app.state::<Service>();
        let mut r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        r.listener = Some(listener);
        r.layout = prefs::load_prefs().floating_keyboard_layout;
        r.layout_revision += 1;
        r.positioning = false;
        r.drag_grab = None;
        r.enabled = true;
        r.created = Instant::now();
        r.last_tick = Instant::now();
        let _ = app.emit_to("floating-keyboard", "thocci://floating-visible", true);
        if r.running {
            return Ok(());
        }
        r.running = true;
        r.generation += 1;
        let generation = r.generation;
        drop(r);
        state.interval.store(16, Ordering::Relaxed);
        let worker_app = app.clone();
        std::thread::Builder::new()
            .name("thocci-floating".into())
            .spawn(move || loop {
                let state = worker_app.state::<Service>();
                {
                    let r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if !r.running || r.generation != generation {
                        break;
                    }
                }
                if !state.pending.swap(true, Ordering::AcqRel) {
                    let tick_app = worker_app.clone();
                    if worker_app
                        .run_on_main_thread(move || {
                            let valid = {
                                let state = tick_app.state::<Service>();
                                let r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                                r.running && r.generation == generation
                            };
                            let result = if valid {
                                unsafe { tick(&tick_app) }
                            } else {
                                Ok(())
                            };
                            tick_app
                                .state::<Service>()
                                .pending
                                .store(false, Ordering::Release);
                            if result.is_err() {
                                stop(&tick_app);
                                fail(&tick_app);
                            }
                        })
                        .is_err()
                    {
                        stop(&worker_app);
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(
                    state.interval.load(Ordering::Relaxed).max(16),
                ));
            })
            .map_err(|e| {
                fail(app);
                e.to_string()
            })?;
        Ok(())
    }

    pub fn stop(app: &AppHandle<Wry>) {
        let listener = {
            let state = app.state::<Service>();
            let mut r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            r.enabled = false;
            r.positioning = false;
            r.drag_grab = None;
            r.held.clear();
            publish(app, &mut r, false);
            r.listener.take()
        };
        if let Some(mut listener) = listener {
            // Joining the event tap must never block AppKit, or hold the state mutex.
            tauri::async_runtime::spawn_blocking(move || listener.stop());
        }
        if let Some(w) = app.get_webview_window("floating-keyboard") {
            let _ = w.set_ignore_cursor_events(true);
        }
        let _ = app.emit_to("floating-keyboard", "thocci://floating-visible", false);
    }
    fn publish(app: &AppHandle<Wry>, r: &mut Runtime, active: bool) {
        let caps = active && unsafe { CGEventSourceFlagsState(1) & 0x10000 != 0 };
        let codes: Vec<_> = if active {
            r.held
                .iter()
                .filter_map(|c| keymap::linux_to_dom_code(*c))
                .collect()
        } else {
            vec![]
        };
        if codes != r.last_keys || caps != r.last_caps || active != r.last_active {
            r.revision += 1;
            r.last_active = active;
            r.last_keys = codes.clone();
            r.last_caps = caps;
            let event = Keys {
                revision: r.revision,
                codes,
                caps_lock: caps,
                active,
            };
            // Only local WebViews; no typed text and no external transport.
            let _ = app.emit_to("main", "thocci://visual-keys", &event);
            let _ = app.emit_to("floating-keyboard", "thocci://visual-keys", &event);
        }
    }

    unsafe fn work_areas() -> Vec<Bounds> {
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        let count: usize = msg_send![screens, count];
        let mut areas = Vec::with_capacity(count);
        for i in 0..count {
            let screen: *mut AnyObject = msg_send![screens, objectAtIndex: i];
            let v: NSRect = msg_send![screen, visibleFrame];
            areas.push(Bounds {
                x: v.origin.x,
                y: v.origin.y,
                width: v.size.width,
                height: v.size.height,
            });
        }
        areas
    }

    // Called exclusively on AppKit's main thread. Never retains ObjC pointers between ticks.
    unsafe fn tick(app: &AppHandle<Wry>) -> Result<(), String> {
        let state = app.state::<Service>();
        let mut r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(w) = app.get_webview_window("floating-keyboard") else {
            r.running = false;
            return Err("Overlay closed".into());
        };
        let win = &*(w.ns_window().map_err(|e| e.to_string())? as *const AnyObject);
        let now = Instant::now();
        let dt = now.duration_since(r.last_tick).as_secs_f64();
        r.last_tick = now;
        if r.enabled && r.last_health.elapsed() > Duration::from_millis(250) {
            r.last_health = now;
            if !permitted() {
                return Err("Input Monitoring revoked".into());
            }
            if r.listener
                .as_ref()
                .is_some_and(|listener| !listener.is_healthy())
            {
                return Err("Keyboard capture interrupted".into());
            }
            if protected() || dt > 0.5 {
                r.held.clear();
            } else {
                // Reconcile missed releases after sleep, Secure Input or an interrupted tap.
                r.held.retain(|code| {
                    (0..128).any(|mac| {
                        (keymap::macos_to_linux(mac) == Some(*code)
                            || (mac == 0x3f && *code == 464))
                            && CGEventSourceKeyState(1, mac)
                    })
                });
            }
        }
        let secure = protected();
        if secure {
            r.held.clear();
        }
        let active = !secure && r.enabled;
        publish(app, &mut r, active);
        if !r.ready {
            if !r.enabled {
                r.running = false;
                drop(r);
                let _ = w.destroy();
                return Ok(());
            }
            if r.created.elapsed() > Duration::from_secs(10) {
                return Err("Overlay did not initialize".into());
            }
            return Ok(());
        }
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduce: bool = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        let cursor: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let areas = work_areas();
        let cursor = Point {
            x: cursor.x,
            y: cursor.y,
        };
        let fixed = r.layout.x.zip(r.layout.y).map(|(x, y)| Point {
            x: f64::from(x),
            y: f64::from(y),
        });
        let anchor = if r.layout.follow_cursor || r.drag_grab.is_some() {
            cursor
        } else {
            fixed.unwrap_or(cursor)
        };
        let Some(area) = nearest_area(&areas, anchor) else {
            let _: () = msg_send![win, setAlphaValue: 0.0f64];
            return Ok(());
        };
        let size = keyboard_size(r.layout.size_percent, area, r.positioning);
        let desired = if let Some(grab) = r.drag_grab {
            area.clamp(dragged_position(cursor, size, grab), size)
        } else if r.layout.follow_cursor {
            r.placement.target(cursor, area, size)
        } else {
            area.clamp(
                fixed.unwrap_or_else(|| r.placement.target(cursor, area, size)),
                size,
            )
        };
        if r.drag_grab.is_some() {
            r.layout.x = Some(desired.x.round() as i32);
            r.layout.y = Some(desired.y.round() as i32);
            // Also recover if a pointer-up/capture event was interrupted.
            let buttons: usize = msg_send![class!(NSEvent), pressedMouseButtons];
            if buttons & 1 == 0 {
                r.drag_grab = None;
            }
        }
        // Initialize a previously unplaced fixed keyboard once, without per-frame writes.
        if !r.layout.follow_cursor && fixed.is_none() {
            r.layout.x = Some(desired.x.round() as i32);
            r.layout.y = Some(desired.y.round() as i32);
            let layout = r.layout.clone();
            let _ = prefs::update_prefs(|p| {
                if !p.floating_keyboard_layout.follow_cursor
                    && p.floating_keyboard_layout.x.is_none()
                {
                    p.floating_keyboard_layout.x = layout.x;
                    p.floating_keyboard_layout.y = layout.y;
                }
                Ok(())
            });
        }
        let target = match r.target {
            Some(p) if r.layout.follow_cursor && (p.x - desired.x).hypot(p.y - desired.y) < 3.0 => {
                p
            }
            _ => desired,
        };
        r.target = Some(target);
        let direct = reduce || r.positioning;
        let pos = r.motion.step(target, dt, direct);
        let pos = area.clamp(pos, size);
        r.motion.position = pos;
        let moving = (pos.x - target.x).hypot(pos.y - target.y) > 0.25;
        if r.last_size != Some(size)
            || r.last_sent
                .is_none_or(|p| (p.x - pos.x).hypot(p.y - pos.y) > 0.1)
        {
            let frame = NSRect::new(
                NSPoint::new(pos.x, pos.y),
                objc2_foundation::NSSize::new(size.x, size.y),
            );
            let _: () = msg_send![win, setFrame: frame, display: false];
            r.last_sent = Some(pos);
            r.last_size = Some(size);
        }
        let target_alpha = if r.enabled && !secure { 1.0 } else { 0.0 };
        let rate = if target_alpha > r.alpha {
            1.0 / 0.24
        } else {
            1.0 / 0.18
        };
        r.alpha += (target_alpha - r.alpha).clamp(-dt * rate, dt * rate);
        let opacity = r.alpha * r.alpha * (3.0 - 2.0 * r.alpha);
        let _: () = msg_send![win, setAlphaValue: opacity];
        let visible: bool = msg_send![win, isVisible];
        if r.enabled && !visible {
            let _: () = msg_send![win, orderFrontRegardless];
        }
        state.interval.store(
            if moving || r.positioning || r.alpha != target_alpha {
                16
            } else {
                50
            },
            Ordering::Relaxed,
        );
        if !r.enabled && r.alpha <= 0.0 {
            r.running = false;
            r.ready = false;
            r.target = None;
            r.motion = Motion::default();
            r.last_sent = None;
            drop(r);
            w.destroy().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn state_of(r: &Runtime) -> LayoutState {
        LayoutState {
            layout: r.layout.clone(),
            positioning: r.positioning,
            revision: r.layout_revision,
        }
    }
    pub(super) fn layout_state(app: &AppHandle<Wry>) -> LayoutState {
        let state = app.state::<Service>();
        let r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if r.enabled {
            state_of(&r)
        } else {
            LayoutState {
                layout: prefs::load_prefs().floating_keyboard_layout,
                positioning: false,
                revision: r.layout_revision,
            }
        }
    }
    fn publish_layout(app: &AppHandle<Wry>, r: &mut Runtime) -> LayoutState {
        r.layout_revision += 1;
        let state = state_of(r);
        let _ = app.emit_to("floating-keyboard", "thocci://floating-layout", &state);
        state
    }
    pub(super) fn configure(
        app: &AppHandle<Wry>,
        saved: FloatingKeyboardLayout,
        percent: u16,
        follow: bool,
    ) -> Result<LayoutState, String> {
        let service = app.state::<Service>();
        let mut r = service.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !r.enabled {
            r.layout = saved;
        }
        if r.layout.follow_cursor && !follow {
            if let Some(p) = r.last_sent {
                r.layout.x = Some(p.x.round() as i32);
                r.layout.y = Some(p.y.round() as i32);
            }
        }
        r.layout.size_percent = percent.clamp(50, 200);
        r.layout.follow_cursor = follow;
        if follow {
            r.positioning = false;
            r.drag_grab = None;
            if let Some(w) = app.get_webview_window("floating-keyboard") {
                w.set_ignore_cursor_events(true)
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(publish_layout(app, &mut r))
    }
    pub(super) fn position(app: &AppHandle<Wry>, positioning: bool) -> Result<LayoutState, String> {
        let w = app
            .get_webview_window("floating-keyboard")
            .ok_or("Enable Floating keyboard before positioning it.")?;
        let service = app.state::<Service>();
        let mut r = service.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !r.enabled {
            return Err("Enable Floating keyboard before positioning it.".into());
        }
        w.set_ignore_cursor_events(!positioning)
            .map_err(|e| e.to_string())?;
        if positioning {
            if let Some(p) = r.last_sent {
                r.layout.x = Some(p.x.round() as i32);
                r.layout.y = Some(p.y.round() as i32);
            }
            r.layout.follow_cursor = false;
        }
        r.positioning = positioning;
        r.drag_grab = None;
        Ok(publish_layout(app, &mut r))
    }
    /// Called only by the main-thread command dispatcher above.
    pub(super) fn drag(
        app: &AppHandle<Wry>,
        phase: &str,
        x_ratio: f64,
        y_ratio: f64,
    ) -> Result<(), String> {
        let service = app.state::<Service>();
        let mut r = service.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !r.enabled || !r.positioning {
            return Err("Choose Move keyboard in application settings first.".into());
        }
        match phase {
            "begin" => {
                r.drag_grab = Some(Point {
                    x: x_ratio,
                    y: y_ratio,
                });
            }
            "end" => {
                if let Some(grab) = r.drag_grab.take() {
                    unsafe {
                        let cursor: NSPoint = msg_send![class!(NSEvent), mouseLocation];
                        let cursor = Point {
                            x: cursor.x,
                            y: cursor.y,
                        };
                        if let Some(area) = nearest_area(&work_areas(), cursor) {
                            let size = keyboard_size(r.layout.size_percent, area, true);
                            let p = area.clamp(dragged_position(cursor, size, grab), size);
                            r.layout.x = Some(p.x.round() as i32);
                            r.layout.y = Some(p.y.round() as i32);
                        }
                    }
                }
            }
            _ => return Err("Invalid drag phase.".into()),
        }
        Ok(())
    }
    pub(super) fn snapshot(app: &AppHandle<Wry>) -> serde_json::Value {
        let state = app.state::<Service>();
        let mut r = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let active = r.enabled && !protected();
        if !active {
            r.held.clear();
        }
        publish(app, &mut r, active);
        serde_json::json!({ "revision": r.revision, "active": active, "codes": r.last_keys, "caps_lock": r.last_caps })
    }
}

#[tauri::command]
pub fn floating_keyboard_snapshot(app: AppHandle<Wry>) -> serde_json::Value {
    #[cfg(target_os = "macos")]
    {
        macos::snapshot(&app)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        serde_json::json!({ "active": false, "codes": [], "caps_lock": false })
    }
}

#[cfg(test)]
mod quick_actions_tests {
    use super::*;
    #[test]
    fn quick_actions_can_toggle_but_cannot_acknowledge_the_disclaimer() {
        assert!(validate_toggle_source("main", true).is_ok());
        assert!(validate_toggle_source("main", false).is_ok());
        assert!(validate_toggle_source("quick-actions", false).is_ok());
        assert!(validate_toggle_source("quick-actions", true).is_err());
        assert!(validate_toggle_source("floating-keyboard", false).is_err());
        assert!(validate_toggle_source("unknown", false).is_err());
    }
}
