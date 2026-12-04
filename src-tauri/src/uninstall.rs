//! Cross-platform app uninstallation and Windows Control Panel registration.
//!
//! Ensures non-technical users can remove Thocci cleanly without opening a terminal:
//! - **Windows**:
//!   - NSIS (`Thocci-Setup-x64.exe`) and MSI installs register in Windows Control Panel
//!     (*Programs and Features*) and *Settings -> Apps -> Installed apps* automatically.
//!   - Script (`install.ps1`) and portable installs self-register in
//!     `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Thocci-Local` pointing
//!     to `"<thocci-app.exe>" --uninstall`, so Control Panel and Settings uninstall work
//!     graphically with zero console window.
//! - **macOS**:
//!   - Standard `Thocci.app` in `/Applications` supports Finder -> Move to Trash and
//!     *System Settings -> General -> Storage -> Applications -> Delete*.
//!   - In-app uninstall stops the daemon, cleans local data/CLI, and moves `Thocci.app`
//!     to Trash (falling back to native admin prompt if `/Applications/Thocci.app` is
//!     admin-owned).
//! - **Linux**:
//!   - User-space installs (`~/.local/bin/thocci-app`) support in-app cleanup of binaries,
//!     XDG desktop entry, icons, and state; `.deb`/system packages direct users to their
//!     package manager (`sudo apt remove thocci`).

use std::path::{Path, PathBuf};

use serde::Serialize;

const BUNDLE_ID: &str = "dev.itzevhyx.thocci";

#[cfg(windows)]
const WINDOWS_UNINSTALL_ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
#[cfg(windows)]
const NSIS_UNINSTALL_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Thocci";
#[cfg(windows)]
const LOCAL_UNINSTALL_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Thocci-Local";
#[cfg(windows)]
const PUBLISHER: &str = "ItzEvhyx";
#[cfg(windows)]
const HOMEPAGE: &str = "https://trythocci.app";
#[cfg(windows)]
const HELP_URL: &str = "https://github.com/ItzEvhyx/Thocci";

/// Describes how Thocci is installed on this machine and how it can be uninstalled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UninstallInfo {
    /// Whether one-click in-app uninstall is available for this installation.
    pub supported: bool,
    /// Machine-readable installation/uninstall strategy:
    /// `"nsis"`, `"msi"`, `"windows-local"`, `"macos-app"`, `"linux-local"`,
    /// `"linux-package"`, or `"dev"`.
    pub method: String,
    /// Short description shown in the Uninstall confirmation modal / Setup guide.
    pub summary: String,
    /// Non-technical OS steps shown in Setup guide.
    pub manual_steps: Vec<String>,
}

/// Returns `true` when `exe` lives inside a Cargo build output directory
/// (`.../target/debug/...`, `.../target/release/...`, or `.../target/<triple>/...`).
/// Prevents dev runs from modifying Windows Control Panel entries or deleting build trees.
pub fn is_dev_build_path(exe: &Path) -> bool {
    let parts: Vec<String> = exe
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    for (idx, part) in parts.iter().enumerate() {
        if part == "target" {
            let next1 = parts.get(idx + 1).map(String::as_str);
            let next2 = parts.get(idx + 2).map(String::as_str);
            if matches!(next1, Some("debug" | "release"))
                || matches!(next2, Some("debug" | "release"))
            {
                return true;
            }
        }
    }
    false
}

/// Locate the enclosing `.app` bundle directory when running from
/// `<...>/Thocci.app/Contents/MacOS/<binary>` outside a Cargo dev build tree.
#[cfg(any(target_os = "macos", test))]
pub fn find_macos_app_bundle(exe: &Path) -> Option<PathBuf> {
    if is_dev_build_path(exe) {
        return None;
    }
    let macos_dir = exe.parent()?;
    if !macos_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("MacOS"))
    {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if !contents_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("Contents"))
    {
        return None;
    }
    let app_bundle = contents_dir.parent()?;
    let bundle_name = app_bundle.file_name().and_then(|n| n.to_str())?;
    if bundle_name.to_ascii_lowercase().ends_with(".app") {
        Some(app_bundle.to_path_buf())
    } else {
        None
    }
}

/// Extract an MSI GUID product code (`{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`) from
/// a Windows `UninstallString` such as `MsiExec.exe /I{...}` or `MsiExec.exe /X{...}`.
#[cfg(any(windows, test))]
pub fn extract_msi_product_code(uninstall_string: &str) -> Option<String> {
    let lower = uninstall_string.to_ascii_lowercase();
    if !lower.contains("msiexec") {
        return None;
    }
    let start = uninstall_string.find('{')?;
    let end = uninstall_string[start..].find('}')? + start;
    let candidate = &uninstall_string[start..=end];
    if candidate.len() == 38
        && candidate.starts_with('{')
        && candidate.ends_with('}')
        && candidate[1..37]
            .chars()
            .all(|ch| ch.is_ascii_hexdigit() || ch == '-')
    {
        Some(candidate.to_owned())
    } else {
        None
    }
}

