//! Tauri desktop backend for Thocci.
//!
//! Exposes serialized, off-UI-thread IPC commands over `thocci-core` so the
//! desktop dashboard, Quick Actions popover, and `thocci` CLI share one daemon,
//! one pack catalog, and one volume setting while keeping UI preferences separate.

mod floating;
#[cfg(any(target_os = "macos", test))]
mod floating_motion;
#[cfg(target_os = "linux")]
mod layer_shell;
mod platform;
mod prefs;
mod preview;
mod tray;
mod uninstall;
mod updater;

use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::sync::atomic::AtomicU32;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
#[cfg(not(target_os = "linux"))]
use tauri::menu::MenuItem;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Rect, RunEvent,
    WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry,
};
use tauri_plugin_dialog::DialogExt;
use thocci_core::client::{self, DaemonStatus, StartOptions};
use thocci_core::soundpack::{self, BuiltinPackMeta, PackCatalogEntry};

use crate::platform::PlatformInfo;
use crate::prefs::{PinMutationResult, PinMutationStatus, UiPrefs, UiPrefsPatch};
use crate::preview::PreviewPlayer;

const ONBOARDING_WIDTH: f64 = 480.0;
const ONBOARDING_HEIGHT: f64 = 474.0;
/// Grace period after hiding a WebView before destroying it to reclaim WebKit RAM.
/// Reopening within this window is instant (0 ms); after it, the WebView recreates
/// cleanly from warm Rust state and inlined SVG assets. On Linux (where WebKit2GTK
/// holds ~400 MB RSS while alive), hand off to the 7 MB external tray host quickly.
#[cfg(target_os = "linux")]
const MAIN_IDLE_REAP_DELAY: Duration = Duration::from_secs(5);
#[cfg(not(target_os = "linux"))]
const MAIN_IDLE_REAP_DELAY: Duration = Duration::from_secs(12);
#[cfg(target_os = "linux")]
const QUICK_ACTIONS_IDLE_REAP_DELAY: Duration = Duration::from_secs(6);
#[cfg(not(target_os = "linux"))]
const QUICK_ACTIONS_IDLE_REAP_DELAY: Duration = Duration::from_secs(20);

#[cfg(not(target_os = "linux"))]
#[derive(Debug, Clone, Serialize)]
pub struct OverlayPlacement {
    #[serde(rename = "layerShell")]
    pub layer_shell: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(rename = "screenWidth")]
    pub screen_width: i32,
    #[serde(rename = "screenHeight")]
    pub screen_height: i32,
}

#[cfg(target_os = "linux")]
pub use layer_shell::OverlayPlacement;

#[cfg(not(target_os = "linux"))]
#[derive(Debug, Clone, Serialize)]
pub struct QuickActionsPlacement {
    #[serde(rename = "layerShell")]
    pub layer_shell: bool,
    pub x: i32,
    pub y: i32,
    #[serde(rename = "screenWidth")]
    pub screen_width: i32,
    #[serde(rename = "screenHeight")]
    pub screen_height: i32,
    #[serde(rename = "maxHeight")]
    pub max_height: i32,
    pub animate: bool,
}

#[cfg(target_os = "linux")]
pub use layer_shell::QuickActionsPlacement;

pub(crate) struct AppState {
    pub engine_lock: Arc<Mutex<()>>,
    pub preview: Arc<PreviewPlayer>,
    pub tray_available: AtomicBool,
    pub confirmed_stereo: AtomicBool,
    pub playback_enabled: AtomicBool,
    pub has_confirmed_status: AtomicBool,
    #[cfg(target_os = "linux")]
    pub linux_tray_handle: Mutex<Option<ksni::Handle<tray::LinuxTray>>>,
    #[cfg(target_os = "linux")]
    pub external_tray_pid: AtomicU32,
    #[cfg(target_os = "linux")]
    pub exiting_to_tray: AtomicBool,
    #[cfg(not(target_os = "linux"))]
    pub tray_toggle_item: Mutex<Option<MenuItem<Wry>>>,
    pub last_quick_actions_blur_ms: AtomicU64,
    pub last_quick_actions_show_ms: AtomicU64,
    pub quick_actions_height: Mutex<f64>,
    pub last_quick_actions_anchor: Mutex<Option<Rect>>,
    pub last_quick_actions_placement: Mutex<Option<QuickActionsPlacement>>,
    #[cfg(target_os = "linux")]
    pub last_main_overlay_rect: Mutex<Option<(i32, i32, i32, i32)>>,
    pub main_reap_gen: AtomicU64,
    pub quick_actions_reap_gen: AtomicU64,
    pub update_check_scheduled: AtomicBool,
    pub pending_update: Mutex<Option<tauri_plugin_updater::Update>>,
    pub is_quitting: AtomicBool,
    pub shutdown_started: AtomicBool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            engine_lock: Arc::new(Mutex::new(())),
            preview: Arc::new(PreviewPlayer::new()),
            tray_available: AtomicBool::new(false),
            confirmed_stereo: AtomicBool::new(false),
            playback_enabled: AtomicBool::new(false),
            has_confirmed_status: AtomicBool::new(false),
            #[cfg(target_os = "linux")]
            linux_tray_handle: Mutex::new(None),
            #[cfg(target_os = "linux")]
            external_tray_pid: AtomicU32::new(0),
            #[cfg(target_os = "linux")]
            exiting_to_tray: AtomicBool::new(false),
            #[cfg(not(target_os = "linux"))]
            tray_toggle_item: Mutex::new(None),
            last_quick_actions_blur_ms: AtomicU64::new(0),
            last_quick_actions_show_ms: AtomicU64::new(0),
            quick_actions_height: Mutex::new(tray::QUICK_ACTIONS_COLLAPSED_H),
            last_quick_actions_anchor: Mutex::new(None),
            last_quick_actions_placement: Mutex::new(None),
            #[cfg(target_os = "linux")]
            last_main_overlay_rect: Mutex::new(None),
            main_reap_gen: AtomicU64::new(0),
            quick_actions_reap_gen: AtomicU64::new(0),
            update_check_scheduled: AtomicBool::new(false),
            pending_update: Mutex::new(None),
            is_quitting: AtomicBool::new(false),
            shutdown_started: AtomicBool::new(false),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapState {
    pub prefs: UiPrefs,
    pub status: DaemonStatus,
    pub catalog: Vec<PackCatalogEntry>,
    pub overlay_placement: Option<OverlayPlacement>,
    pub quick_actions_placement: Option<QuickActionsPlacement>,
    pub should_check_update: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub imported: PackCatalogEntry,
    pub catalog: Vec<PackCatalogEntry>,
    pub status: DaemonStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteResult {
    pub deleted: PackCatalogEntry,
    pub switched_to_default: bool,
    pub catalog: Vec<PackCatalogEntry>,
    pub status: DaemonStatus,
    pub prefs: UiPrefs,
}

#[derive(Debug, Clone, Serialize)]
struct NavigatePayload {
    view: String,
}

#[tauri::command]
async fn get_bootstrap_state(
    app: AppHandle<Wry>,
    view: Option<String>,
) -> Result<BootstrapState, String> {
    let is_quick_actions = view.as_deref() == Some("quick-actions");
    let (ui_prefs, status, catalog) = tauri::async_runtime::spawn_blocking(|| {
        (
            prefs::load_prefs(),
            client::status(),
            client::list_all_packs(),
        )
    })
    .await
    .map_err(|err| err.to_string())?;

    record_confirmed_status(&app, &status);
    tray::refresh_tray_status(&app, status.running);

    let overlay_placement = if is_quick_actions {
        None
    } else {
        get_overlay_placement(app.clone()).ok().flatten()
    };
    let quick_actions_placement = if is_quick_actions {
        get_quick_actions_placement(app.clone())
    } else {
        None
    };

    let should_check_update = if is_quick_actions {
        false
    } else {
        !app.state::<AppState>()
            .update_check_scheduled
            .swap(true, Ordering::AcqRel)
    };

    Ok(BootstrapState {
        prefs: ui_prefs,
        status,
        catalog,
        overlay_placement,
        quick_actions_placement,
        should_check_update,
    })
}

#[tauri::command]
async fn get_status(app: AppHandle<Wry>) -> Result<DaemonStatus, String> {
    let status = tauri::async_runtime::spawn_blocking(client::status)
        .await
        .map_err(|err| err.to_string())?;
    record_confirmed_status(&app, &status);
    tray::refresh_tray_status(&app, status.running);
    Ok(status)
}

#[tauri::command]
fn list_packs() -> Vec<BuiltinPackMeta> {
    client::list_builtin_packs().to_vec()
}

#[tauri::command]
async fn list_pack_catalog() -> Result<Vec<PackCatalogEntry>, String> {
    tauri::async_runtime::spawn_blocking(client::list_all_packs)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn start_daemon(app: AppHandle<Wry>, volume: Option<i64>) -> Result<DaemonStatus, String> {
    let state = app.state::<AppState>();
    if state.is_quitting.load(Ordering::Acquire) {
        return Err("Thocci is shutting down".to_owned());
    }
    let lock = Arc::clone(&state.engine_lock);
    let preview = Arc::clone(&state.preview);
    let app_check = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if app_check
            .state::<AppState>()
            .is_quitting
            .load(Ordering::Acquire)
        {
            preview.quiesce();
            return Err("Thocci is shutting down".to_owned());
        }
        let exe = resolve_daemon_exe().map_err(|err| err.to_string())?;
        let started = client::start(
            &exe,
            StartOptions {
                pack_dir: None,
                volume,
                owner_pid: Some(desktop_session_owner_pid(&app_check)),
            },
        )
        .map_err(|err| err.to_string());
        if started.is_err() {
            preview.quiesce();
        }
        started
    })
    .await
    .map_err(|err| err.to_string())?;

    match result {
        Ok(status) => {
            if app.state::<AppState>().is_quitting.load(Ordering::Acquire) {
                let lock = Arc::clone(&app.state::<AppState>().engine_lock);
                let preview = Arc::clone(&app.state::<AppState>().preview);
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    preview.quiesce();
                    let _ = client::stop();
                })
                .await;
                return Err("Thocci is shutting down".to_owned());
            }
            broadcast_status(&app, &status);
            Ok(status)
        }
        Err(err) => {
            let st = tauri::async_runtime::spawn_blocking(client::status)
                .await
                .ok();
            if let Some(st) = st {
                broadcast_status(&app, &st);
            }
            Err(err)
        }
    }
}

