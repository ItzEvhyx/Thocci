# Add customizable experimental floating keyboard

Thocci now has an optional **Floating keyboard** switch, defaulting off, directly between **Stereo audio** and **Setup guide**. It uses the existing keyboard renderer, layout, highlighting and theme tokens in a compact macOS overlay. **Customize…** adds a 50–200% size control and optional fixed placement, and the shared Escape key now includes the original Thocci vector mark.

## Contribution follow-up — 7 December 2026

The two code findings from the final review have been addressed locally. Actual Windows/Linux CI results and live macOS window/permission QA are still pending. These changes are uncommitted on `feat/feat-floating-keyboard`; no push or PR action was performed during this follow-up.

### Input broker authentication

The previous broker accepted peers based only on their Unix user ID. The client and server now both call `macos_peer::authorize_peer` before sending a role, acknowledging a connection or publishing input. It obtains the connection's kernel audit token with `LOCAL_PEERTOKEN`, resolves the actual peer through Security.framework, validates the running code against this process's designated code requirement, and compares the verified code hashes. Matching a UID, process name, path or caller-provided role is insufficient. Pinning the build also rejects an older broker with the same signing identifier. Missing tokens, missing/invalid signatures and mismatched builds fail closed.

The macOS desktop now launches its audio daemon from the same app executable, so both processes have the same verified build identity. Linux/Windows retain their existing sibling-CLI daemon selection. A separately launched CLI daemon or older build must be stopped before using the desktop overlay; mixed executable identities are deliberately rejected rather than trusted by filename or version output. This can require quitting the old daemon and reopening the app after rebuilding or updating.

macOS build scripts request linker ad-hoc signing for local executables and tests, including Intel builds where this is not automatic. No developer certificate is required for local ad-hoc builds. Release signing/notarization remains a separate packaging step; this change neither supplies a release certificate nor claims notarization. Production package validation and Intel runtime testing remain pending.

Synthetic-only regressions use a fake tap: a different signed executable under the same user is rejected as a subscriber before acknowledgement, a fake broker is rejected before the client sends its role, and a second process from the trusted test executable receives a synthetic physical-code event successfully. Existing role isolation, single ownership and idle cleanup coverage remains. No physical keyboard capture is started by these broker tests.

### Cross-platform CI preparation

`tauri::Manager` and `ACK_VERSION` are now scoped to macOS. The macOS service is registered only on macOS, removing the non-macOS unit-return helper and avoiding a unit argument to Tauri's state manager. The non-macOS command implementations remain available and retain their unsupported-platform responses.

The existing GitHub Actions three-OS matrix is preserved. CI now also runs on `feat/**` and `fix/**` pushes and PRs targeting `staging`, in addition to its previous `main` coverage. Manual dispatch is enabled. Once this follow-up is committed and pushed to the feature branch, GitHub-hosted macOS, Ubuntu and Windows runners can perform the native checks; no extra laptops are required. No hosted CI run was initiated or observed here.

### Follow-up validation

- Final macOS workspace validation: all 89 Rust tests passed (29 app, 3 CLI, 1 CLI integration, 56 core), including mutual authentication between separate processes and rejection of foreign peers. All 23 Node UI tests, all-target Clippy with warnings denied, Rust formatting and whitespace checks passed.
- A temporary compiler harness selected the non-macOS branches of `floating.rs` and passed all-target Clippy with warnings denied. This checks those branches on the local toolchain; it is not a Windows/Linux native build.
- CI YAML parses successfully and retains the macOS/Ubuntu/Windows matrix. Hosted Windows/Linux results remain pending until the feature branch is pushed.
- Chromium/WebKit feature suites passed during earlier implementation work. UI files were not changed in this follow-up, so those browser suites were not rerun.

### Files changed in this follow-up

- `crates/thocci-core/src/input/macos_peer.rs`: native mutual peer authentication.
- `crates/thocci-core/src/input/{macos_shared,mod}.rs`: enforce authentication and exercise synthetic IPC regressions.
- `src-tauri/src/{floating,lib}.rs`: platform scoping, macOS-only service registration and same-image daemon launch.
- `crates/thocci-core/build.rs`, `crates/thocci-cli/build.rs`, `src-tauri/build.rs`: macOS linker ad-hoc signing.
- `.github/workflows/ci.yml`: feature/staging/manual CI entry points.
- `report.md`: record corrections, validation and remaining limits. No UI, soundpack, logo, audio mixer or in-app credit changes were made in this follow-up.

The three previously generated PNG differences (`src-tauri/icons/128x128.png`, `128x128@2x.png`, and `icon.png`) have identical decoded pixels to the original base. Removing that byte-only contribution noise remains optional cleanup; this follow-up leaves them alone.