/// Parse the leading executable path from a Windows `UninstallString` (quoted or unquoted).
#[cfg(any(windows, test))]
pub fn parse_uninstall_executable_path(uninstall_string: &str) -> Option<PathBuf> {
    let trimmed = uninstall_string.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        let path = rest[..end].trim();
        if path.is_empty() {
            None
        } else {
            Some(PathBuf::from(path))
        }
    } else {
        let first = trimmed.split_whitespace().next()?;
        Some(PathBuf::from(first))
    }
}

/// Build the Windows Control Panel `UninstallString` / `QuietUninstallString` for a local install.
#[cfg(any(windows, test))]
pub fn build_windows_uninstall_command(exe: &Path, quiet: bool) -> String {
    if quiet {
        format!("\"{}\" --uninstall --yes", exe.display())
    } else {
        format!("\"{}\" --uninstall", exe.display())
    }
}

/// Remove `dir_to_remove` from a semicolon-delimited Windows `PATH` value (case-insensitive,
/// ignoring trailing slashes). Returns `Some(updated)` only if the value changed.
#[cfg(any(windows, test))]
pub fn remove_dir_from_windows_path_str(current_path: &str, dir_to_remove: &str) -> Option<String> {
    let target = normalize_windows_dir(dir_to_remove);
    if target.is_empty() {
        return None;
    }
    let mut kept = Vec::new();
    let mut removed = false;
    for segment in current_path.split(';') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        if normalize_windows_dir(trimmed) == target {
            removed = true;
        } else {
            kept.push(trimmed);
        }
    }
    if removed {
        Some(kept.join(";"))
    } else {
        None
    }
}