#[tauri::command]
async fn stop_daemon(app: AppHandle<Wry>) -> Result<DaemonStatus, String> {
    let state = app.state::<AppState>();
    // Immediately quiesce preview audio and block new previews before waiting on engine_lock.
    state.playback_enabled.store(false, Ordering::Release);
    state.preview.quiesce();

    let lock = Arc::clone(&state.engine_lock);
    let preview = Arc::clone(&state.preview);
    let status = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        preview.quiesce();
        client::stop().map_err(|err| err.to_string())?;
        preview.shutdown();
        Ok::<DaemonStatus, String>(client::status())
    })
    .await
    .map_err(|err| err.to_string())??;

    broadcast_status(&app, &status);
    Ok(status)
}

#[tauri::command]
async fn toggle_daemon(app: AppHandle<Wry>) -> Result<DaemonStatus, String> {
    toggle_daemon_internal(app).await
}

pub(crate) async fn toggle_daemon_internal(app: AppHandle<Wry>) -> Result<DaemonStatus, String> {
    let state = app.state::<AppState>();
    let lock = Arc::clone(&state.engine_lock);
    let preview = Arc::clone(&state.preview);
    let app_check = app.clone();

    // If a daemon is currently running, quiesce preview audio immediately so
    // held keys / delayed preview clicks stay silent while acquiring engine_lock.
    if state.playback_enabled.load(Ordering::Acquire) {
        state.playback_enabled.store(false, Ordering::Release);
        state.preview.quiesce();
    }

    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if client::running_pid().is_some() {
            preview.quiesce();
            client::stop().map_err(|err| err.to_string())?;
            preview.shutdown();
            Ok::<DaemonStatus, String>(client::status())
        } else {
            if app_check
                .state::<AppState>()
                .is_quitting
                .load(Ordering::Acquire)
            {
                preview.quiesce();
                return Err("Thocci is shutting down".to_owned());
            }
            let exe = resolve_daemon_exe().map_err(|err| err.to_string())?;
            let started = client::start(
                &exe,
                StartOptions {
                    pack_dir: None,
                    volume: None,
                    owner_pid: Some(desktop_session_owner_pid(&app_check)),
                },
            )
            .map_err(|err| err.to_string());
            if started.is_err() {
                preview.quiesce();
            }
            started
        }
    })
    .await
    .map_err(|err| err.to_string())?;

    match result {
        Ok(status) => {
            if status.running && app.state::<AppState>().is_quitting.load(Ordering::Acquire) {
                let lock = Arc::clone(&app.state::<AppState>().engine_lock);
                let preview = Arc::clone(&app.state::<AppState>().preview);
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    preview.quiesce();
                    let _ = client::stop();
                })
                .await;
                return Err("Thocci is shutting down".to_owned());
            }
            broadcast_status(&app, &status);
            Ok(status)
        }
        Err(err) => {
            let st = tauri::async_runtime::spawn_blocking(client::status)
                .await
                .ok();
            if let Some(st) = st {
                broadcast_status(&app, &st);
            }
            Err(err)
        }
    }
}

#[tauri::command]
async fn set_volume(app: AppHandle<Wry>, level: i64) -> Result<DaemonStatus, String> {
    let lock = Arc::clone(&app.state::<AppState>().engine_lock);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let res = client::set_volume(level).map_err(|err| err.to_string());
        let st = client::status();
        (res, st)
    })
    .await
    .map_err(|err| err.to_string())?;

    broadcast_status(&app, &result.1);
    result.0.map(|_| result.1)
}

