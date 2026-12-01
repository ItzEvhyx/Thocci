//! Linux keyboard capture via `/dev/input/event*` (`evdev`).
//!
//! Filters strictly to physical keyboard keycodes (`1..=248`, excluding mouse,
//! touchpad, and gamepad `BTN_*` events `>= 256`), tracks held keys to suppress
//! duplicate presses and stray releases (including synthetic `SYN_DROPPED`
//! recovery artifacts), and periodically rescans `/dev/input` so hotplugged or
//! reconnected keyboards resume seamlessly.

use std::collections::HashSet;
use std::ffi::CString;
use std::fs;
use std::io::ErrorKind;
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use evdev::{Device, EventType, KeyCode};

use crate::input::{KeyCallback, KeyEvent, KeyEventKind, KeyListener};
use crate::keymap::{self, KEY_A};
use crate::{Error, Result};

const FALLBACK_POLL_TIMEOUT_MS: i32 = 1000;
const RESCAN_INTERVAL: Duration = Duration::from_secs(2);
/// Highest standard Linux keyboard `KEY_*` code before `BTN_MISC` (0x100 = 256).
const MAX_KEYBOARD_KEYCODE: u16 = 248;

pub struct LinuxEvdevListener {
    stop: Arc<AtomicBool>,
    wake_wr: Option<RawFd>,
    thread: Option<JoinHandle<()>>,
}

impl LinuxEvdevListener {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            wake_wr: None,
            thread: None,
        }
    }
}

fn create_wake_pipe() -> Option<(RawFd, RawFd)> {
    let mut fds = [0 as RawFd; 2];
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } != 0 {
        return None;
    }
    Some((fds[0], fds[1]))
}

fn create_input_inotify() -> Option<RawFd> {
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    let path = CString::new("/dev/input").ok()?;
    let mask = libc::IN_CREATE | libc::IN_DELETE | libc::IN_ATTRIB | libc::IN_MOVED_TO;
    let wd = unsafe { libc::inotify_add_watch(fd, path.as_ptr(), mask) };
    if wd < 0 {
        unsafe {
            libc::close(fd);
        }
        return None;
    }
    Some(fd)
}

fn drain_fd(fd: RawFd) {
    let mut buf = [0u8; 256];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len()) };
        if n <= 0 {
            break;
        }
    }
}