#[cfg(any(windows, test))]
fn normalize_windows_dir(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// Return `true` if `exe` is installed in the user's `~/.local/bin` directory on Linux.
#[cfg(any(target_os = "linux", test))]
pub fn is_linux_user_space_install(exe: &Path, home: &Path) -> bool {
    if is_dev_build_path(exe) {
        return false;
    }
    let local_bin = home.join(".local").join("bin");
    exe.parent().is_some_and(|parent| parent == local_bin)
}

#[cfg(any(windows, test))]
fn classify_windows_uninstall(
    exe: &Path,
    has_nsis_uninstaller: bool,
    has_msi_product: bool,
) -> UninstallInfo {
    let manual_steps = vec![
        "Open Windows Settings -> Apps -> Installed apps (or Control Panel -> Programs and Features).".to_owned(),
        "Find Thocci in the list, click Uninstall, and follow the prompt — no terminal needed.".to_owned(),
        "Or click Uninstall Thocci below to launch removal right away.".to_owned(),
    ];

    if is_dev_build_path(exe) {
        return UninstallInfo {
            supported: false,
            method: "dev".to_owned(),
            summary: "In-app uninstall is disabled while running from a local development build."
                .to_owned(),
            manual_steps,
        };
    }

    if has_nsis_uninstaller {
        UninstallInfo {
            supported: true,
            method: "nsis".to_owned(),
            summary: "Stops Thocci's background sound engine and opens the Windows uninstaller."
                .to_owned(),
            manual_steps,
        }
    } else if has_msi_product {
        UninstallInfo {
            supported: true,
            method: "msi".to_owned(),
            summary: "Stops Thocci's background sound engine and opens Windows Installer removal."
                .to_owned(),
            manual_steps,
        }
    } else {
        UninstallInfo {
            supported: true,
            method: "windows-local".to_owned(),
            summary: "Stops Thocci, removes the desktop app, CLI, Start Menu shortcut, and Control Panel entry."
                .to_owned(),
            manual_steps,
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn classify_macos_uninstall(exe: &Path) -> UninstallInfo {
    let manual_steps = vec![
        "Quit Thocci first (press Cmd+Q or click the Thocci menu bar icon -> Quit Thocci)."
            .to_owned(),
        "Open Finder -> Applications and drag Thocci to the Trash (or right-click -> Move to Trash)."
            .to_owned(),
        "You can also remove Thocci from System Settings -> General -> Storage -> Applications."
            .to_owned(),
        "Or click Uninstall Thocci below to quit, clean up settings, and move Thocci.app to the Trash automatically."
            .to_owned(),
    ];

    if is_dev_build_path(exe) {
        return UninstallInfo {
            supported: false,
            method: "dev".to_owned(),
            summary: "In-app uninstall is disabled while running from a local development build."
                .to_owned(),
            manual_steps,
        };
    }

    if find_macos_app_bundle(exe).is_some() {
        UninstallInfo {
            supported: true,
            method: "macos-app".to_owned(),
            summary: "Stops the background sound engine, quits Thocci, removes any installed CLI, and moves Thocci.app to the Trash."
                .to_owned(),
            manual_steps,
        }
    } else {
        UninstallInfo {
            supported: false,
            method: "dev".to_owned(),
            summary: "Drag Thocci.app from Applications to the Trash after quitting Thocci."
                .to_owned(),
            manual_steps,
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn classify_linux_uninstall(exe: &Path, home: Option<&Path>) -> UninstallInfo {
    if is_dev_build_path(exe) {
        return UninstallInfo {
            supported: false,
            method: "dev".to_owned(),
            summary: "In-app uninstall is disabled while running from a local development build."
                .to_owned(),
            manual_steps: vec![
                "If installed via install.sh, run `thocci uninstall` in your terminal.".to_owned(),
                "If installed via the .deb package, run `sudo apt remove thocci` or use your Software Center.".to_owned(),
            ],
        };
    }

    if let Some(home_dir) = home {
        if is_linux_user_space_install(exe, home_dir) {
            return UninstallInfo {
                supported: true,
                method: "linux-local".to_owned(),
                summary: "Stops Thocci and removes the binaries in ~/.local/bin, app launcher entry, and icons."
                    .to_owned(),
                manual_steps: vec![
                    "Click Uninstall Thocci below, or run `thocci uninstall` in your terminal."
                        .to_owned(),
                ],
            };
        }
    }

    UninstallInfo {
        supported: false,
        method: "linux-package".to_owned(),
        summary: "Thocci is installed system-wide. Uninstall it using your Software Center or `sudo apt remove thocci`."
            .to_owned(),
        manual_steps: vec![
            "Open your system Software Center and remove Thocci, or run `sudo apt remove thocci` in your terminal."
                .to_owned(),
            "To also remove saved preferences and imported WAVs, delete ~/.local/state/thocci."
                .to_owned(),
        ],
    }
}

/// Inspect the running executable and host OS to determine uninstall capabilities & guidance.
pub fn collect_uninstall_info(exe: &Path) -> UninstallInfo {
    #[cfg(windows)]
    {
        let has_nsis = nsis_uninstaller_beside(exe).is_some();
        let has_msi = !has_nsis && find_windows_msi_product_code().is_some();
        classify_windows_uninstall(exe, has_nsis, has_msi)
    }
    #[cfg(target_os = "macos")]
    {
        classify_macos_uninstall(exe)
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        classify_linux_uninstall(exe, home.as_deref())
    }
}

/// On Windows, ensure script-installed (`install.ps1`) and portable copies of
/// `thocci-app.exe` appear in Control Panel (*Programs and Features*) and
/// *Settings -> Apps -> Installed apps* without interfering with NSIS or MSI installs.
#[cfg(windows)]
pub fn ensure_windows_control_panel_registration() {
    if cfg!(debug_assertions) {
        return;
    }
    let Some(exe) = crate::current_app_exe() else {
        return;
    };
    if is_dev_build_path(&exe) {
        return;
    }
    if nsis_uninstaller_beside(&exe).is_some() {
        // NSIS already manages `Uninstall\Thocci`; clean up any stale script entry.
        cleanup_stale_local_uninstall_key();
        return;
    }
    if has_valid_nsis_registration() || find_windows_msi_product_code().is_some() {
        return;
    }
    let _ = register_windows_local_uninstall_entry(&exe);
}

/// Standalone `--uninstall` entry point invoked directly by Windows Control Panel /
/// Settings -> Installed apps (runs before WebView2 / Tauri initialization so it is
/// instant and displays zero console window).
pub fn run_standalone_uninstall(args: &[String]) -> u8 {
    let quiet = args
        .iter()
        .any(|a| a == "--yes" || a == "-y" || a.eq_ignore_ascii_case("/S"));
    let keep_data = args.iter().any(|a| a == "--keep-data");

    #[cfg(windows)]
    {
        let Ok(raw_exe) = std::env::current_exe() else {
            return 1;
        };
        if is_dev_build_path(&raw_exe) {
            if !quiet {
                show_windows_message_box(
                    "Uninstall Thocci",
                    "Uninstall cannot be run from a local development build.",
                    false,
                );
            }
            return 1;
        }

        if let Some(nsis_uninst) = nsis_uninstaller_beside(&raw_exe) {
            stop_windows_thocci_processes(&raw_exe);
            let mut cmd = std::process::Command::new(&nsis_uninst);
            if quiet {
                cmd.arg("/S");
            }
            if !keep_data {
                cmd.arg("/DELETEAPPDATA");
            }
            return if cmd.spawn().is_ok() { 0 } else { 1 };
        }

        if !quiet {
            let confirmed = show_windows_confirm_box(
                "Uninstall Thocci",
                "Uninstall Thocci and remove the desktop app, CLI, Start Menu shortcut, and local settings?",
            );
            if !confirmed {
                return 0;
            }
        }

        if let Err(err) = perform_windows_local_uninstall(&raw_exe, keep_data) {
            if !quiet {
                show_windows_message_box(
                    "Uninstall Thocci",
                    &format!("Thocci could not be completely removed: {err}"),
                    true,
                );
            }
            return 1;
        }

        if !quiet {
            show_windows_message_box("Uninstall Thocci", "Thocci has been uninstalled.", false);
        }
        0
    }

    #[cfg(not(windows))]
    {
        let _ = (quiet, keep_data);
        eprintln!(
            "Use Thocci -> Setup guide -> Uninstall Thocci, or run `thocci uninstall` from your terminal."
        );
        1
    }
}

/// Perform the platform uninstall handoff initiated from the in-app Setup guide modal.
/// The caller (`lib.rs`) has already stopped the tray and audio daemon before calling
/// this function, and exits the application immediately if this returns `Ok(())`.
pub fn execute_in_app_uninstall(keep_data: bool) -> Result<(), String> {
    let exe = crate::current_app_exe()
        .ok_or_else(|| "Could not locate the Thocci executable.".to_owned())?;
    let info = collect_uninstall_info(&exe);
    if !info.supported {
        return Err(info.summary);
    }

    #[cfg(windows)]
    {
        if let Some(nsis_uninst) = nsis_uninstaller_beside(&exe) {
            let mut cmd = std::process::Command::new(&nsis_uninst);
            if !keep_data {
                cmd.arg("/DELETEAPPDATA");
            }
            cmd.spawn()
                .map_err(|err| format!("Could not launch the Windows uninstaller: {err}"))?;
            return Ok(());
        }
        if let Some(product_code) = find_windows_msi_product_code() {
            std::process::Command::new("msiexec.exe")
                .args(["/x", &product_code])
                .spawn()
                .map_err(|err| format!("Could not launch Windows Installer removal: {err}"))?;
            return Ok(());
        }
        perform_windows_local_uninstall(&exe, keep_data)?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        perform_macos_app_uninstall(&exe, keep_data)
    }

    #[cfg(target_os = "linux")]
    {
        perform_linux_local_uninstall(&exe, keep_data)
    }
}

// ── Windows implementation ────────────────────────────────────────────────────

#[cfg(windows)]
fn nsis_uninstaller_beside(exe: &Path) -> Option<PathBuf> {
    let candidate = exe.parent()?.join("uninstall.exe");
    candidate.is_file().then_some(candidate)
}

#[cfg(windows)]
fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn read_reg_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<(String, u32)> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };

    let subkey_w = wide_null(subkey);
    let val_w = wide_null(value_name);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let mut reg_type: u32 = 0;
        let mut size: u32 = 0;
        let query_len = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut size,
        );
        if query_len != ERROR_SUCCESS
            || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ)
            || size == 0
        {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        let mut actual_size = (buf.len() * std::mem::size_of::<u16>()) as u32;
        let status = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            buf.as_mut_ptr().cast::<u8>(),
            &mut actual_size,
        );
        RegCloseKey(hkey);
        if status != ERROR_SUCCESS {
            return None;
        }
        let len_u16 = (actual_size as usize) / 2;
        let slice = &buf[..len_u16.min(buf.len())];
        let trimmed_len = slice.iter().rposition(|&c| c != 0).map_or(0, |i| i + 1);
        Some((String::from_utf16_lossy(&slice[..trimmed_len]), reg_type))
    }
}

#[cfg(windows)]
fn set_reg_string(
    hkey: windows_sys::Win32::System::Registry::HKEY,
    name: &str,
    value: &str,
    reg_type: u32,
) {
    use windows_sys::Win32::System::Registry::RegSetValueExW;

    let name_w = wide_null(name);
    let value_w = wide_null(value);
    let byte_len = (value_w.len() * std::mem::size_of::<u16>()) as u32;
    unsafe {
        let _ = RegSetValueExW(
            hkey,
            name_w.as_ptr(),
            0,
            reg_type,
            value_w.as_ptr().cast::<u8>(),
            byte_len,
        );
    }
}

#[cfg(windows)]
fn set_reg_dword(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str, value: u32) {
    use windows_sys::Win32::System::Registry::{RegSetValueExW, REG_DWORD};

    let name_w = wide_null(name);
    unsafe {
        let _ = RegSetValueExW(
            hkey,
            name_w.as_ptr(),
            0,
            REG_DWORD,
            (&value as *const u32).cast::<u8>(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(windows)]
fn has_valid_nsis_registration() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Some((uninstall_str, _)) =
            read_reg_string(root, NSIS_UNINSTALL_SUBKEY, "UninstallString")
        {
            if let Some(path) = parse_uninstall_executable_path(&uninstall_str) {
                if path.is_file() {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(windows)]
fn cleanup_stale_local_uninstall_key() {
    use windows_sys::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};

    let Some((uninstall_str, _)) =
        read_reg_string(HKEY_CURRENT_USER, LOCAL_UNINSTALL_SUBKEY, "UninstallString")
    else {
        return;
    };
    let still_exists = parse_uninstall_executable_path(&uninstall_str).is_some_and(|p| p.is_file());
    if !still_exists {
        let subkey_w = wide_null(LOCAL_UNINSTALL_SUBKEY);
        unsafe {
            RegDeleteTreeW(HKEY_CURRENT_USER, subkey_w.as_ptr());
        }
    }
}

#[cfg(windows)]
fn find_windows_msi_product_code() -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ,
    };

    let root_path_w = wide_null(WINDOWS_UNINSTALL_ROOT);
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        unsafe {
            let mut hkey: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(hive, root_path_w.as_ptr(), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS {
                continue;
            }
            let mut index: u32 = 0;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let rc = RegEnumKeyExW(
                    hkey,
                    index,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if rc != ERROR_SUCCESS {
                    break;
                }
                index += 1;
                let child = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                if !child.starts_with('{') {
                    continue;
                }
                let full_subkey = format!("{WINDOWS_UNINSTALL_ROOT}\\{child}");
                let is_thocci = read_reg_string(hive, &full_subkey, "DisplayName")
                    .is_some_and(|(name, _)| name.eq_ignore_ascii_case("Thocci"));
                if !is_thocci {
                    continue;
                }
                if let Some((uninstall_str, _)) =
                    read_reg_string(hive, &full_subkey, "UninstallString")
                {
                    if let Some(code) = extract_msi_product_code(&uninstall_str) {
                        RegCloseKey(hkey);
                        return Some(code);
                    }
                }
            }
            RegCloseKey(hkey);
        }
    }
    None
}

#[cfg(windows)]
fn register_windows_local_uninstall_entry(exe: &Path) -> Result<(), String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE,
        REG_SZ,
    };

    let install_dir = exe
        .parent()
        .ok_or_else(|| "Could not determine install directory".to_owned())?;

    let mut total_bytes: u64 = std::fs::metadata(exe).map(|m| m.len()).unwrap_or(0);
    let sibling_cli = install_dir.join("thocci.exe");
    if sibling_cli.is_file() {
        total_bytes = total_bytes.saturating_add(
            std::fs::metadata(&sibling_cli)
                .map(|m| m.len())
                .unwrap_or(0),
        );
    }
    let estimated_kb = ((total_bytes.div_ceil(1024)) as u32).max(1024);

    let subkey_w = wide_null(LOCAL_UNINSTALL_SUBKEY);
    let mut hkey: HKEY = std::ptr::null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed with code {rc}"));
    }

    let icon = format!("\"{}\",0", exe.display());
    let install_loc = install_dir.display().to_string();
    let uninst = build_windows_uninstall_command(exe, false);
    let quiet_uninst = build_windows_uninstall_command(exe, true);

    set_reg_string(hkey, "DisplayName", "Thocci", REG_SZ);
    set_reg_string(hkey, "DisplayVersion", thocci_core::VERSION, REG_SZ);
    set_reg_string(hkey, "Publisher", PUBLISHER, REG_SZ);
    set_reg_string(hkey, "DisplayIcon", &icon, REG_SZ);
    set_reg_string(hkey, "InstallLocation", &install_loc, REG_SZ);
    set_reg_string(hkey, "URLInfoAbout", HOMEPAGE, REG_SZ);
    set_reg_string(hkey, "HelpLink", HELP_URL, REG_SZ);
    set_reg_string(hkey, "UninstallString", &uninst, REG_SZ);
    set_reg_string(hkey, "QuietUninstallString", &quiet_uninst, REG_SZ);
    set_reg_dword(hkey, "EstimatedSize", estimated_kb);
    set_reg_dword(hkey, "NoModify", 1);
    set_reg_dword(hkey, "NoRepair", 1);

    unsafe {
        RegCloseKey(hkey);
    }
    Ok(())
}

#[cfg(windows)]
fn show_windows_confirm_box(title: &str, message: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_YESNO,
    };

    let title_w = wide_null(title);
    let msg_w = wide_null(message);
    let res = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            msg_w.as_ptr(),
            title_w.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        )
    };
    res == IDYES
}