#[tauri::command]
async fn set_pack(app: AppHandle<Wry>, pack_id: String) -> Result<DaemonStatus, String> {
    let state = app.state::<AppState>();
    let lock = Arc::clone(&state.engine_lock);
    let preview = Arc::clone(&state.preview);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let res = client::set_pack(&pack_id).map_err(|err| err.to_string());
        if res.is_ok() {
            preview.invalidate_cache();
        }
        let st = client::status();
        (res, st)
    })
    .await
    .map_err(|err| err.to_string())?;

    broadcast_status(&app, &result.1);
    result.0.map(|_| result.1)
}

#[tauri::command]
async fn set_stereo(app: AppHandle<Wry>, enabled: bool) -> Result<DaemonStatus, String> {
    let lock = Arc::clone(&app.state::<AppState>().engine_lock);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let res = client::set_stereo(enabled).map_err(|err| err.to_string());
        let st = client::status();
        (res, st)
    })
    .await
    .map_err(|err| err.to_string())?;

    broadcast_status(&app, &result.1);
    result.0.map(|_| result.1)
}

#[tauri::command]
async fn import_wav_pack(
    app: AppHandle<Wry>,
    path: String,
    name: Option<String>,
) -> Result<ImportResult, String> {
    import_wav_from_path(app, PathBuf::from(path), name).await
}

#[tauri::command]
async fn pick_and_import_wav(app: AppHandle<Wry>) -> Result<Option<ImportResult>, String> {
    #[cfg(target_os = "linux")]
    let demoted_layer = if layer_shell::is_active() {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let _ = app.run_on_main_thread(move || {
            layer_shell::set_panel_modal_dialog_open("main", true);
            let _ = ready_tx.send(());
        });
        let _ = ready_rx.recv_timeout(std::time::Duration::from_millis(250));
        true
    } else {
        false
    };
    #[cfg(not(target_os = "linux"))]
    let demoted_layer = false;

    let _ = app.emit_to("main", "thocci://file-dialog-state", true);

    let (tx, rx) = std::sync::mpsc::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_title("Import WAV soundpack")
        .add_filter("WAV Audio (*.wav)", &["wav", "WAV"]);

    // On macOS, Windows, and non-layer-shell Linux sessions, attach the main
    // window as modal parent so the picker stays strictly above Thocci.
    if !demoted_layer {
        if let Some(main_win) = app.get_webview_window("main") {
            builder = builder.set_parent(&main_win);
        }
    }

    builder.pick_file(move |file_path| {
        let _ = tx.send(file_path);
    });

    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|err| err.to_string());

    #[cfg(target_os = "linux")]
    if demoted_layer {
        let app_restore = app.clone();
        let _ = app.run_on_main_thread(move || {
            layer_shell::set_panel_modal_dialog_open("main", false);
            if let Some(main_win) = app_restore.get_webview_window("main") {
                let _ = main_win.set_focus();
            }
        });
    }
    let _ = app.emit_to("main", "thocci://file-dialog-state", false);

    let Some(file_path) = picked? else {
        return Ok(None);
    };
    let path = file_path
        .into_path()
        .map_err(|err| format!("Selected file is not a local path: {err}"))?;

    let imported = import_wav_from_path(app, path, None).await?;
    Ok(Some(imported))
}

async fn import_wav_from_path(
    app: AppHandle<Wry>,
    path: PathBuf,
    name: Option<String>,
) -> Result<ImportResult, String> {
    let lock = Arc::clone(&app.state::<AppState>().engine_lock);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let imported =
            soundpack::import_wav(&path, name.as_deref()).map_err(|err| err.to_string())?;
        let catalog = client::list_all_packs();
        let status = client::status();
        Ok::<ImportResult, String>(ImportResult {
            imported,
            catalog,
            status,
        })
    })
    .await
    .map_err(|err| err.to_string())??;

    let _ = app.emit("thocci://catalog-changed", &result.catalog);
    broadcast_status(&app, &result.status);
    Ok(result)
}

#[tauri::command]
async fn delete_imported_pack(
    app: AppHandle<Wry>,
    pack_id: String,
) -> Result<DeleteResult, String> {
    let state = app.state::<AppState>();
    let lock = Arc::clone(&state.engine_lock);
    let preview = Arc::clone(&state.preview);
    let (result, prefs_changed) = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let outcome = client::delete_imported_pack(&pack_id).map_err(|err| err.to_string())?;
        preview.invalidate_cache();

        let (updated_prefs, prefs_changed) =
            match prefs::set_pack_pinned(&outcome.deleted.id, false, soundpack::is_known_pack) {
                Ok(pin_res) => (
                    pin_res.prefs,
                    matches!(pin_res.status, PinMutationStatus::Unpinned),
                ),
                Err(_) => (prefs::load_prefs(), false),
            };

        let catalog = client::list_all_packs();
        let status = client::status();
        Ok::<(DeleteResult, bool), String>((
            DeleteResult {
                deleted: outcome.deleted,
                switched_to_default: outcome.switched_to_default,
                catalog,
                status,
                prefs: updated_prefs,
            },
            prefs_changed,
        ))
    })
    .await
    .map_err(|err| err.to_string())??;

    let _ = app.emit("thocci://catalog-changed", &result.catalog);
    if prefs_changed {
        let _ = app.emit("thocci://prefs-changed", &result.prefs);
    }
    broadcast_status(&app, &result.status);
    Ok(result)
}

#[tauri::command]
async fn play_preview(
    app: AppHandle<Wry>,
    code: Option<String>,
    kind: Option<String>,
) -> Result<bool, String> {
    let state = app.state::<AppState>();
    if state.is_quitting.load(Ordering::Acquire) || !state.playback_enabled.load(Ordering::Acquire)
    {
        return Ok(false);
    }
    let preview = Arc::clone(&state.preview);
    let app_handle = app.clone();
    let kind_str = kind.unwrap_or_else(|| "down".to_owned());
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        if state.is_quitting.load(Ordering::Acquire)
            || !state.playback_enabled.load(Ordering::Acquire)
        {
            return Ok(false);
        }
        // Verify the shared engine is actually running and responsive before
        // playing a preview so Off, starting, failed, or tearing-down states
        // never emit sound from saved settings.
        let st = client::status();
        record_confirmed_status(&app_handle, &st);
        if state.is_quitting.load(Ordering::Acquire) || !st.running || !st.responsive {
            preview.quiesce();
            return Ok(false);
        }
        preview.play(code.as_deref(), &kind_str, &st.pack, st.volume, st.stereo)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn get_ui_prefs() -> Result<UiPrefs, String> {
    tauri::async_runtime::spawn_blocking(prefs::load_prefs)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn save_ui_prefs(app: AppHandle<Wry>, prefs_update: UiPrefsPatch) -> Result<UiPrefs, String> {
    let saved = tauri::async_runtime::spawn_blocking(move || prefs::patch_prefs(prefs_update))
        .await
        .map_err(|err| err.to_string())??;
    let _ = app.emit("thocci://prefs-changed", &saved);
    Ok(saved)
}

#[tauri::command]
async fn set_pack_pinned(
    app: AppHandle<Wry>,
    pack_id: String,
    pinned: bool,
) -> Result<PinMutationResult, String> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        prefs::set_pack_pinned(&pack_id, pinned, soundpack::is_known_pack)
    })
    .await
    .map_err(|err| err.to_string())??;

    if matches!(
        result.status,
        PinMutationStatus::Pinned | PinMutationStatus::Unpinned
    ) {
        let _ = app.emit("thocci://prefs-changed", &result.prefs);
    }
    Ok(result)
}

