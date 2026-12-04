# ![Thocci wordmark beside the mascot on a titanium Escape key and an exploded mechanical switch](assets/readme/thocci-readme-wordmark.webp)

<p align="center">
  <strong>Give your keyboard a sound of its own.</strong><br>
  Mechanical key sounds for Windows, macOS, and Linux.
</p>

<p align="center">
  <a href="https://trythocci.app/">Website &amp; live demo</a> ·
  <a href="#desktop-app">Desktop app</a> ·
  <a href="#installation">Install</a> ·
  <a href="#uninstalling">Uninstall</a> ·
  <a href="#permissions">Permissions</a> ·
  <a href="#terminal-guide">Terminal guide</a>
</p>

Soft linear taps, crisp clicks, or a classic typewriter. Pick from 41 built-in soundpacks or import a WAV of your own, or try the live sound demo on the [Thocci website](https://trythocci.app/). Your soundpack and volume stay in sync across the desktop app, tray, and terminal.

## Desktop app

### Play every key

![Thocci’s Home screen in light mode with Stereo audio enabled beneath Animate Thocci](assets/readme/thocci-dashboard-light.png)

Adjust volume, type or click any key to audition the active soundpack, and try a 20-second typing challenge.

### Hear where you type

Turn on **Stereo audio** under **App**, just below **Animate Thocci**. On stereo headphones or speakers, `A` sounds stronger on the left, `G` and `H` stay centered, and `L` sounds stronger on the right. It works as you type in other apps and when you audition keys in Home. Stereo audio is off by default.

### Find your sound

![Thocci’s Soundpacks browser in light mode with Cherry MX Black selected](assets/readme/thocci-soundpacks-light.png)

Search the built-in library and switch packs live. Try the Reaper switches from the AULA F75 Max, the softer Creamy pack, or your own WAV.

<details>
<summary>See Soundpacks in dark mode</summary>

![Thocci’s Soundpacks browser in dark mode with Cherry MX Black selected](assets/readme/thocci-soundpacks-dark.png)

</details>

### Quick Actions

<p align="center">
  <img src="assets/readme/thocci-quick-actions.png" width="288" alt="Thocci's Quick Actions panel with a playback key, a Settings key, and the SWITCHES shortcut">
</p>

Toggle playback from the tray or menu bar, open Settings, or jump straight to Soundpacks with **SWITCHES**. On Linux, open Quick Actions from the tray menu or from Home on desktops without a tray host.

## Installation

Prebuilt desktop installers and CLI binaries are published on [GitHub Releases](https://github.com/ItzEvhyx/Thocci/releases) — no Rust, Node.js, or build tools are required.

### Download installer (recommended)

Direct downloads always point to the latest release — ready to run without opening a terminal.

| Platform | Direct download | Notes |
| --- | --- | --- |
| **Windows** (x64) | [**Thocci-Setup-x64.exe**](https://github.com/ItzEvhyx/Thocci/releases/latest/download/Thocci-Setup-x64.exe) | Per-user installer (no admin prompt required). Adds a Start Menu shortcut and registers Thocci in Windows Settings (**Installed apps**) and **Control Panel**. |
| **macOS** (Apple Silicon & Intel) | [**Thocci-macOS.dmg**](https://github.com/ItzEvhyx/Thocci/releases/latest/download/Thocci-macOS.dmg) | Universal `.dmg` (or download [Apple Silicon](https://github.com/ItzEvhyx/Thocci/releases/latest/download/Thocci-macOS-AppleSilicon.dmg) / [Intel](https://github.com/ItzEvhyx/Thocci/releases/latest/download/Thocci-macOS-Intel.dmg)). Drag **Thocci** to Applications. See [macOS troubleshooting](#macos-troubleshooting) if Gatekeeper blocks first launch. |
| **Linux** (Debian / Ubuntu) | [**Thocci-Linux-x64.deb**](https://github.com/ItzEvhyx/Thocci/releases/latest/download/Thocci-Linux-x64.deb) · [**Thocci-Linux-arm64.deb**](https://github.com/ItzEvhyx/Thocci/releases/latest/download/Thocci-Linux-arm64.deb) | Other distros (Arch, Fedora, NixOS, etc.) can use the one-line terminal installer below. |

### Install via terminal (desktop app + CLI)

The installers below download both the desktop app and the `thocci` CLI from the latest release and register Thocci in your OS app launcher. For CLI-only installs, pass `-CliOnly` on Windows or `--cli-only` on macOS and Linux.

#### Windows · x64

Open PowerShell and run the installer.

```powershell
Invoke-WebRequest -Uri https://raw.githubusercontent.com/ItzEvhyx/Thocci/main/install.ps1 -OutFile .\install-thocci.ps1
.\install-thocci.ps1
```

The installer puts the binaries in `%USERPROFILE%\.local\bin`, adds that folder to your user `PATH`, creates a **Thocci** Start menu shortcut, and registers **Thocci** in Windows Settings (**Installed apps**) and **Control Panel** so you can uninstall it without PowerShell. Open a new PowerShell window if the `thocci` command is missing.

#### macOS · Apple silicon and Intel

```bash
curl -fsSLo thocci-install.sh https://raw.githubusercontent.com/ItzEvhyx/Thocci/main/install.sh &&
  bash ./thocci-install.sh
```

Open **Thocci** from Applications. The installer uses `~/Applications` if the system Applications folder is unwritable and places the CLI in `~/.local/bin`. Follow the [Input Monitoring setup](#permissions) for system-wide sound.

#### Linux · x64 and ARM64 on glibc

```bash
curl -fsSLo thocci-install.sh https://raw.githubusercontent.com/ItzEvhyx/Thocci/main/install.sh &&
  bash ./thocci-install.sh
```

Open **Thocci** from your application launcher. The installer puts both binaries in `~/.local/bin` and adds a desktop entry. Add that directory to your shell's `PATH` if you plan to use the CLI. System-wide sound uses the [input group setup](#permissions) on X11 and Wayland.

### Run from source

Install Git, [stable Rust](https://rustup.rs/), and [Node.js 22](https://nodejs.org/). Then set up your platform's native dependencies.

| Platform | Prerequisites |
| --- | --- |
| Windows | Visual Studio Build Tools with **Desktop development with C++**, the MSVC Rust toolchain, and Microsoft Edge WebView2. |
| macOS | Xcode Command Line Tools. Run `xcode-select --install` if needed. |
| Linux | WebKitGTK 4.1, GTK 3, ALSA, and the other desktop build dependencies below. |

See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for platform setup and package names on other Linux distributions. On Ubuntu or Debian, install the dependencies used by Thocci's build.

```bash
sudo apt update
sudo apt install build-essential curl libasound2-dev libwebkit2gtk-4.1-dev \
  libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

On any of the three platforms, clone the repository and launch the desktop app.

```sh
git clone https://github.com/ItzEvhyx/Thocci.git
cd Thocci
npm ci
npm run dev
```

Use `npm run build` to create local desktop bundles under `target/release/bundle/`. For a CLI-only build, run `cargo install --path crates/thocci-cli --locked` from the repository root.

## Uninstalling

No terminal is required on Windows or macOS. You can also open **Setup guide → Uninstalling Thocci → Uninstall Thocci…** inside the desktop app on any platform for one-click removal.

- **Windows:** Open **Settings → Apps → Installed apps** (or **Control Panel → Programs and Features**), select **Thocci**, and click **Uninstall**. Works whether you installed via `Thocci-Setup-x64.exe`, `.msi`, `install.ps1`, or the portable archive.
- **macOS:**
  - **One-click (cleans up settings too):** Open Thocci → **Setup guide** → **Uninstall Thocci…**.
  - **Standard macOS way:** Quit Thocci first (`Cmd + Q` or menu bar icon → **Quit Thocci**), then open **Finder → Applications** and drag **Thocci** to the **Trash** (or delete it from **System Settings → General → Storage → Applications**).
- **Linux:** For `.deb` installs, remove Thocci from your Software Center or run `sudo apt remove thocci`. For `install.sh` installs, use **Setup guide → Uninstall Thocci…** or run `thocci uninstall`.

## Permissions

- **Windows** uses the interactive-session keyboard hook. Thocci generally needs to run at the same privilege level as the apps you type in.
- **macOS** uses **System Settings → Privacy & Security → Input Monitoring**. Allow **Thocci** (or the capture binary shown in Thocci's **Setup guide**), then quit and reopen Thocci. See [macOS troubleshooting](#macos-troubleshooting) if macOS blocks the `.dmg`/app or if you accidentally closed the Input Monitoring popup.
- **Linux** uses `/dev/input/event*` for keyboard capture. Run `sudo usermod -aG input "$USER"`, then sign out and back in.

You can browse soundpacks and click the on-screen keys while setting up system-wide playback.

### macOS troubleshooting

#### "Unverified developer" or blocked from opening (no Terminal required)

Because Thocci is distributed outside the Mac App Store without an Apple Developer notarization certificate, macOS Gatekeeper blocks the first launch:

1. If your browser warns about the `.dmg` download, choose **Keep** or **Allow**, then open the `.dmg` and drag **Thocci** into **Applications**.
2. Try opening **Thocci** from **Applications** once. When macOS blocks it, click **Done** or **OK** (do **not** click *Move to Trash*).
3. Open **System Settings → Privacy & Security**, scroll down to the **Security** section, and click **Open Anyway** next to the Thocci message.
4. Authenticate with Touch ID or your Mac password, then click **Open** to confirm. You only need to do this once per version.

> On macOS 14 Sonoma and earlier, you can also Control-click (right-click) **Thocci** in **Applications** → **Open** → **Open**. If macOS instead reports that Thocci is *"damaged and can't be opened"*, run `xattr -cr /Applications/Thocci.app` in Terminal to clear the quarantine attribute, then open it again.

#### Closed the Input Monitoring popup (no sound in other apps)

If you accidentally dismissed macOS's Input Monitoring prompt (or background sound stopped after updating Thocci):

1. Open **System Settings → Privacy & Security → Input Monitoring**.
2. If **Thocci** is already listed, toggle it **On**.
3. If **Thocci** is not listed, click the **`+`** button at the bottom of the list, authenticate, select **Applications → Thocci.app** (or press `Cmd + Shift + G` to select the capture executable shown in **Setup guide** if using the CLI), and click **Open**.
4. If an older **Thocci** entry is already toggled on after an update but still silent, select it, click **`-`** to remove it, then re-add **Thocci.app** using **`+`**.
5. **Quit Thocci completely** (`Cmd + Q` or **Quit Thocci** in **Setup guide**) and reopen it, then turn **Enable Thocci** on.

## Terminal guide

```bash
thocci on
thocci creamy
thocci volume 40
```

| Command | What it does |
| --- | --- |
| `thocci on` / `thocci off` | Start or stop keyboard sounds. |
| `thocci toggle` | Switch playback on or off. |
| `thocci packs` | List the built-in soundpacks and imported WAV packs. |
| `thocci pack "Wooden Keyboard"` | Select a pack by ID, name, or unique partial match. |
| `thocci volume 40` | Set the volume from 0 to 100. |
| `thocci on --pack "./my-pack"` | Start with a custom soundpack folder. |
| `thocci guide` / `thocci --help` | Open the terminal guide or command help. |
| `thocci --plain guide` | Open the guide without ANSI colors. |

## Privacy

Playback and WAV imports stay on your device. Thocci listens for physical key events while playback is enabled and uses them to play local sounds. It does not collect telemetry, log your keystrokes, or transmit what you type.

## License

[MIT License](LICENSE)