#[cfg(windows)]
fn show_windows_message_box(title: &str, message: &str, is_error: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK,
    };

    let title_w = wide_null(title);
    let msg_w = wide_null(message);
    let icon = if is_error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            msg_w.as_ptr(),
            title_w.as_ptr(),
            MB_OK | icon,
        );
    }
}

#[cfg(windows)]
fn stop_windows_thocci_processes(current_exe: &Path) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // 1. Gracefully stop the audio daemon via control port.
    let _ = thocci_core::client::stop();

    // 2. Ask any running Thocci tray/GUI instance to quit cleanly via single-instance IPC.
    if current_exe.is_file() {
        let _ = std::process::Command::new(current_exe)
            .arg("--quit")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    std::thread::sleep(std::time::Duration::from_millis(300));

    // 3. Fallback termination of any leftover CLI daemon or other `thocci-app.exe` instance.
    let my_pid = std::process::id();
    let pid_filter = format!("PID ne {my_pid}");
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/IM", "thocci-app.exe", "/FI", &pid_filter])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/IM", "thocci.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(windows)]
fn remove_windows_user_path_entry(dir: &Path) {
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LPARAM};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    let Some((current_path, reg_type)) = read_reg_string(HKEY_CURRENT_USER, "Environment", "Path")
    else {
        return;
    };
    let dir_str = dir.display().to_string();
    let Some(updated) = remove_dir_from_windows_path_str(&current_path, &dir_str) else {
        return;
    };

    let env_subkey = wide_null("Environment");
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            env_subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) == ERROR_SUCCESS
        {
            set_reg_string(hkey, "Path", &updated, reg_type);
            RegCloseKey(hkey);
            let mut result: usize = 0;
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                env_subkey.as_ptr() as LPARAM,
                SMTO_ABORTIFHUNG,
                1000,
                &mut result,
            );
        }
    }
}