#[tauri::command]
async fn set_window_size(
    app: AppHandle<Wry>,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<UiPrefs, String> {
    let (saved, _) = tauri::async_runtime::spawn_blocking(move || {
        prefs::update_prefs(|current| {
            current.window_width = width;
            current.window_height = height;
            Ok(())
        })
    })
    .await
    .map_err(|err| err.to_string())??;

    let (w, h) = saved.effective_dashboard_size();
    #[cfg(target_os = "linux")]
    let handled_by_layer = if layer_shell::is_active() {
        let app_clone = app.clone();
        let _ = app_clone.run_on_main_thread(move || {
            layer_shell::center_panel("main", w as i32, h as i32);
        });
        true
    } else {
        false
    };
    #[cfg(not(target_os = "linux"))]
    let handled_by_layer = false;

    if !handled_by_layer {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.set_size(LogicalSize::new(f64::from(w), f64::from(h)));
            let _ = win.center();
        }
        platform::ensure_floating_overlay("Thocci", w, h, true, false);
    }
    let _ = app.emit("thocci://prefs-changed", &saved);
    Ok(saved)
}

#[tauri::command]
fn get_overlay_placement(app: AppHandle<Wry>) -> Result<Option<OverlayPlacement>, String> {
    #[cfg(target_os = "linux")]
    if layer_shell::is_active() {
        if let Some(cached) = layer_shell::get_cached_panel_placement("main") {
            return Ok(Some(cached));
        }
        let saved_rect = *app
            .state::<AppState>()
            .last_main_overlay_rect
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        return Ok(saved_rect.map(|(x, y, width, height)| {
            let (screen_width, screen_height) =
                layer_shell::current_monitor_logical_size().unwrap_or((1920, 1080));
            OverlayPlacement {
                layer_shell: true,
                x,
                y,
                width,
                height,
                screen_width,
                screen_height,
            }
        }));
    }
    let _ = app;
    Ok(None)
}

