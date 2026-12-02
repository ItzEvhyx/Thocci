//! Lightweight pure-Rust Linux system-tray host (`thocci tray`).
//!
//! Runs the `org.kde.StatusNotifierWatcher` D-Bus tray icon (`ksni`) in the
//! headless `thocci` CLI binary (zero GTK, zero WebKit, zero Mesa/LLVM) so the
//! desktop GUI (`thocci-app`) can exit completely once its windows are closed
//! and idle, reclaiming ~260 MB of WebKit2GTK RAM while keeping the tray icon
//! and background keystroke audio alive at ~25 MB total.

#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Cursor, Write};
use std::os::unix::net::UnixStream as StdUnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use ksni::TrayMethods;
use thocci_core::client::{self, StartOptions};
use thocci_core::paths::{self, SessionOwner};
use thocci_core::process::pid_is_running;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::oneshot;

const TRAY_MARK_WHITE_22_PNG: &[u8] =
    include_bytes!("../../../assets/desktop/brand/tray/thocci-tray-light-22.png");
const TRAY_MARK_WHITE_32_PNG: &[u8] =
    include_bytes!("../../../assets/desktop/brand/tray/thocci-tray-light-32.png");
const TRAY_MARK_BLACK_22_PNG: &[u8] =
    include_bytes!("../../../assets/desktop/brand/tray/thocci-tray-dark-22.png");
const TRAY_MARK_BLACK_32_PNG: &[u8] =
    include_bytes!("../../../assets/desktop/brand/tray/thocci-tray-dark-32.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TraySurfaceAppearance {
    Light,
    Dark,
}

fn tray_mark_png_22(surface: TraySurfaceAppearance) -> &'static [u8] {
    match surface {
        TraySurfaceAppearance::Light => TRAY_MARK_BLACK_22_PNG,
        TraySurfaceAppearance::Dark => TRAY_MARK_WHITE_22_PNG,
    }
}

fn tray_mark_png_32(surface: TraySurfaceAppearance) -> &'static [u8] {
    match surface {
        TraySurfaceAppearance::Light => TRAY_MARK_BLACK_32_PNG,
        TraySurfaceAppearance::Dark => TRAY_MARK_WHITE_32_PNG,
    }
}

fn decode_png_to_ksni_icon(bytes: &[u8]) -> Option<ksni::Icon> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let buf_len = reader.output_buffer_size()?;
    let mut buf = vec![0u8; buf_len];
    let info = reader.next_frame(&mut buf).ok()?;
    let mut data = buf[..info.buffer_size()].to_vec();
    if info.color_type != png::ColorType::Rgba || data.len() % 4 != 0 {
        return None;
    }
    for px in data.as_chunks_mut::<4>().0 {
        // StatusNotifierItem expects ARGB32 in network (big-endian) byte order.
        px.rotate_right(1);
    }
    Some(ksni::Icon {
        width: info.width as i32,
        height: info.height as i32,
        data,
    })
}

fn build_linux_tray_icons(surface: TraySurfaceAppearance) -> Vec<ksni::Icon> {
    let mut icons = Vec::with_capacity(2);
    if let Some(icon_22) = decode_png_to_ksni_icon(tray_mark_png_22(surface)) {
        icons.push(icon_22);
    }
    if let Some(icon_32) = decode_png_to_ksni_icon(tray_mark_png_32(surface)) {
        icons.push(icon_32);
    }
    icons
}

fn parse_portal_color_scheme(code: u32) -> Option<TraySurfaceAppearance> {
    match code {
        1 => Some(TraySurfaceAppearance::Dark),
        2 => Some(TraySurfaceAppearance::Light),
        _ => None,
    }
}

fn parse_gsettings_color_scheme(raw: &str) -> Option<TraySurfaceAppearance> {
    let cleaned = raw.trim().trim_matches('\'').trim_matches('"');
    match cleaned {
        "prefer-dark" => Some(TraySurfaceAppearance::Dark),
        "prefer-light" => Some(TraySurfaceAppearance::Light),
        _ => None,
    }
}

fn parse_theme_name_appearance(raw: &str) -> Option<TraySurfaceAppearance> {
    let cleaned = raw.trim().trim_matches('\'').trim_matches('"');
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    if lower.contains("dark") || lower.contains("noir") || lower.contains("night") {
        Some(TraySurfaceAppearance::Dark)
    } else {
        Some(TraySurfaceAppearance::Light)
    }
}