#[cfg(windows)]
fn perform_windows_local_uninstall(exe: &Path, keep_data: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};

    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    stop_windows_thocci_processes(exe);

    // 1. Remove Start Menu and Desktop shortcuts.
    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        let _ = std::fs::remove_file(
            appdata
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Thocci.lnk"),
        );
        if !keep_data {
            let _ = std::fs::remove_dir_all(appdata.join(BUNDLE_ID));
        }
    }
    if let Some(userprofile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let _ = std::fs::remove_file(userprofile.join("Desktop").join("Thocci.lnk"));
    }

    // 2. Remove transient runtime files and optionally persisted user data & WebView2 cache.
    let state_dir = thocci_core::paths::state_dir();
    for transient in ["thocci.pid", "control.port", "daemon.owner", "thocci.log"] {
        let _ = std::fs::remove_file(state_dir.join(transient));
    }
    if !keep_data {
        for data_file in ["volume", "pack", "stereo", "ui-prefs.json"] {
            let _ = std::fs::remove_file(state_dir.join(data_file));
        }
        let _ = std::fs::remove_dir_all(state_dir.join("soundpacks"));
        let _ = std::fs::remove_dir(&state_dir);

        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            let _ = std::fs::remove_dir_all(local_appdata.join(BUNDLE_ID));
        }
    }

    // 3. Remove Windows Control Panel registration for local/script install.
    let local_subkey_w = wide_null(LOCAL_UNINSTALL_SUBKEY);
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, local_subkey_w.as_ptr());
    }

    // 4. Remove sibling CLI binary (`thocci.exe`).
    if let Some(install_dir) = exe.parent() {
        let _ = std::fs::remove_file(install_dir.join("thocci.exe"));
    }
    if let Some(userprofile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let local_bin = userprofile.join(".local").join("bin");
        let _ = std::fs::remove_file(local_bin.join("thocci.exe"));

        // Only remove ~/.local/bin from User PATH if `thocci-app.exe` is the sole remaining file.
        if exe.parent().is_some_and(|p| {
            normalize_windows_dir(&p.display().to_string())
                == normalize_windows_dir(&local_bin.display().to_string())
        }) {
            let other_entries_exist = std::fs::read_dir(&local_bin)
                .ok()
                .map(|entries| {
                    entries.filter_map(|e| e.ok()).any(|entry| {
                        entry
                            .file_name()
                            .to_str()
                            .is_none_or(|n| !n.eq_ignore_ascii_case("thocci-app.exe"))
                    })
                })
                .unwrap_or(true);
            if !other_entries_exist {
                remove_windows_user_path_entry(&local_bin);
            }
        }
    }

    // 5. Schedule hidden self-deletion of `thocci-app.exe` once this process exits.
    // Pass paths via environment variables to avoid all cmd.exe quoting/escaping edge cases.
    let cleanup_script_path =
        std::env::temp_dir().join(format!("thocci-uninstall-{}.cmd", std::process::id()));
    let cleanup_script = concat!(
        "@echo off\r\n",
        "for /L %%I in (1,1,20) do (\r\n",
        "  del /f /q \"%THOCCI_DEL_EXE%\" >nul 2>&1\r\n",
        "  if not exist \"%THOCCI_DEL_EXE%\" goto cleanup_dir\r\n",
        "  ping -n 2 127.0.0.1 >nul\r\n",
        ")\r\n",
        ":cleanup_dir\r\n",
        "if defined THOCCI_DEL_DIR rmdir \"%THOCCI_DEL_DIR%\" >nul 2>&1\r\n",
        "del /f /q \"%~f0\" >nul 2>&1\r\n",
    );
    std::fs::write(&cleanup_script_path, cleanup_script)
        .map_err(|err| format!("Failed to prepare cleanup script: {err}"))?;

    let mut cmd = std::process::Command::new("cmd.exe");
    cmd.args(["/C", &cleanup_script_path.to_string_lossy()])
        .env("THOCCI_DEL_EXE", exe)
        .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    // Only attempt empty-dir cleanup when installed under `%LOCALAPPDATA%\Thocci`.
    if let (Some(parent), Some(local_appdata)) = (
        exe.parent(),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    ) {
        let default_app_dir = local_appdata.join("Thocci");
        if normalize_windows_dir(&parent.display().to_string())
            == normalize_windows_dir(&default_app_dir.display().to_string())
        {
            cmd.env("THOCCI_DEL_DIR", parent);
        }
    }

    cmd.spawn()
        .map_err(|err| format!("Failed to start final cleanup helper: {err}"))?;
    Ok(())
}