#[tauri::command]
fn set_overlay_input_fullscreen(app: AppHandle<Wry>, fullscreen: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if layer_shell::is_active() {
        app.run_on_main_thread(move || {
            layer_shell::set_panel_input_fullscreen("main", fullscreen);
        })
        .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (app, fullscreen);
    Ok(())
}

#[tauri::command]
async fn set_overlay_rect(
    app: AppHandle<Wry>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    persist_size: Option<bool>,
) -> Result<(), String> {
    let clamped_w = width.clamp(
        prefs::MIN_DASHBOARD_WIDTH as i32,
        prefs::MAX_DASHBOARD_WIDTH as i32,
    );
    let clamped_h = height.clamp(
        prefs::MIN_DASHBOARD_HEIGHT as i32,
        prefs::MAX_DASHBOARD_HEIGHT as i32,
    );

    #[cfg(target_os = "linux")]
    if layer_shell::is_active() {
        let clamped_x = x.clamp(-clamped_w + 120, 7680);
        let clamped_y = y.clamp(0, 4320);
        *app.state::<AppState>()
            .last_main_overlay_rect
            .lock()
            .unwrap_or_else(|e| e.into_inner()) =
            Some((clamped_x, clamped_y, clamped_w, clamped_h));
        let _ = app.run_on_main_thread(move || {
            layer_shell::set_panel_rect(
                "main",
                layer_shell::PanelRect {
                    x: clamped_x,
                    y: clamped_y,
                    width: clamped_w,
                    height: clamped_h,
                },
                false,
            );
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (x, y);

    if persist_size.unwrap_or(false) {
        let (saved, _) = tauri::async_runtime::spawn_blocking(move || {
            prefs::update_prefs(|current| {
                current.window_width = Some(clamped_w as u32);
                current.window_height = Some(clamped_h as u32);
                Ok(())
            })
        })
        .await
        .map_err(|e| e.to_string())??;
        let _ = app.emit("thocci://prefs-changed", &saved);
    }

    Ok(())
}

#[tauri::command]
fn get_quick_actions_placement(app: AppHandle<Wry>) -> Option<QuickActionsPlacement> {
    app.state::<AppState>()
        .last_quick_actions_placement
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[tauri::command]
fn set_quick_actions_height(
    window: tauri::WebviewWindow<Wry>,
    app: AppHandle<Wry>,
    height: f64,
) -> Result<f64, String> {
    if window.label() != "quick-actions" {
        return Err(
            "set_quick_actions_height is restricted to the Quick Actions popover".to_owned(),
        );
    }
    tray::resize_quick_actions_window(&app, height)
}

#[tauri::command]
async fn complete_onboarding(app: AppHandle<Wry>) -> Result<UiPrefs, String> {
    let (saved, _) = tauri::async_runtime::spawn_blocking(|| {
        prefs::update_prefs(|current| {
            current.onboarding_completed = true;
            Ok(())
        })
    })
    .await
    .map_err(|err| err.to_string())??;

    configure_main_window_for_mode(&app, true, &saved);
    ensure_tray_initialized_async(&app).await;
    let _ = app.emit("thocci://prefs-changed", &saved);
    Ok(saved)
}

#[tauri::command]
async fn get_platform_info(app: AppHandle<Wry>) -> Result<PlatformInfo, String> {
    let tray_available = app
        .state::<AppState>()
        .tray_available
        .load(Ordering::Acquire);
    tauri::async_runtime::spawn_blocking(move || {
        let exe = resolve_daemon_exe().unwrap_or_else(|_| PathBuf::from("thocci"));
        let app_exe = current_app_exe().unwrap_or_else(|| exe.clone());
        platform::collect_platform_info(tray_available, &exe, &app_exe)
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
fn open_dashboard(app: AppHandle<Wry>, route: Option<String>) -> Result<(), String> {
    show_dashboard_window(&app, route)
}

#[tauri::command]
fn close_dashboard(app: AppHandle<Wry>) -> Result<(), String> {
    handle_main_window_close(&app);
    Ok(())
}

#[tauri::command]
fn open_quick_actions(app: AppHandle<Wry>) -> Result<(), String> {
    tray::show_quick_actions_window(&app, None);
    Ok(())
}

#[tauri::command]
fn hide_quick_actions(app: AppHandle<Wry>) -> Result<(), String> {
    tray::hide_quick_actions_window(&app);
    Ok(())
}

#[tauri::command]
async fn check_for_update(app: AppHandle<Wry>) -> Result<updater::UpdateInfo, String> {
    updater::check_for_update(&app).await
}

#[tauri::command]
async fn install_update(app: AppHandle<Wry>) -> Result<(), String> {
    updater::install_pending_update(app).await
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || (!trimmed.starts_with("https://") && !trimmed.starts_with("mailto:"))
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Only valid https:// or mailto: URLs can be opened.".into());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to open link: {e}"))?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to open link: {e}"))?;
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to open link: {e}"))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err("Opening external links is not supported on this platform.".into())
}

#[tauri::command]
async fn quit_app(app: AppHandle<Wry>) -> Result<(), String> {
    shutdown_and_exit(app).await;
    Ok(())
}

#[tauri::command]
async fn uninstall_app(app: AppHandle<Wry>, keep_data: Option<bool>) -> Result<(), String> {
    let exe =
        current_app_exe().ok_or_else(|| "Could not locate the Thocci executable.".to_owned())?;
    let info = uninstall::collect_uninstall_info(&exe);
    if !info.supported {
        return Err(info.summary);
    }

    let state = app.state::<AppState>();
    state.is_quitting.store(true, Ordering::Release);
    state.playback_enabled.store(false, Ordering::Release);
    state.preview.quiesce();
    state.shutdown_started.store(true, Ordering::Release);

    tray::shutdown_tray(&app).await;
    let lock = Arc::clone(&state.engine_lock);
    let preview = Arc::clone(&state.preview);
    let keep = keep_data.unwrap_or(false);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = client::stop();
        preview.shutdown();
        uninstall::execute_in_app_uninstall(keep)
    })
    .await
    .map_err(|err| err.to_string())?;

    if let Err(err) = outcome {
        state.is_quitting.store(false, Ordering::Release);
        state.shutdown_started.store(false, Ordering::Release);
        return Err(err);
    }

    app.exit(0);
    Ok(())
}

pub fn run_standalone_uninstall(args: &[String]) -> u8 {
    uninstall::run_standalone_uninstall(args)
}

pub(crate) async fn shutdown_and_exit(app: AppHandle<Wry>) {
    floating::shutdown(&app);
    let state = app.state::<AppState>();
    state.is_quitting.store(true, Ordering::Release);
    state.playback_enabled.store(false, Ordering::Release);
    state.preview.quiesce();
    if state.shutdown_started.swap(true, Ordering::AcqRel) {
        return;
    }

    tray::shutdown_tray(&app).await;
    let lock = Arc::clone(&state.engine_lock);
    let preview = Arc::clone(&state.preview);

    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = client::stop();
        preview.shutdown();
    })
    .await;

    app.exit(0);
}

fn shutdown_sync_on_exit(app: &AppHandle<Wry>) {
    let state = app.state::<AppState>();
    #[cfg(target_os = "linux")]
    if state.exiting_to_tray.load(Ordering::Acquire) {
        // Idle UI handoff to the lightweight external `thocci tray` host:
        // tear down local preview playback only, keeping the audio daemon alive.
        state.preview.shutdown();
        return;
    }
    state.is_quitting.store(true, Ordering::Release);
    state.playback_enabled.store(false, Ordering::Release);
    state.preview.shutdown();
    if state.shutdown_started.swap(true, Ordering::AcqRel) {
        return;
    }
    let _guard = state.engine_lock.lock().unwrap_or_else(|e| e.into_inner());
    let _ = client::stop();
}

pub(crate) fn schedule_main_reap(app: &AppHandle<Wry>) {
    schedule_window_reap(app, "main", MAIN_IDLE_REAP_DELAY);
}

pub(crate) fn schedule_quick_actions_reap(app: &AppHandle<Wry>) {
    schedule_window_reap(app, "quick-actions", QUICK_ACTIONS_IDLE_REAP_DELAY);
}

fn schedule_window_reap(app: &AppHandle<Wry>, label: &'static str, delay: Duration) {
    let state = app.state::<AppState>();
    if state.is_quitting.load(Ordering::Acquire) || !state.tray_available.load(Ordering::Acquire) {
        return;
    }
    let gen = match label {
        "main" => state.main_reap_gen.fetch_add(1, Ordering::AcqRel) + 1,
        _ => state.quick_actions_reap_gen.fetch_add(1, Ordering::AcqRel) + 1,
    };
    let app_clone = app.clone();
    let _ = std::thread::Builder::new()
        .name(format!("thocci-reap-{label}"))
        .spawn(move || {
            std::thread::sleep(delay);
            let state = app_clone.state::<AppState>();
            if state.is_quitting.load(Ordering::Acquire)
                || !state.tray_available.load(Ordering::Acquire)
            {
                return;
            }
            let current_gen = match label {
                "main" => state.main_reap_gen.load(Ordering::Acquire),
                _ => state.quick_actions_reap_gen.load(Ordering::Acquire),
            };
            if current_gen != gen {
                return;
            }
            let app_main = app_clone.clone();
            let _ = app_clone.run_on_main_thread(move || {
                let state = app_main.state::<AppState>();
                let latest_gen = match label {
                    "main" => state.main_reap_gen.load(Ordering::Acquire),
                    _ => state.quick_actions_reap_gen.load(Ordering::Acquire),
                };
                if latest_gen != gen || state.is_quitting.load(Ordering::Acquire) {
                    return;
                }
                let Some(win) = app_main.get_webview_window(label) else {
                    return;
                };
                #[cfg(target_os = "linux")]
                if layer_shell::is_active() {
                    if layer_shell::is_window_active(label) {
                        return;
                    }
                    layer_shell::unregister_window(label);
                } else if win.is_visible().unwrap_or(false) {
                    return;
                }
                #[cfg(not(target_os = "linux"))]
                if win.is_visible().unwrap_or(false) {
                    return;
                }

                // `win.destroy()` removes `label` from Tauri's window map asynchronously
                // on the next event-loop tick, so check for *other* windows explicitly.
                let any_other_window = app_main.webview_windows().keys().any(|k| k != label);
                let _ = win.destroy();
                if !any_other_window {
                    state.preview.invalidate_cache();
                    #[cfg(target_os = "linux")]
                    {
                        let ext_pid = state.external_tray_pid.load(Ordering::Acquire);
                        if ext_pid > 0 && thocci_core::process::pid_is_running(ext_pid) {
                            // Hand off completely to the pure-Rust `thocci tray` host
                            // so GTK, WebKit2GTK, and WebKitNetworkProcess exit and
                            // release ~400 MB RAM while audio + tray keep running.
                            state.exiting_to_tray.store(true, Ordering::Release);
                            app_main.exit(0);
                        }
                    }
                }
            });
        });
}

fn ensure_main_window(
    app: &AppHandle<Wry>,
    route: Option<&str>,
) -> Result<(tauri::WebviewWindow<Wry>, bool), String> {
    if let Some(existing) = app.get_webview_window("main") {
        return Ok((existing, false));
    }

    let ui_prefs = prefs::load_prefs();
    let (init_w, init_h) = if ui_prefs.onboarding_completed {
        ui_prefs.effective_dashboard_size()
    } else {
        (ONBOARDING_WIDTH as u32, ONBOARDING_HEIGHT as u32)
    };
    let url = match route {
        Some("soundpacks") => WebviewUrl::App("index.html?view=soundpacks".into()),
        Some("floating-keyboard") => WebviewUrl::App("index.html?view=floating-setup".into()),
        _ => WebviewUrl::App("index.html".into()),
    };

    let win = WebviewWindowBuilder::new(app, "main", url)
        .title("Thocci")
        .inner_size(f64::from(init_w), f64::from(init_h))
        .min_inner_size(480.0, 440.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(true)
        .center()
        .visible(false)
        .build()
        .map_err(|err| format!("Failed to recreate Home window: {err}"))?;

    #[cfg(not(target_os = "linux"))]
    {
        let _ = win.set_shadow(true);
    }

    Ok((win, true))
}

fn handle_main_window_close(app: &AppHandle<Wry>) {
    let state = app.state::<AppState>();
    let quitting = state.is_quitting.load(Ordering::Acquire);
    let has_tray = state.tray_available.load(Ordering::Acquire);
    if !quitting && has_tray {
        let _ = app.emit_to("main", "thocci://dashboard-hidden", ());
        #[cfg(target_os = "linux")]
        if layer_shell::is_active() {
            let _ = app.run_on_main_thread(|| {
                layer_shell::hide_window("main");
            });
        } else if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
        #[cfg(not(target_os = "linux"))]
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
        schedule_main_reap(app);
    } else if !quitting {
        // Hosts without a tray (or closing during onboarding):
        // closing the last window exits Thocci and stops playback cleanly.
        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            shutdown_and_exit(app_handle).await;
        });
    }
}

pub(crate) fn show_dashboard_window(
    app: &AppHandle<Wry>,
    route: Option<String>,
) -> Result<(), String> {
    tray::hide_quick_actions_window(app);

    let state = app.state::<AppState>();
    // Cancel any pending idle WebView destruction before showing or recreating.
    state.main_reap_gen.fetch_add(1, Ordering::AcqRel);

    let (win, created_now) = ensure_main_window(app, route.as_deref())?;
    let ui_prefs = prefs::load_prefs();

    #[cfg(target_os = "linux")]
    if layer_shell::is_active() {
        let app_clone = app.clone();
        let win_clone = win.clone();
        let route_clone = route.clone();
        let saved_rect = *state
            .last_main_overlay_rect
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ = app.run_on_main_thread(move || {
            if created_now {
                let (mon_w, mon_h) =
                    layer_shell::current_monitor_logical_size().unwrap_or((1920, 1080));
                let (init_w, init_h) = if ui_prefs.onboarding_completed {
                    let (dw, dh) = ui_prefs.effective_dashboard_size();
                    prefs::fit_dashboard_size_to_work_area(
                        dw,
                        dh,
                        mon_w.max(320) as u32,
                        mon_h.max(320) as u32,
                    )
                } else {
                    (ONBOARDING_WIDTH as u32, ONBOARDING_HEIGHT as u32)
                };
                let main_rect = match saved_rect {
                    Some((sx, sy, sw, sh))
                        if ui_prefs.onboarding_completed
                            && sw > 0
                            && sh > 0
                            && sx < mon_w - 80
                            && sy < mon_h - 80 =>
                    {
                        layer_shell::PanelRect {
                            x: sx,
                            y: sy,
                            width: sw.min(mon_w),
                            height: sh.min(mon_h),
                        }
                    }
                    _ => layer_shell::PanelRect {
                        x: ((mon_w - init_w as i32) / 2).max(0),
                        y: ((mon_h - init_h as i32) / 2).max(0),
                        width: init_w as i32,
                        height: init_h as i32,
                    },
                };
                *app_clone
                    .state::<AppState>()
                    .last_main_overlay_rect
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) =
                    Some((main_rect.x, main_rect.y, main_rect.width, main_rect.height));
                let _ = layer_shell::setup_window(
                    &app_clone,
                    &win_clone,
                    "thocci-dashboard",
                    layer_shell::LayerKind::FloatingPanel,
                    main_rect,
                );
            }
            let _ = win_clone.show();
            let _ = win_clone.set_focus();
            if !created_now {
                if let Some(placement) = layer_shell::get_cached_panel_placement("main") {
                    let _ = app_clone.emit_to("main", "thocci://overlay-placement", placement);
                }
                if let Some(view) = route_clone {
                    let _ =
                        app_clone.emit_to("main", "thocci://navigate", NavigatePayload { view });
                }
                let _ = app_clone.emit_to("main", "thocci://dashboard-shown", ());
            }
        });
        return Ok(());
    }

    if created_now {
        configure_main_window_for_mode(app, ui_prefs.onboarding_completed, &ui_prefs);
    }

    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();

    if !created_now {
        if let Some(view) = route {
            let _ = app.emit_to("main", "thocci://navigate", NavigatePayload { view });
        }
        let _ = app.emit_to("main", "thocci://dashboard-shown", ());
    }
    Ok(())
}

fn fitted_dashboard_size_for_window(
    win: &tauri::WebviewWindow<Wry>,
    desired_w: u32,
    desired_h: u32,
) -> (u32, u32) {
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let scale = m.scale_factor().max(0.5);
        let wa = m.work_area();
        let work_w = (f64::from(wa.size.width) / scale).round() as u32;
        let work_h = (f64::from(wa.size.height) / scale).round() as u32;
        return prefs::fit_dashboard_size_to_work_area(desired_w, desired_h, work_w, work_h);
    }
    (desired_w, desired_h)
}

fn configure_main_window_for_mode(app: &AppHandle<Wry>, dashboard_mode: bool, ui_prefs: &UiPrefs) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };

    let (desired_w, desired_h) = if dashboard_mode {
        ui_prefs.effective_dashboard_size()
    } else {
        (ONBOARDING_WIDTH as u32, ONBOARDING_HEIGHT as u32)
    };

    #[cfg(target_os = "linux")]
    if layer_shell::is_active() {
        let (mon_w, mon_h) = layer_shell::current_monitor_logical_size().unwrap_or((1920, 1080));
        let (target_w, target_h) = if dashboard_mode {
            prefs::fit_dashboard_size_to_work_area(
                desired_w,
                desired_h,
                mon_w.max(320) as u32,
                mon_h.max(320) as u32,
            )
        } else {
            (desired_w, desired_h)
        };
        let _ = app.run_on_main_thread(move || {
            layer_shell::center_panel("main", target_w as i32, target_h as i32);
        });
        return;
    }

    if dashboard_mode {
        let (target_w, target_h) = fitted_dashboard_size_for_window(&win, desired_w, desired_h);
        let _ = win.set_resizable(true);
        let _ = win.set_min_size(Some(LogicalSize::new(
            f64::from(prefs::MIN_DASHBOARD_WIDTH),
            f64::from(prefs::MIN_DASHBOARD_HEIGHT),
        )));
        let _ = win.set_size(LogicalSize::new(f64::from(target_w), f64::from(target_h)));
        let _ = win.center();
        platform::ensure_floating_overlay("Thocci", target_w, target_h, true, false);
    } else {
        let _ = win.set_min_size(Some(LogicalSize::new(ONBOARDING_WIDTH, ONBOARDING_HEIGHT)));
        let _ = win.set_size(LogicalSize::new(ONBOARDING_WIDTH, ONBOARDING_HEIGHT));
        let _ = win.set_resizable(false);
        let _ = win.center();
        platform::ensure_floating_overlay("Thocci", desired_w, desired_h, true, false);
    }
}