impl KeyListener for LinuxEvdevListener {
    fn start(&mut self, on_key: KeyCallback) -> Result<()> {
        let devices = discover_keyboards(&HashSet::new())?;
        self.stop.store(false, Ordering::Release);
        let stop = Arc::clone(&self.stop);
        let (wake_rd, wake_wr) = match create_wake_pipe() {
            Some((rd, wr)) => (Some(rd), Some(wr)),
            None => (None, None),
        };
        let inotify_fd = create_input_inotify();

        let handle = thread::Builder::new()
            .name("thocci-evdev".to_owned())
            .spawn(move || {
                poll_loop(devices, on_key, stop, wake_rd, inotify_fd);
                if let Some(rd) = wake_rd {
                    unsafe {
                        libc::close(rd);
                    }
                }
                if let Some(ifd) = inotify_fd {
                    unsafe {
                        libc::close(ifd);
                    }
                }
            })
            .map_err(|err| {
                if let Some(rd) = wake_rd {
                    unsafe {
                        libc::close(rd);
                    }
                }
                if let Some(wr) = wake_wr {
                    unsafe {
                        libc::close(wr);
                    }
                }
                if let Some(ifd) = inotify_fd {
                    unsafe {
                        libc::close(ifd);
                    }
                }
                Error::new(format!("Could not spawn evdev thread: {err}"))
            })?;
        self.wake_wr = wake_wr;
        self.thread = Some(handle);
        Ok(())
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(wr) = self.wake_wr.take() {
            let byte: u8 = 1;
            unsafe {
                let _ = libc::write(wr, &byte as *const u8 as *const libc::c_void, 1);
                libc::close(wr);
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for LinuxEvdevListener {
    fn drop(&mut self) {
        self.stop();
    }
}

struct OpenedKeyboard {
    path: PathBuf,
    device: Device,
    pressed: HashSet<u16>,
}

fn discover_keyboards(already_open: &HashSet<PathBuf>) -> Result<Vec<OpenedKeyboard>> {
    let mut devices = Vec::new();
    let mut denied = 0usize;

    let mut entries: Vec<PathBuf> = fs::read_dir("/dev/input")
        .map_err(|err| Error::new(format!("Could not read /dev/input: {err}")))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| is_event_node(path))
        .collect();
    entries.sort();

    for path in entries {
        if already_open.contains(&path) {
            continue;
        }
        let mut device = match Device::open(&path) {
            Ok(dev) => dev,
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                denied += 1;
                log::debug!("Skipping {}: permission denied", path.display());
                continue;
            }
            Err(err) => {
                log::debug!("Skipping {}: {err}", path.display());
                continue;
            }
        };

        let is_keyboard = device
            .supported_keys()
            .map(|keys| keys.contains(KeyCode::new(KEY_A)))
            .unwrap_or(false);
        if !is_keyboard {
            continue;
        }

        if let Err(err) = device.set_nonblocking(true) {
            log::debug!("Skipping {}: nonblocking failed: {err}", path.display());
            continue;
        }

        // Flush any stale events sitting in the kernel buffer before listening.
        while let Ok(iter) = device.fetch_events() {
            if iter.count() == 0 {
                break;
            }
        }

        let name = device.name().unwrap_or("unknown");
        log::info!("Listening on {} ({name})", path.display());
        devices.push(OpenedKeyboard {
            path,
            device,
            pressed: HashSet::new(),
        });
    }

    if devices.is_empty() && already_open.is_empty() {
        if denied > 0 {
            return Err(Error::new(format!(
                "Permission denied on {denied} input device(s). Add your user to the 'input' group (`sudo usermod -aG input $USER`), then log out and back in."
            )));
        }
        return Err(Error::new(
            "No keyboard devices found under /dev/input. Add your user to the 'input' group (`sudo usermod -aG input $USER`), then log out and back in.",
        ));
    }

    Ok(devices)
}

fn is_event_node(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.starts_with("event"))
        .unwrap_or(false)
}

fn input_dir_mtime() -> Option<SystemTime> {
    fs::metadata("/dev/input").ok()?.modified().ok()
}

fn poll_loop(
    mut devices: Vec<OpenedKeyboard>,
    on_key: KeyCallback,
    stop: Arc<AtomicBool>,
    wake_rd: Option<RawFd>,
    inotify_fd: Option<RawFd>,
) {
    let mut last_rescan = Instant::now();
    let mut last_dir_mtime = input_dir_mtime();
    let mut force_rescan = false;

    while !stop.load(Ordering::Acquire) {
        let should_rescan = if inotify_fd.is_some() {
            force_rescan || (devices.is_empty() && last_rescan.elapsed() >= RESCAN_INTERVAL)
        } else {
            last_rescan.elapsed() >= RESCAN_INTERVAL
                && (force_rescan || devices.is_empty() || input_dir_mtime() != last_dir_mtime)
        };

        if should_rescan {
            let open_paths: HashSet<PathBuf> = devices.iter().map(|d| d.path.clone()).collect();
            if let Ok(newly_found) = discover_keyboards(&open_paths) {
                devices.extend(newly_found);
            }
            last_dir_mtime = input_dir_mtime();
            force_rescan = false;
            last_rescan = Instant::now();
        }

        let dev_count = devices.len();
        let mut fds: Vec<libc::pollfd> = Vec::with_capacity(dev_count + 2);
        for kb in &devices {
            fds.push(libc::pollfd {
                fd: kb.device.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            });
        }
        let wake_idx = wake_rd.map(|fd| {
            let idx = fds.len();
            fds.push(libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
            idx
        });
        let inotify_idx = inotify_fd.map(|fd| {
            let idx = fds.len();
            fds.push(libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
            idx
        });

        if fds.is_empty() {
            thread::sleep(Duration::from_millis(FALLBACK_POLL_TIMEOUT_MS as u64));
            continue;
        }

        // Sleep indefinitely (0 idle wake-ups/sec) when both wake pipe and inotify
        // are available and at least one keyboard is open; otherwise poll periodically.
        let timeout_ms = if wake_rd.is_some() && inotify_fd.is_some() && !devices.is_empty() {
            -1
        } else {
            FALLBACK_POLL_TIMEOUT_MS
        };

        // SAFETY: `fds` points to a contiguous slice of `pollfd` valid for the call.
        let ready =
            unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == ErrorKind::Interrupted {
                continue;
            }
            log::error!("evdev poll failed: {err}");
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        if ready == 0 {
            continue;
        }

        if let Some(idx) = wake_idx {
            if (fds[idx].revents & libc::POLLIN) != 0 {
                if let Some(rd) = wake_rd {
                    drain_fd(rd);
                }
                break;
            }
        }

        if let Some(idx) = inotify_idx {
            if (fds[idx].revents & libc::POLLIN) != 0 {
                if let Some(ifd) = inotify_fd {
                    drain_fd(ifd);
                }
                // Give udev a moment to finish setting device node permissions before rescanning.
                force_rescan = true;
                thread::sleep(Duration::from_millis(50));
            }
        }

        let mut disconnected = Vec::new();
        for (idx, pfd) in fds[..dev_count].iter().enumerate() {
            if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                disconnected.push(idx);
                continue;
            }
            if (pfd.revents & libc::POLLIN) == 0 {
                continue;
            }
            if !drain_device(&mut devices[idx], &on_key) {
                disconnected.push(idx);
            }
        }

        for idx in disconnected.into_iter().rev() {
            let lost = devices.remove(idx);
            force_rescan = true;
            log::warn!("Lost keyboard device {}", lost.path.display());
        }
    }
}

fn drain_device(kb: &mut OpenedKeyboard, on_key: &KeyCallback) -> bool {
    loop {
        match kb.device.fetch_events() {
            Ok(events) => {
                // Collect raw batch first so we can drop synthetic SYN_DROPPED resync
                // bursts without emitting phantom key clicks.
                let batch: Vec<_> = events.collect();
                let had_syn_dropped = batch.iter().any(|ev| {
                    ev.event_type() == EventType::SYNCHRONIZATION && ev.code() == 3
                    /* SYN_DROPPED */
                });
                if had_syn_dropped {
                    log::debug!(
                        "Dropped evdev SYN_DROPPED resync batch on {}",
                        kb.path.display()
                    );
                    kb.pressed.clear();
                    continue;
                }

                for ev in batch {
                    if ev.event_type() != EventType::KEY {
                        continue;
                    }
                    let code = ev.code();
                    if code == 0 || code > MAX_KEYBOARD_KEYCODE || keymap::is_ignored(code) {
                        continue;
                    }
                    // value: 1 = initial press, 0 = release, 2 = auto-repeat (ignored).
                    match ev.value() {
                        1 => {
                            if kb.pressed.insert(code) {
                                on_key(KeyEvent {
                                    code,
                                    kind: KeyEventKind::Down,
                                });
                            }
                        }
                        0 => {
                            if kb.pressed.remove(&code) {
                                on_key(KeyEvent {
                                    code,
                                    kind: KeyEventKind::Up,
                                });
                            }
                        }
                        _ => continue,
                    }
                }
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => return true,
            Err(err) => {
                log::warn!("Read error on {}: {err}", kb.path.display());
                return false;
            }
        }
    }
}