// ── macOS implementation ──────────────────────────────────────────────────────

#[cfg(target_os = "macos")]
fn perform_macos_app_uninstall(exe: &Path, keep_data: bool) -> Result<(), String> {
    let app_bundle = find_macos_app_bundle(exe)
        .ok_or_else(|| "Thocci is not running from an installed .app bundle.".to_owned())?;

    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(home_dir) = &home {
        // Remove CLI binary installed by `install.sh` if present.
        let _ = std::fs::remove_file(home_dir.join(".local").join("bin").join("thocci"));

        if !keep_data {
            let lib = home_dir.join("Library");
            let _ = std::fs::remove_dir_all(thocci_core::paths::state_dir());
            let _ = std::fs::remove_dir_all(lib.join("Application Support").join(BUNDLE_ID));
            let _ = std::fs::remove_dir_all(lib.join("Caches").join(BUNDLE_ID));
            let _ = std::fs::remove_dir_all(lib.join("WebKit").join(BUNDLE_ID));
            let _ =
                std::fs::remove_file(lib.join("Preferences").join(format!("{BUNDLE_ID}.plist")));
        } else {
            let state_dir = thocci_core::paths::state_dir();
            for transient in ["thocci.pid", "control.port", "daemon.owner", "thocci.log"] {
                let _ = std::fs::remove_file(state_dir.join(transient));
            }
        }
    }

    // Detached helper waits for this process to exit, then moves `Thocci.app` to Trash
    // via Finder (falling back to `rm -rf` or native macOS administrator authorization).
    let helper = concat!(
        "pid=\"$1\"; app=\"$2\"; i=0; ",
        "while [ \"$i\" -lt 40 ] && kill -0 \"$pid\" 2>/dev/null; do sleep 0.25; i=$((i + 1)); done; ",
        "if [ -d \"$app\" ]; then ",
        "  osascript -e 'on run argv' ",
        "    -e 'tell application \"Finder\" to delete (POSIX file (item 1 of argv) as alias)' ",
        "    -e 'end run' -- \"$app\" >/dev/null 2>&1 || true; ",
        "fi; ",
        "if [ -d \"$app\" ]; then rm -rf \"$app\" >/dev/null 2>&1 || true; fi; ",
        "if [ -d \"$app\" ]; then ",
        "  osascript -e 'on run argv' ",
        "    -e 'do shell script \"rm -rf \" & quoted form of (item 1 of argv) with administrator privileges' ",
        "    -e 'end run' -- \"$app\" >/dev/null 2>&1 || true; ",
        "fi"
    );

    let args = vec![
        "-c".to_owned(),
        helper.to_owned(),
        "_".to_owned(),
        std::process::id().to_string(),
        app_bundle.to_string_lossy().into_owned(),
    ];
    thocci_core::process::spawn_detached_null(Path::new("/bin/sh"), &args)
        .map_err(|err| format!("Failed to start macOS removal helper: {err}"))?;
    Ok(())
}