fn parse_kdeglobals_appearance(contents: &str) -> Option<TraySurfaceAppearance> {
    let mut in_general = false;
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_general = trimmed.eq_ignore_ascii_case("[General]");
            continue;
        }
        if in_general {
            if let Some(val) = trimmed.strip_prefix("ColorScheme=") {
                return parse_theme_name_appearance(val);
            }
        }
    }
    None
}

fn parse_gtk_settings_ini_appearance(contents: &str) -> Option<TraySurfaceAppearance> {
    let mut theme_name: Option<String> = None;
    for line in contents.lines() {
        let trimmed = line.trim();
        if let Some((key, val)) = trimmed.split_once('=') {
            let k = key.trim();
            let v = val.trim();
            if k.eq_ignore_ascii_case("gtk-application-prefer-dark-theme") {
                match v.to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" => return Some(TraySurfaceAppearance::Dark),
                    "0" | "false" | "no" => return Some(TraySurfaceAppearance::Light),
                    _ => {}
                }
            } else if k.eq_ignore_ascii_case("gtk-theme-name") {
                theme_name = Some(v.to_owned());
            }
        }
    }
    theme_name.as_deref().and_then(parse_theme_name_appearance)
}

fn extract_u32_from_zvariant(value: &zbus::zvariant::Value<'_>) -> Option<u32> {
    match value {
        zbus::zvariant::Value::U32(n) => Some(*n),
        zbus::zvariant::Value::Value(inner) => extract_u32_from_zvariant(inner),
        _ => None,
    }
}

async fn query_portal_color_scheme(conn: &zbus::Connection) -> Option<TraySurfaceAppearance> {
    let proxy = zbus::Proxy::new(
        conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .await
    .ok()?;

    if let Ok(val) = proxy
        .call::<_, _, zbus::zvariant::OwnedValue>(
            "ReadOne",
            &("org.freedesktop.appearance", "color-scheme"),
        )
        .await
    {
        if let Some(code) = extract_u32_from_zvariant(&val) {
            if let Some(app) = parse_portal_color_scheme(code) {
                return Some(app);
            }
        }
    }

    if let Ok(val) = proxy
        .call::<_, _, zbus::zvariant::OwnedValue>(
            "Read",
            &("org.freedesktop.appearance", "color-scheme"),
        )
        .await
    {
        if let Some(code) = extract_u32_from_zvariant(&val) {
            if let Some(app) = parse_portal_color_scheme(code) {
                return Some(app);
            }
        }
    }

    None
}

fn detect_linux_fallback_appearance() -> TraySurfaceAppearance {
    if let Ok(out) = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        if out.status.success() {
            if let Some(found) = parse_gsettings_color_scheme(&String::from_utf8_lossy(&out.stdout))
            {
                return found;
            }
        }
    }

    if let Ok(out) = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "gtk-theme"])
        .output()
    {
        if out.status.success() {
            if let Some(found) = parse_theme_name_appearance(&String::from_utf8_lossy(&out.stdout))
            {
                return found;
            }
        }
    }

    let config_root = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

    if let Some(cfg_dir) = &config_root {
        if let Ok(kde) = std::fs::read_to_string(cfg_dir.join("kdeglobals")) {
            if let Some(found) = parse_kdeglobals_appearance(&kde) {
                return found;
            }
        }
    }

    if let Ok(gtk_theme) = std::env::var("GTK_THEME") {
        if let Some(found) = parse_theme_name_appearance(&gtk_theme) {
            return found;
        }
    }

    if let Some(cfg_dir) = &config_root {
        for sub in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
            if let Ok(ini) = std::fs::read_to_string(cfg_dir.join(sub)) {
                if let Some(found) = parse_gtk_settings_ini_appearance(&ini) {
                    return found;
                }
            }
        }
    }

    TraySurfaceAppearance::Dark
}

async fn detect_linux_tray_appearance(conn: Option<&zbus::Connection>) -> TraySurfaceAppearance {
    if let Some(c) = conn {
        if let Some(app) = query_portal_color_scheme(c).await {
            return app;
        }
    } else if let Ok(c) = zbus::Connection::session().await {
        if let Some(app) = query_portal_color_scheme(&c).await {
            return app;
        }
    }
    detect_linux_fallback_appearance()
}