## Behavior

- The Floating keyboard toggle is gray and non-interactive while the master Thocci control is off, in both Settings and hotbar Quick Actions. It becomes available again when Thocci is on. The saved floating-keyboard preference is retained. Status changes are applied even during an in-flight toggle request, so a late completion cannot re-enable a disabled control. First-use setup actions also require Thocci to be on.

- **Customize…** appears beside the existing Floating keyboard setting. Size previews update in memory while dragging the slider and persist on release. Reset size returns to 100%.
- **Follow cursor** defaults on. Turning it off pins the current position. **Move keyboard** switches to fixed mode and reveals a temporary Drag keyboard / Done toolbar; dragging moves the overlay without generating key auditions. Done saves its position and restores click-through behavior. Fixed placement remains independent of cursor movement, survives clean restarts, and clamps to a remaining display if a monitor is disconnected.
- Size and position are stored separately from enablement and crash recovery. Positioning mode is temporary and never restored at launch. Disabling the overlay or resuming cursor following also ends positioning and restores click-through behavior.
- The original monochrome Thocci tray vector is bundled without a runtime fetch and embedded in the Escape key of the shared renderer. It follows the existing legend/pressed colors while retaining the esc label and normal Escape behavior. No new logo artwork or permanent blue styling was added.
- The exact experimental disclaimer appears before first activation. Acknowledgement is versioned and saved even if permission setup is still needed. Cancel leaves the setting off.
- The preference survives clean restarts. An active-session marker left by an unclean exit disables the experiment on the next launch, without changing audio settings or acknowledgement.
- The overlay is transparent, borderless, click-through during normal use, non-focusable and floating. It joins Spaces and requests full-screen auxiliary behavior within macOS restrictions.
- Native placement uses `NSEvent.mouseLocation` and each `NSScreen.visibleFrame` in logical points. It defaults below/right, flips above/left at boundaries, uses hysteresis and a three-point dead zone, and clamps inside usable bounds. Small screens scale the entire keyboard proportionally.
- Analytic critically damped motion settles in approximately 150 ms. Tracking targets roughly 60 Hz while moving and drops to 20 Hz when settled; settled frames do not resend window geometry or keyboard snapshots. Only one queued main-thread tick is allowed.
- Entrance/exit use native opacity plus subtle CSS scale/translation. Reversals retain the current opacity and motion. Reduce Motion removes positional interpolation and scale/translation while retaining fades.
- The overlay follows system light/dark appearance independently of the dashboard’s manual theme. Switching appearance preserves held-key state.
- Both visual keyboards receive the same versioned physical-key snapshots, including modifiers, simultaneous chords, function keys where available, Fn and Caps Lock state. Late IPC replies cannot revive released keys. Local dashboard callbacks still drive mascot reactions and the typing challenge.
- Secure Input clears/suspends visualization and fades the overlay out. Permission revocation and a disabled capture tap stop the feature safely. Held keys are reconciled against current physical state to clear interrupted releases. Long timing gaps reset motion; screen bounds are reread rather than cached.
- Disabling immediately stops capture and clears keys, then destroys the WebView after fading out. Startup, tracking or initialization failures disable the experiment. There are no overlay audio calls, keyboard logs, typed-text reconstruction, input history, analytics or external input transport.

## Hotbar Quick Actions

A Floating keyboard switch now sits beside Pinned in the existing 288×320 Quick Actions popover. The footer keeps the existing keycap styling and pinned-list expansion geometry. The switch is gray and disabled while Thocci is off, displays the confirmed saved state, blocks overlapping clicks, and reconciles master playback status, external Settings changes and permission failures. Quick Actions also refreshes playback status before sending a toggle request. It never requests a typing-sound audition or changes audio playback.

First activation opens the existing full disclaimer in the dashboard, including when that dashboard has been destroyed and must be recreated. Cancel keeps the keyboard off. Subsequent activations toggle directly from Quick Actions after acknowledgement. Native command guards allow Quick Actions to toggle the feature but reserve acknowledgement for the main settings window; the overlay WebView cannot toggle it. The existing startup/recovery, input permissions and shared capture service remain in use.

Relevant changes: `ui/src/quick-actions.js`, its footer styles in `ui/styles/app.css`, dashboard navigation in `ui/src/{main,dashboard}.js`, and native source validation/cold routing in `src-tauri/src/{floating,lib}.rs`. `ui/tests/quick-floating.browser.mjs` covers the new entry point in Chromium and WebKit. The Quick Actions capability permissions and native popover dimensions did not require changes.

## Slider interaction correction