// ── Linux implementation ──────────────────────────────────────────────────────

#[cfg(target_os = "linux")]
fn perform_linux_local_uninstall(exe: &Path, keep_data: bool) -> Result<(), String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "Could not determine HOME directory.".to_owned())?;
    if !is_linux_user_space_install(exe, &home) {
        return Err(
            "Thocci is installed system-wide. Uninstall it with `sudo apt remove thocci` or your Software Center."
                .to_owned(),
        );
    }

    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"));
    let cache_home = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"));

    // Remove XDG desktop launcher and hicolor icons.
    let apps_dir = data_home.join("applications");
    let _ = std::fs::remove_file(apps_dir.join("thocci.desktop"));
    let icons_base = data_home.join("icons").join("hicolor");
    for sz in ["32x32", "128x128", "256x256", "512x512"] {
        let _ = std::fs::remove_file(icons_base.join(sz).join("apps").join("thocci.png"));
    }
    let _ = std::process::Command::new("update-desktop-database")
        .arg(&apps_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();

    // Remove user state & WebKit caches unless keeping data.
    let state_dir = thocci_core::paths::state_dir();
    if !keep_data {
        let _ = std::fs::remove_dir_all(&state_dir);
        let _ = std::fs::remove_dir_all(data_home.join(BUNDLE_ID));
        let _ = std::fs::remove_dir_all(cache_home.join(BUNDLE_ID));
    } else {
        for transient in [
            "thocci.pid",
            "control.port",
            "daemon.owner",
            "thocci.log",
            "tray.pid",
            "tray.sock",
        ] {
            let _ = std::fs::remove_file(state_dir.join(transient));
        }
    }

    // On Unix, unlinking running executables succeeds immediately.
    let local_bin = home.join(".local").join("bin");
    let _ = std::fs::remove_file(local_bin.join("thocci"));
    let _ = std::fs::remove_file(exe);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_dev_build_paths_accurately_across_platforms() {
        assert!(is_dev_build_path(Path::new(
            "/home/user/Thocci/target/debug/thocci-app"
        )));
        assert!(is_dev_build_path(Path::new(
            "/home/user/Thocci/target/release/thocci-app"
        )));
        assert!(is_dev_build_path(Path::new(
            "/home/user/Thocci/target/x86_64-apple-darwin/release/bundle/macos/Thocci.app/Contents/MacOS/thocci-app"
        )));
        assert!(!is_dev_build_path(Path::new(
            "/Applications/Thocci.app/Contents/MacOS/thocci-app"
        )));
        assert!(!is_dev_build_path(Path::new(
            "/home/user/.local/bin/thocci-app"
        )));
        assert!(!is_dev_build_path(Path::new("/usr/bin/thocci-app")));
    }

    #[test]
    fn finds_macos_app_bundle_only_for_installed_bundles() {
        assert_eq!(
            find_macos_app_bundle(Path::new(
                "/Applications/Thocci.app/Contents/MacOS/thocci-app"
            )),
            Some(PathBuf::from("/Applications/Thocci.app"))
        );
        assert_eq!(
            find_macos_app_bundle(Path::new(
                "/Users/alex/Applications/Thocci.app/Contents/MacOS/thocci-app"
            )),
            Some(PathBuf::from("/Users/alex/Applications/Thocci.app"))
        );
        assert_eq!(
            find_macos_app_bundle(Path::new(
                "/Users/alex/Thocci/target/release/bundle/macos/Thocci.app/Contents/MacOS/thocci-app"
            )),
            None
        );
        assert_eq!(
            find_macos_app_bundle(Path::new("/usr/local/bin/thocci-app")),
            None
        );
    }

    #[test]
    fn parses_windows_uninstall_strings_and_msi_codes() {
        assert_eq!(
            extract_msi_product_code("MsiExec.exe /X{12345678-90AB-CDEF-1234-567890ABCDEF}"),
            Some("{12345678-90AB-CDEF-1234-567890ABCDEF}".to_owned())
        );
        assert_eq!(
            extract_msi_product_code("msiexec.exe /I{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE} /qn"),
            Some("{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}".to_owned())
        );
        assert_eq!(
            extract_msi_product_code(r#""C:\Users\Alex\AppData\Local\Thocci\uninstall.exe""#),
            None
        );

        assert_eq!(
            parse_uninstall_executable_path(
                r#""C:\Users\Alex\.local\bin\thocci-app.exe" --uninstall"#
            ),
            Some(PathBuf::from(r"C:\Users\Alex\.local\bin\thocci-app.exe"))
        );
        assert_eq!(
            parse_uninstall_executable_path(r"C:\Thocci\uninstall.exe /S"),
            Some(PathBuf::from(r"C:\Thocci\uninstall.exe"))
        );
        assert_eq!(parse_uninstall_executable_path("   "), None);
    }

    #[test]
    fn removes_target_dir_from_windows_path_cleanly() {
        let updated = remove_dir_from_windows_path_str(
            r"C:\Windows\System32;C:\Users\Alex\.local\bin\;C:\Tools",
            r"c:\users\alex\.local\bin",
        );
        assert_eq!(updated.as_deref(), Some(r"C:\Windows\System32;C:\Tools"));

        assert_eq!(
            remove_dir_from_windows_path_str(r"C:\Windows\System32;C:\Tools", r"C:\Other"),
            None
        );
    }

    #[test]
    fn builds_windows_uninstall_commands_and_classifies_all_platforms() {
        let exe = Path::new(r"C:\Users\Alex\.local\bin\thocci-app.exe");
        assert_eq!(
            build_windows_uninstall_command(exe, false),
            r#""C:\Users\Alex\.local\bin\thocci-app.exe" --uninstall"#
        );
        assert_eq!(
            build_windows_uninstall_command(exe, true),
            r#""C:\Users\Alex\.local\bin\thocci-app.exe" --uninstall --yes"#
        );

        let win_nsis = classify_windows_uninstall(exe, true, false);
        assert!(win_nsis.supported);
        assert_eq!(win_nsis.method, "nsis");
        assert!(win_nsis.manual_steps[0].contains("Control Panel"));

        let win_local = classify_windows_uninstall(exe, false, false);
        assert!(win_local.supported);
        assert_eq!(win_local.method, "windows-local");

        let mac_app = classify_macos_uninstall(Path::new(
            "/Applications/Thocci.app/Contents/MacOS/thocci-app",
        ));
        assert!(mac_app.supported);
        assert_eq!(mac_app.method, "macos-app");
        assert!(mac_app.manual_steps.iter().any(|s| s.contains("Trash")));

        let linux_local = classify_linux_uninstall(
            Path::new("/home/alex/.local/bin/thocci-app"),
            Some(Path::new("/home/alex")),
        );
        assert!(linux_local.supported);
        assert_eq!(linux_local.method, "linux-local");

        let linux_deb = classify_linux_uninstall(
            Path::new("/usr/bin/thocci-app"),
            Some(Path::new("/home/alex")),
        );
        assert!(!linux_deb.supported);
        assert_eq!(linux_deb.method, "linux-package");
        assert!(linux_deb.summary.contains("apt remove thocci"));
    }
}