fn ensure_tray_initialized(app: &AppHandle<Wry>) {
    let state = app.state::<AppState>();
    if state.tray_available.load(Ordering::Acquire) {
        return;
    }
    let running = client::running_pid().is_some();
    if tray::setup_tray(app, running) {
        state.tray_available.store(true, Ordering::Release);
    }
}

async fn ensure_tray_initialized_async(app: &AppHandle<Wry>) {
    let state = app.state::<AppState>();
    if state.tray_available.load(Ordering::Acquire) {
        return;
    }
    let running = client::running_pid().is_some();
    if tray::setup_tray_async(app, running).await {
        state.tray_available.store(true, Ordering::Release);
    }
}

fn record_confirmed_status(app: &AppHandle<Wry>, status: &DaemonStatus) {
    let state = app.state::<AppState>();
    let quitting = state.is_quitting.load(Ordering::Acquire);
    let allowed = !quitting && status.running && status.responsive;
    state
        .confirmed_stereo
        .store(status.stereo, Ordering::Release);
    state.playback_enabled.store(allowed, Ordering::Release);
    state.preview.set_enabled(allowed);
    state.has_confirmed_status.store(true, Ordering::Release);
}

fn broadcast_status(app: &AppHandle<Wry>, status: &DaemonStatus) {
    record_confirmed_status(app, status);
    tray::refresh_tray_status(app, status.running);
    let _ = app.emit("thocci://state-changed", status);
}