struct TrayShared {
    app_exe: Mutex<PathBuf>,
    app_pid: AtomicU32,
    engine_lock: Mutex<()>,
    is_quitting: AtomicBool,
    tray_handle: Mutex<Option<ksni::Handle<CliLinuxTray>>>,
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
}

impl TrayShared {
    fn trigger_shutdown(&self) {
        self.is_quitting.store(true, Ordering::Release);
        if let Some(tx) = self
            .shutdown_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = tx.send(());
        }
    }

    fn resolve_app_exe(&self) -> Option<PathBuf> {
        let configured = self
            .app_exe
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if configured.is_file() {
            return Some(configured);
        }
        let sibling = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|dir| dir.join("thocci-app")))?;
        sibling.is_file().then_some(sibling)
    }

    fn spawn_app(&self, args: Vec<String>) {
        let Some(exe) = self.resolve_app_exe() else {
            return;
        };
        let mut cmd = Command::new(&exe);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(mut child) = cmd.spawn() {
            // Reap asynchronously so long-lived tray host never accumulates zombies.
            let _ = std::thread::Builder::new()
                .name("thocci-tray-reap".to_owned())
                .spawn(move || {
                    let _ = child.wait();
                });
        }
    }

    fn current_tray_handle(&self) -> Option<ksni::Handle<CliLinuxTray>> {
        self.tray_handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

struct CliLinuxTray {
    shared: Arc<TrayShared>,
    runtime: tokio::runtime::Handle,
    running: bool,
    icons: Vec<ksni::Icon>,
}

impl ksni::Tray for CliLinuxTray {
    fn id(&self) -> String {
        "thocci".to_owned()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn title(&self) -> String {
        "Thocci".to_owned()
    }

    fn status(&self) -> ksni::Status {
        ksni::Status::Active
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            icon_name: String::new(),
            icon_pixmap: Vec::new(),
            title: if self.running {
                "Thocci — On".to_owned()
            } else {
                "Thocci — Off".to_owned()
            },
            description: "Click to open Quick Actions".to_owned(),
        }
    }

    fn activate(&mut self, x: i32, y: i32) {
        let mut args = vec!["--quick-actions".to_owned()];
        if x > 0 || y > 0 {
            args.push("--anchor-x".to_owned());
            args.push(x.to_string());
            args.push("--anchor-y".to_owned());
            args.push(y.to_string());
        }
        self.shared.spawn_app(args);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{MenuItem as KsniMenuItem, StandardItem};

        let toggle_label = if self.running {
            "Disable Thocci"
        } else {
            "Enable Thocci"
        };

        vec![
            StandardItem {
                label: toggle_label.to_owned(),
                activate: Box::new(|this: &mut Self| {
                    let shared = Arc::clone(&this.shared);
                    let rt = this.runtime.clone();
                    rt.spawn(async move {
                        toggle_daemon_from_tray(shared).await;
                    });
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Quick Actions".to_owned(),
                activate: Box::new(|this: &mut Self| {
                    this.shared.spawn_app(vec!["--quick-actions".to_owned()]);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Open Home".to_owned(),
                activate: Box::new(|this: &mut Self| {
                    this.shared.spawn_app(Vec::new());
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Browse Soundpacks".to_owned(),
                activate: Box::new(|this: &mut Self| {
                    this.shared.spawn_app(vec!["--soundpacks".to_owned()]);
                }),
                ..Default::default()
            }
            .into(),
            KsniMenuItem::Separator,
            StandardItem {
                label: "Quit Thocci".to_owned(),
                activate: Box::new(|this: &mut Self| {
                    let shared = Arc::clone(&this.shared);
                    let rt = this.runtime.clone();
                    rt.spawn(async move {
                        quit_everything(shared).await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

async fn toggle_daemon_from_tray(shared: Arc<TrayShared>) {
    let shared_work = Arc::clone(&shared);
    let running = tokio::task::spawn_blocking(move || {
        let _guard = shared_work
            .engine_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if client::running_pid().is_some() {
            let _ = client::stop();
            false
        } else if let Ok(cli_exe) = std::env::current_exe() {
            let opts = StartOptions {
                pack_dir: None,
                volume: None,
                owner_pid: Some(std::process::id()),
            };
            client::start(&cli_exe, opts)
                .map(|s| s.running)
                .unwrap_or(false)
        } else {
            false
        }
    })
    .await
    .unwrap_or(false);

    if let Some(handle) = shared.current_tray_handle() {
        let _ = handle.update(move |tray| tray.running = running).await;
    }

    // If a GUI window is currently open, tell it to refresh its toggle state
    // without launching WebKit if the GUI has already exited to save RAM.
    let app_pid = shared.app_pid.load(Ordering::Acquire);
    if app_pid > 0 && pid_is_running(app_pid) {
        shared.spawn_app(vec!["--sync-status".to_owned()]);
    }
}

async fn quit_everything(shared: Arc<TrayShared>) {
    if shared.is_quitting.swap(true, Ordering::AcqRel) {
        return;
    }

    let app_pid = shared.app_pid.load(Ordering::Acquire);
    if app_pid > 0 && pid_is_running(app_pid) {
        shared.spawn_app(vec!["--quit".to_owned()]);
    }

    let shared_work = Arc::clone(&shared);
    let _ = tokio::task::spawn_blocking(move || {
        let _guard = shared_work
            .engine_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ = client::stop();
    })
    .await;

    shared.trigger_shutdown();
}

async fn spawn_appearance_watcher(shared: Arc<TrayShared>, initial: TraySurfaceAppearance) {
    let Ok(conn) = zbus::Connection::session().await else {
        return;
    };
    let Ok(proxy) = zbus::Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .await
    else {
        return;
    };
    let Ok(mut stream) = proxy.receive_signal("SettingChanged").await else {
        return;
    };

    let mut last = initial;
    while let Some(msg) = stream.next().await {
        if shared.is_quitting.load(Ordering::Acquire) {
            break;
        }
        let Ok((ns, key, value)) = msg
            .body()
            .deserialize::<(String, String, zbus::zvariant::OwnedValue)>()
        else {
            continue;
        };
        let relevant = (ns == "org.freedesktop.appearance" && key == "color-scheme")
            || (ns == "org.gnome.desktop.interface"
                && (key == "color-scheme" || key == "gtk-theme"));
        if !relevant {
            continue;
        }

        let next = if ns == "org.freedesktop.appearance" && key == "color-scheme" {
            extract_u32_from_zvariant(&value)
                .and_then(parse_portal_color_scheme)
                .unwrap_or_else(detect_linux_fallback_appearance)
        } else {
            detect_linux_tray_appearance(Some(&conn)).await
        };

        if next == last {
            continue;
        }
        last = next;

        let Some(handle) = shared.current_tray_handle() else {
            break;
        };
        let next_icons = build_linux_tray_icons(next);
        let _ = handle.update(|tray| tray.icons = next_icons).await;
    }
}

async fn handle_ipc_client(stream: UnixStream, shared: Arc<TrayShared>) {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = TokioBufReader::new(read_half);
    let mut line = String::new();
    let Ok(n) = reader.read_line(&mut line).await else {
        return;
    };
    if n == 0 {
        return;
    }

    let trimmed = line.trim();
    let pid = std::process::id();
    let ver = thocci_core::VERSION;

    let reply = if trimmed == "ping" {
        format!("OK pid={pid} version={ver}\n")
    } else if let Some(rest) = trimmed.strip_prefix("register ") {
        if let Some((pid_str, path_str)) = rest.split_once(' ') {
            if let Ok(app_pid) = pid_str.trim().parse::<u32>() {
                shared.app_pid.store(app_pid, Ordering::Release);
            }
            let path = PathBuf::from(path_str.trim());
            if path.is_file() {
                *shared.app_exe.lock().unwrap_or_else(|e| e.into_inner()) = path;
            }
        }
        format!("OK pid={pid} version={ver}\n")
    } else if let Some(state_str) = trimmed.strip_prefix("status ") {
        let running = matches!(state_str.trim(), "on" | "1" | "true");
        if let Some(handle) = shared.current_tray_handle() {
            let _ = handle.update(move |tray| tray.running = running).await;
        }
        "OK\n".to_owned()
    } else if trimmed == "quit" {
        shared.trigger_shutdown();
        "OK\n".to_owned()
    } else {
        "ERR unknown\n".to_owned()
    };

    let _ = write_half.write_all(reply.as_bytes()).await;
    let _ = write_half.flush().await;
}

fn send_tray_ipc(command: &str) -> Option<String> {
    let sock = paths::tray_sock_file();
    if !sock.exists() {
        return None;
    }
    let mut stream = StdUnixStream::connect(&sock).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    stream.write_all(command.as_bytes()).ok()?;
    stream.write_all(b"\n").ok()?;
    let _ = stream.flush();

    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply).ok()?;
    Some(reply.trim().to_owned())
}

/// Fire-and-forget notification from `thocci on` / `thocci off` so the tray
/// tooltip & menu stay in sync with CLI commands without any polling.
pub fn notify_tray_status(running: bool) {
    let cmd = if running { "status on" } else { "status off" };
    let _ = send_tray_ipc(cmd);
}

/// Ask any running external `thocci tray` host to shut down cleanly.
pub fn stop_external_tray() {
    let _ = send_tray_ipc("quit");
}

fn another_tray_is_live() -> bool {
    send_tray_ipc("ping").is_some_and(|reply| reply.starts_with("OK "))
}

/// Entrypoint for `thocci tray [--app-exe <path>] [--app-pid <pid>]`.
pub fn run_tray(app_exe: Option<PathBuf>, app_pid: Option<u32>) -> Result<(), String> {
    paths::ensure_state_dir().map_err(|e| format!("Could not create state dir: {e}"))?;

    if another_tray_is_live() {
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Failed to initialize tray runtime: {e}"))?;

    rt.block_on(async move {
        let sock_path = paths::tray_sock_file();
        paths::remove_if_exists(sock_path.clone());
        let listener = UnixListener::bind(&sock_path)
            .map_err(|e| format!("Failed to bind {}: {e}", sock_path.display()))?;

        let pid_path = paths::tray_pid_file();
        let _ = std::fs::write(&pid_path, std::process::id().to_string());

        let initial_app_exe = app_exe
            .filter(|p| p.is_file())
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("thocci-app")))
            })
            .unwrap_or_else(|| PathBuf::from("thocci-app"));

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let shared = Arc::new(TrayShared {
            app_exe: Mutex::new(initial_app_exe),
            app_pid: AtomicU32::new(app_pid.unwrap_or(0)),
            engine_lock: Mutex::new(()),
            is_quitting: AtomicBool::new(false),
            tray_handle: Mutex::new(None),
            shutdown_tx: Mutex::new(Some(shutdown_tx)),
        });

        let initial_running = client::running_pid().is_some();
        let initial_surface = detect_linux_tray_appearance(None).await;
        let tray = CliLinuxTray {
            shared: Arc::clone(&shared),
            runtime: tokio::runtime::Handle::current(),
            running: initial_running,
            icons: build_linux_tray_icons(initial_surface),
        };

        let handle = match tray.spawn().await {
            Ok(handle) => handle,
            Err(err) => {
                paths::remove_if_exists(sock_path);
                paths::remove_if_exists(pid_path);
                return Err(format!("StatusNotifierItem tray unavailable: {err}"));
            }
        };

        *shared.tray_handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);

        tokio::spawn(spawn_appearance_watcher(
            Arc::clone(&shared),
            initial_surface,
        ));

        let accept_shared = Arc::clone(&shared);
        let accept_task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let s = Arc::clone(&accept_shared);
                tokio::spawn(handle_ipc_client(stream, s));
            }
        });

        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        let mut sigint =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).ok();

        tokio::select! {
            _ = shutdown_rx => {}
            _ = async {
                if let Some(ref mut s) = sigterm {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                stop_owned_daemon_on_signal();
            }
            _ = async {
                if let Some(ref mut s) = sigint {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                stop_owned_daemon_on_signal();
            }
        }

        shared.is_quitting.store(true, Ordering::Release);
        accept_task.abort();

        let tray_handle = shared
            .tray_handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(h) = tray_handle {
            h.shutdown().await;
        }

        paths::remove_if_exists(sock_path);
        paths::remove_if_exists(pid_path);
        Ok(())
    })
}

fn stop_owned_daemon_on_signal() {
    if let Some(SessionOwner::Desktop(owner_pid)) = client::running_owner() {
        if owner_pid == std::process::id() {
            let _ = client::stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icons_decode_22_and_32_px_argb() {
        for surface in [TraySurfaceAppearance::Dark, TraySurfaceAppearance::Light] {
            let icons = build_linux_tray_icons(surface);
            assert_eq!(icons.len(), 2);
            assert_eq!((icons[0].width, icons[0].height), (22, 22));
            assert_eq!(icons[0].data.len(), 22 * 22 * 4);
            assert_eq!((icons[1].width, icons[1].height), (32, 32));
            assert_eq!(icons[1].data.len(), 32 * 32 * 4);
        }
    }
}