The dashboard's capture-phase mouse-down focus guard prevented the native default action on range inputs. The existing volume slider uses custom pointer handling, but the floating keyboard's native size slider needs that default action. Native range inputs are now exempt from mouse-down cancellation; button/switch focus handling and the custom volume implementation remain intact.

The regression test now physically drags the thumb and verifies that 100% changes to 150% while held, previews are runtime-only, and release persists the selection. It also tests track clicks, keyboard arrows, reopening with the saved value, and existing volume dragging. This test failed with the original implementation (100% remained unchanged), then passed with the correction. Earlier synthetic value-assignment checks did not exercise this browser interaction.

## Escape vector alignment

The original monochrome Thocci vector now sits on the left side of Escape, above and aligned with the esc label, in the shared renderer used by both keyboard views. A rendered-bounds regression verifies its left alignment and vertical separation; the key's existing label, mappings and pressed styling are unchanged.

## Native drag-coordinate correction

Manual positioning no longer uses browser `screenX`/`screenY` deltas. The reproduced WebKit failure reported a downward movement as -25 while the old code expected +25. On pointer-down the UI now sends only the normalized grab point within the viewport; the existing native motion tick anchors that point to `NSEvent.mouseLocation` using AppKit logical coordinates. The top-left CSS grab ratio is converted to a bottom-left offset once. The same geometry works across keyboard sizes and display origins without user-agent checks or Retina pixel guesses.

Only begin/end messages cross the local UI bridge during a drag. Mouse-up runs on AppKit's main thread and the command waits for completion, so Done saves the final position after release. The native tick also detects a released left mouse button to recover from an interrupted pointer-capture event. Drag positions stay clamped to usable screen bounds; persistent preferences are still written on Done, not every frame.

The full Chromium and WebKit integration suites pass. Browser tests exercise all four drag directions through the normalized grab protocol and verify that Done waits for a delayed native mouse-up reply. Native geometry tests verify directional movement and grab anchoring at small/large keyboard sizes and negative/positive display origins. The previously recorded WebKit vertical-direction issue is resolved in the implementation and automated regressions; live native-window interaction remains part of manual macOS QA.

## Architecture and files

| Files | Purpose |
| --- | --- |
| `src-tauri/src/floating.rs` | macOS window, capture service, lifecycle, permissions, Secure Input and local visual snapshots |
| `src-tauri/src/floating_motion.rs` | Testable placement, hysteresis and frame-independent spring |
| `src-tauri/src/prefs.rs`, `src-tauri/src/lib.rs` | Preferences, recovery, startup/shutdown and IPC registration |
| `src-tauri/Cargo.toml`, `Cargo.lock`, `src-tauri/tauri.conf.json` | Objective-C bindings and Tauri transparency support |
| `src-tauri/capabilities/floating-keyboard.json` | Overlay event-listening capability |
| `crates/thocci-core/src/input/{mod,macos,macos_shared}.rs` | Shared single-tap capture broker, local same-user IPC, health reporting and visual-only sided modifier handling |
| `crates/thocci-core/src/keymap.rs` | Shared forward/reverse physical-code mapping; Fn remains visual-only |
| `ui/src/keyboard.js` | Shared passive mode, ordered snapshots and proper visibility-listener cleanup |
| `ui/src/floating-keyboard.js`, `ui/src/floating-settings.js`, `ui/src/main.js` | Overlay route, system appearance, size/follow controls and explicit positioning mode |
| `ui/src/dashboard.js`, `ui/src/bridge.js`, `ui/styles/app.css` | Existing toggle style, accessible disclaimer, state sync, appearance and motion |
| `ui/tests/floating.browser.mjs`, `ui/tests/quick-floating.browser.mjs` | Browser integration and renderer regression tests |
| `scripts/prepare-ui.mjs` | Bundle the existing Thocci vector for the shared Escape key |
| `.gitignore`, `report.md` | Keep this implementation report reviewable |

The desktop and audio daemon share one native macOS event tap through a broker owned by whichever process starts capture first. An exclusive owner lock prevents duplicate taps. Mutually authenticated Unix sockets carry transient physical codes to separate audio and visual subscribers. Account restrictions are supplemented by kernel audit tokens, dynamic code-signature validation and matching build hashes, as described above. No input is written to disk or sent over a network. Slow subscribers are disconnected rather than blocking capture. Subscribers reconnect and can acquire capture ownership if the owner exits. Closing the last subscriber stops the tap and removes the socket after a short idle grace period. Both WebViews use the desktop's single visual subscriber and one tracking worker.

The keyboard's resting appearance is neutral white/light gray or charcoal. Blue belongs only to the reused transient pressed-key styling, not the resting design. Final overlay previews have all keys released.