fn desktop_session_owner_pid(app: &AppHandle<Wry>) -> u32 {
    #[cfg(target_os = "linux")]
    {
        let ext = app
            .state::<AppState>()
            .external_tray_pid
            .load(Ordering::Acquire);
        if ext > 0 {
            return ext;
        }
    }
    let _ = app;
    std::process::id()
}

pub(crate) fn current_app_exe() -> Option<PathBuf> {
    let raw = std::env::current_exe().ok()?;
    let normalized = normalize_exe_path(raw);
    normalized.is_file().then_some(normalized)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn resolve_sibling_cli_exe() -> Option<PathBuf> {
    let current = current_app_exe()?;
    let sibling_name = if cfg!(windows) {
        "thocci.exe"
    } else {
        "thocci"
    };
    let candidate = current.parent()?.join(sibling_name);
    if candidate.is_file() && candidate != current && sibling_cli_matches_version(&candidate) {
        Some(candidate)
    } else {
        None
    }
}

/// Outside macOS, prefer a version-matched sibling `thocci` CLI for the background
/// daemon so the headless audio engine links only ~6 libraries instead of 145
/// GTK/WebKit shared libraries (~25 MiB RAM savings). Falls back cleanly to
/// `thocci-app daemon ...` if no matching sibling CLI exists (e.g. dev builds
/// or immediately after a desktop-only in-app update).
/// macOS always uses this app image so the capture broker can authenticate its
/// daemon with the same designated code requirement, including ad-hoc builds.
fn resolve_daemon_exe() -> std::io::Result<PathBuf> {
    static CACHED: OnceLock<PathBuf> = OnceLock::new();
    if let Some(cached) = CACHED.get() {
        if cached.is_file() {
            return Ok(cached.clone());
        }
    }

    // macOS capture IPC authenticates peers against this executable's code
    // identity. Run the daemon from the same image, including ad-hoc dev builds.
    #[cfg(not(target_os = "macos"))]
    if let Some(candidate) = resolve_sibling_cli_exe() {
        let _ = CACHED.set(candidate.clone());
        return Ok(candidate);
    }

    let current = normalize_exe_path(std::env::current_exe()?);
    if current.is_file() {
        let _ = CACHED.set(current.clone());
    }
    Ok(current)
}

/// On Linux, if the running executable is replaced on disk (e.g. during an
/// upgrade), `/proc/self/exe` resolves with a trailing `" (deleted)"` suffix.
/// Strip that suffix if the replacement path exists on disk so spawning the
/// daemon never fails with `ENOENT`.
fn normalize_exe_path(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Some(s) = path.to_str() {
        if let Some(stripped) = s.strip_suffix(" (deleted)") {
            let candidate = PathBuf::from(stripped);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    path
}

#[cfg(not(target_os = "macos"))]
fn sibling_cli_matches_version(candidate: &PathBuf) -> bool {
    let mut cmd = std::process::Command::new(candidate);
    cmd.arg("--version")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(out) = cmd.output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let expected = format!("thocci {}", thocci_core::VERSION);
    String::from_utf8_lossy(&out.stdout).trim() == expected
}

fn parse_anchor_from_args(args: &[String]) -> Option<Rect> {
    let mut x = None;
    let mut y = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--anchor-x" if i + 1 < args.len() => {
                x = args[i + 1].parse::<i32>().ok();
                i += 2;
            }
            "--anchor-y" if i + 1 < args.len() => {
                y = args[i + 1].parse::<i32>().ok();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let (ax, ay) = (x?, y?);
    if ax > 0 || ay > 0 {
        Some(Rect {
            position: tauri::Position::Physical(PhysicalPosition::new(ax, ay)),
            size: tauri::Size::Physical(PhysicalSize::new(24, 24)),
        })
    } else {
        None
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    thocci_core::audio::apply_low_latency_env();
    #[cfg(target_os = "linux")]
    layer_shell::silence_ayatana_deprecation_warning();

    let builder = tauri::Builder::default().manage(AppState::default());
    #[cfg(target_os = "macos")]
    let builder = builder.manage(floating::macos::Service::default());

    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|arg| arg == "--quit") {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    shutdown_and_exit(app_handle).await;
                });
                return;
            }
            if args.iter().any(|arg| arg == "--sync-status") {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Ok(st) = tauri::async_runtime::spawn_blocking(client::status).await {
                        broadcast_status(&app_handle, &st);
                    }
                });
                return;
            }
            if args.iter().any(|arg| arg == "--quick-actions") {
                let anchor = parse_anchor_from_args(&args);
                tray::toggle_quick_actions_anchored(app, anchor);
                return;
            }
            let route = if args.iter().any(|arg| arg == "--soundpacks") {
                Some("soundpacks".to_owned())
            } else {
                None
            };
            let _ = show_dashboard_window(app, route);
        }))
        .setup(|app| {
            let handle = app.handle();
            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--quit" || a == "--sync-status") {
                #[cfg(target_os = "linux")]
                app.state::<AppState>()
                    .exiting_to_tray
                    .store(true, Ordering::Release);
                handle.exit(0);
                return Ok(());
            }

            floating::startup(handle);

            // Probe Wayland layer-shell upfront so both Dashboard and
            // `--quick-actions` cold starts use native Overlay surfaces.
            #[cfg(target_os = "linux")]
            let layer_available = layer_shell::init_runtime(handle);
            #[cfg(not(target_os = "linux"))]
            let layer_available = false;

            // Stop any stale desktop-owned daemon whose previous owner exited
            // unexpectedly, while preserving an active external-tray or CLI session.
            #[cfg(target_os = "linux")]
            let session_owner_pid =
                tray::probe_external_tray_pid().unwrap_or_else(std::process::id);
            #[cfg(not(target_os = "linux"))]
            let session_owner_pid = std::process::id();
            let _ = client::reconcile_stale_desktop_session(session_owner_pid);
            let initial_status = client::status();
            record_confirmed_status(handle, &initial_status);

            // Ensure script/portable Windows installs register in Control Panel & Installed apps.
            #[cfg(windows)]
            let _ = std::thread::Builder::new()
                .name("thocci-win-reg".to_owned())
                .spawn(uninstall::ensure_windows_control_panel_registration);

            let ui_prefs = prefs::load_prefs();
            let (init_w, init_h) = if ui_prefs.onboarding_completed {
                ui_prefs.effective_dashboard_size()
            } else {
                (ONBOARDING_WIDTH as u32, ONBOARDING_HEIGHT as u32)
            };

            if ui_prefs.onboarding_completed {
                ensure_tray_initialized(handle);
            }

            let launch_quick_actions =
                ui_prefs.onboarding_completed && args.iter().any(|a| a == "--quick-actions");

            if launch_quick_actions {
                let anchor = parse_anchor_from_args(&args);
                tray::show_quick_actions_window(handle, anchor);
                return Ok(());
            }

            let initial_route =
                if ui_prefs.onboarding_completed && args.iter().any(|a| a == "--soundpacks") {
                    Some("soundpacks")
                } else {
                    None
                };
            let (main_win, _) =
                ensure_main_window(handle, initial_route).map_err(std::io::Error::other)?;

            #[cfg(target_os = "linux")]
            let layer_enabled = if layer_available {
                let (mon_w, mon_h) =
                    layer_shell::current_monitor_logical_size().unwrap_or((1920, 1080));
                let (fit_w, fit_h) = if ui_prefs.onboarding_completed {
                    prefs::fit_dashboard_size_to_work_area(
                        init_w,
                        init_h,
                        mon_w.max(320) as u32,
                        mon_h.max(320) as u32,
                    )
                } else {
                    (init_w, init_h)
                };
                let main_rect = layer_shell::PanelRect {
                    x: ((mon_w - fit_w as i32) / 2).max(0),
                    y: ((mon_h - fit_h as i32) / 2).max(0),
                    width: fit_w as i32,
                    height: fit_h as i32,
                };
                *app.state::<AppState>()
                    .last_main_overlay_rect
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) =
                    Some((main_rect.x, main_rect.y, main_rect.width, main_rect.height));
                layer_shell::setup_window(
                    handle,
                    &main_win,
                    "thocci-dashboard",
                    layer_shell::LayerKind::FloatingPanel,
                    main_rect,
                )
            } else {
                false
            };
            #[cfg(not(target_os = "linux"))]
            let layer_enabled = layer_available;

            if !layer_enabled {
                platform::register_hyprland_window_rules(init_w, init_h);
            }

            configure_main_window_for_mode(handle, ui_prefs.onboarding_completed, &ui_prefs);

            let _ = main_win.show();
            let _ = main_win.set_focus();
            if !layer_enabled {
                platform::ensure_floating_overlay("Thocci", init_w, init_h, true, false);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label();
            match (label, event) {
                ("quick-actions", WindowEvent::Focused(false)) => {
                    let app = window.app_handle();
                    let state = app.state::<AppState>();
                    let now = tray::now_ms();
                    let last_show = state.last_quick_actions_show_ms.load(Ordering::Acquire);
                    // Ignore transient focus loss while the WM floats/anchors the popup.
                    if now.saturating_sub(last_show) < 350 {
                        return;
                    }
                    state
                        .last_quick_actions_blur_ms
                        .store(now, Ordering::Release);
                    tray::hide_quick_actions_window(app);
                }
                ("quick-actions", WindowEvent::CloseRequested { api, .. }) => {
                    api.prevent_close();
                    tray::hide_quick_actions_window(window.app_handle());
                }
                ("main", WindowEvent::CloseRequested { api, .. }) => {
                    let app = window.app_handle();
                    let quitting = app.state::<AppState>().is_quitting.load(Ordering::Acquire);
                    if !quitting {
                        api.prevent_close();
                        handle_main_window_close(app);
                    }
                }
                #[cfg(windows)]
                (_, WindowEvent::ThemeChanged(_)) => {
                    tray::refresh_windows_tray_appearance(window.app_handle());
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            floating::set_floating_keyboard,
            floating::floating_keyboard_ready,
            floating::floating_keyboard_snapshot,
            floating::floating_keyboard_layout,
            floating::configure_floating_keyboard,
            floating::position_floating_keyboard,
            floating::drag_floating_keyboard,
            get_bootstrap_state,
            get_status,
            list_packs,
            list_pack_catalog,
            start_daemon,
            stop_daemon,
            toggle_daemon,
            set_volume,
            set_pack,
            set_stereo,
            import_wav_pack,
            pick_and_import_wav,
            delete_imported_pack,
            play_preview,
            get_ui_prefs,
            save_ui_prefs,
            set_pack_pinned,
            set_window_size,
            get_overlay_placement,
            set_overlay_input_fullscreen,
            set_overlay_rect,
            get_quick_actions_placement,
            set_quick_actions_height,
            complete_onboarding,
            get_platform_info,
            open_dashboard,
            close_dashboard,
            open_quick_actions,
            hide_quick_actions,
            check_for_update,
            install_update,
            open_external_url,
            quit_app,
            uninstall_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Thocci Tauri application")
        .run(|app, event| match event {
            RunEvent::ExitRequested { api, .. } => {
                let state = app.state::<AppState>();
                #[cfg(target_os = "linux")]
                if state.exiting_to_tray.load(Ordering::Acquire) {
                    shutdown_sync_on_exit(app);
                    return;
                }
                if !state.is_quitting.load(Ordering::Acquire)
                    && state.tray_available.load(Ordering::Acquire)
                {
                    // Keep the lightweight tray host + audio daemon running when all
                    // idle WebViews have been destroyed to save RAM.
                    api.prevent_exit();
                    return;
                }
                shutdown_sync_on_exit(app);
            }
            RunEvent::Exit => {
                floating::shutdown(app);
                shutdown_sync_on_exit(app);
            }
            _ => {}
        });
}