Audio mixing, playback, daemon control, soundpacks, mascot design, application branding and existing keyboard geometry were not changed beyond the requested Escape-key mark. Audio capture now subscribes to the authenticated shared broker, which changes capture ownership, event delivery and its trust boundary. Filtering/mapping coverage passes on macOS, and sided modifier handling is reserved for visual subscribers; live capture and audio behavior still need manual verification.

## Validation

- `npm run build:ui` — passed. The existing source branding assets are reused unchanged. Running the asset-preparation command regenerates the existing PNG app icons, as it already did before this follow-up.
- `npm run test:ui` — all 23 existing UI tests passed.
- `cargo test --workspace --offline --no-fail-fast` — all 89 Rust tests passed, including placement, spring behavior at 30/60/120 Hz, Reduce Motion/wake reset, preference persistence/migration, size bounds and proportional scaling, fixed-display selection/recovery, native drag direction and normalized grab anchoring, crash recovery, sided modifiers, mapping round trips, broker mutual authentication and foreign-peer rejection, role isolation, exclusive ownership, idle cleanup and Quick Actions command-source validation. Broker/control-server tests need local socket access outside the restrictive sandbox.
- `cargo clippy --workspace --all-targets --offline -- -D warnings` — passed on macOS only. The identified non-macOS lint issues are fixed locally; hosted Windows/Linux checks remain pending.
- `cargo fmt --all -- --check` and `git diff --check` — passed.
- Full Chromium and WebKit integration — passed (including real slider thumb dragging, track clicks, keyboard arrows, saved values and the custom volume regression): settings order/default, size preview without per-frame persistence, saved size/follow settings on reopen, normalized grab points in all four drag directions, mouse-up-before-Done ordering and Done restoring passive mode, vector Escape mark in both keyboard instances, proportional resizing, closed disclaimer visibility, Cancel/Escape/Enable, unsupported-platform error, chord and Caps Lock snapshots, stale snapshot rejection, releases, passive input, preserved local activity/typing callbacks, 78-key overlay rendering, live system light/dark changes, Reduce Motion and absence of audio calls.
- Quick Actions Chromium and WebKit integration — passed: compact non-overlapping layout, off-state graying and click prevention in both surfaces, re-enabling when Thocci is on, retained preference, master-off changes during in-flight requests, shared preference events, single-flight rapid clicks, permission failures, pinned expansion, first-use routing to the full disclaimer on cold and warm dashboard opens, and Cancel leaving the feature off. Off/on screenshots were visually reviewed.
- WebKit targeted control regression — passed for actual slider dragging, live preview, persistence, track clicks, keyboard arrows, volume dragging and left-aligned Escape-logo placement.
- Settings, disclaimer, customization controls, positioning mode, a larger keyboard, and both overlay appearances were rendered and visually reviewed. Browser tests stub only the native boundary for the overlay route; they do not prove native window behavior.

To rerun browser checks, serve `ui/` at `http://127.0.0.1:8765`, install Playwright and its Chromium browser in a separate temporary directory, and run `node ui/tests/floating.browser.mjs`. Set `THOCCI_PLAYWRIGHT_MODULE` to that installation’s `playwright/index.mjs` when Playwright is not on this project's module path. `THOCCI_UI_TEST_URL` and `THOCCI_TEST_ARTIFACTS` optionally select the server and screenshot directory. Run `node ui/tests/quick-floating.browser.mjs` for the hotbar integration flow. Set `THOCCI_UI_TEST_ENGINE=webkit` for WebKit and `THOCCI_UI_TEST_SCOPE=controls` for the focused size-slider/volume/logo regression.

## Remaining live macOS verification

Physical Input Monitoring grants/revocation, actual Secure Input fields, click-through/focus behavior over other apps, full-screen Spaces, mixed-Retina displays, display disconnection, sleep/wake and refresh-rate/performance tuning, and dragging the actual non-activating native window require an interactive macOS test session. These behaviors are implemented but have not been live-tested here. Windows/Linux native builds were not run; enabling the experiment there returns a clear unsupported-platform error.

Native transparency requires Tauri's `macos-private-api` feature and `macOSPrivateApi` setting, following [Tauri's window API](https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindowBuilder.html). Usable screen bounds follow [Apple's `visibleFrame` definition](https://developer.apple.com/documentation/appkit/nsscreen/visibleframe).

## Git state

Created and published `staging` from fetched `origin/main` at `eb0a259fbe9722526c23a776ff1611b5569d6179`, as requested. Created `feat/feat-floating-keyboard` from `origin/staging` without a base-branch upstream. The initial feature is now committed at `80aaea7` and the local branch tracks `origin/feat/feat-floating-keyboard`. This authentication/CI follow-up remains uncommitted and unpushed. No PR creation, merge, release or deployment was performed by this follow-up; current remote PR state was not inspected.
