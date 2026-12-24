# ShowTimer Implementation Walkthrough

Built the full cross-platform **ShowTimer** live event timing and professional show-control suite in `d:\ShowTimer` based on the approved architecture: a single shared Rust engine powering both the **Windows Tauri v2 desktop app** (plus embedded **LAN Web Stage Display**) and the **macOS SwiftUI app** via **UniFFI**, alongside an official **Bitfocus Companion** module.

---

## What Was Built

### 1. Shared Rust Core Engine (`crates/showtimer-core`)
- **Drift-Free Sleep/Lock-Resilient Timing ([clock.rs](file:///d:/ShowTimer/crates/showtimer-core/src/clock.rs), [engine.rs](file:///d:/ShowTimer/crates/showtimer-core/src/engine.rs))**:
  - Hybrid anchor clock combining continuous monotonic boot clocks (`GetTickCount64` on Windows, `CLOCK_MONOTONIC` on macOS) with UTC wall time so countdowns remain accurate across OS screen locks, standby/sleep, and NTP wall-clock shifts (emitting `ClockJumpDetected` telemetry without perturbing the running timer).
  - Full transport & rundown engine: Start, Pause, Resume, Toggle, Reset Segment/Show, Next/Prev, Jump by UUID / Cue ID / Index, Skip/Unskip, live `±` duration adjustment (preserving planned baseline & re-arming alerts with hysteresis), Rehearsal Mode with speed multiplier, and live Stage Flash Messages.
- **Schedule Variance & Flexible Timing Solver ([schedule.rs](file:///d:/ShowTimer/crates/showtimer-core/src/schedule.rs))**:
  - Supports `Duration`, `FixedStart` (with conflict detection & hard-out anchors), `Break` (automatic overrun absorption down to configurable minimum break duration), and `Optional` segments, computing real-time projected finish and Ahead/Behind variance.
- **SQLite WAL Persistence, Crash Recovery & Exports ([storage.rs](file:///d:/ShowTimer/crates/showtimer-core/src/storage.rs), [export.rs](file:///d:/ShowTimer/crates/showtimer-core/src/export.rs), [audio.rs](file:///d:/ShowTimer/crates/showtimer-core/src/audio.rs))**:
  - WAL-mode SQLite storing reusable shows, one-click show duplication, live crash-recovery session state (resumes seamlessly with offline elapsed time), separate Live vs. Rehearsal Actuals logs, settings, and audit records.
  - Cross-platform `.showtimer` JSON bundle import/export, Rundown CSV & Markdown cue sheets, Actuals Log CSV export, and synthesized `rodio` cue chimes with selectable audio output devices.

### 2. Multi-Device Sync & Embedded LAN Web Stage Display (`crates/showtimer-sync`)
- **Embedded Axum HTTP/WebSocket Server ([server.rs](file:///d:/ShowTimer/crates/showtimer-sync/src/server.rs))**: Hosts `/ws/sync`, `/api/v1/*`, and `/stage` (serving the compiled `web/ui` Stage Display or zero-dependency high-contrast HTML fallback to any LAN tablet/browser).
- **Leader / Follower / Hot-Standby Sync ([client.rs](file:///d:/ShowTimer/crates/showtimer-sync/src/client.rs), [clock_sync.rs](file:///d:/ShowTimer/crates/showtimer-sync/src/clock_sync.rs), [discovery.rs](file:///d:/ShowTimer/crates/showtimer-sync/src/discovery.rs))**:
  - Sliding-window lowest-RTT NTP-style clock offset estimation, mDNS (`_showtimer._tcp.local.`) peer discovery, role-enforced remote cue edits (`Viewer` / `Producer` / `Operator`), and automatic reconnect with local clock hold.

### 3. Professional Control & Integration Engine (`crates/showtimer-control`)
- **Strictly Separated Input vs. Output Settings & Routing ([config.rs](file:///d:/ShowTimer/crates/showtimer-control/src/config.rs), [manager.rs](file:///d:/ShowTimer/crates/showtimer-control/src/manager.rs))**:
  - **Remote Control Inputs**: OSC UDP server + two-way status feedback ([osc.rs](file:///d:/ShowTimer/crates/showtimer-control/src/adapters/osc.rs)), Bitfocus Companion bidirectional WS/HTTP API ([companion.rs](file:///d:/ShowTimer/crates/showtimer-control/src/adapters/companion.rs)), MIDI & MIDI Show Control (MSC) SysEx ([midi.rs](file:///d:/ShowTimer/crates/showtimer-control/src/adapters/midi.rs)), raw TCP/UDP triggers ([tcp_udp.rs](file:///d:/ShowTimer/crates/showtimer-control/src/adapters/tcp_udp.rs)), and debounced Serial GPI contact-closure triggers ([gpio_relay.rs](file:///d:/ShowTimer/crates/showtimer-control/src/adapters/gpio_relay.rs)).
  - **Cue & Data Outputs**:
    - **Lighting Engine**: 40Hz HTP/LTP 512-channel DMX compositor supporting Static, Pulse, Fade, and Continuous Progress ([compositor.rs](file:///d:/ShowTimer/crates/showtimer-control/src/dmx/compositor.rs)), **Art-Net 4** 15-bit PortAddress transmitter + ArtPoll network scanner ([artnet.rs](file:///d:/ShowTimer/crates/showtimer-control/src/dmx/artnet.rs)), and **sACN (ANSI E1.31-2018)** NIC-pinned multicast/unicast transmitter with configurable Priority (`0–200`), `Preview_Data` bit in Test Mode, 3× `Stream_Terminated` disarm burst, and competing sACN source monitor ([sacn.rs](file:///d:/ShowTimer/crates/showtimer-control/src/dmx/sacn.rs)).
    - **Modular Pro Outputs**: OSC Out, MIDI Note/CC/PC/MSC Out, Raw TCP/UDP (text/hex), non-blocking HTTP Webhooks ([http_webhook.rs](file:///d:/ShowTimer/crates/showtimer-control/src/adapters/http_webhook.rs)), and Serial (KMTronic/Numato/Custom ASCII) & Network (Shelly Gen2/HTTP) Relays.
  - **Safety, Cue Mapping & Diagnostics ([safety.rs](file:///d:/ShowTimer/crates/showtimer-control/src/safety.rs), [template.rs](file:///d:/ShowTimer/crates/showtimer-control/src/template.rs), [diagnostics.rs](file:///d:/ShowTimer/crates/showtimer-control/src/diagnostics.rs))**:
    - Master **Outputs Armed / Disarmed** gate, **Test Mode**, **Rehearsal Mode suppression**, **PANIC / Emergency Release**, per-mapping debounce cooldown, self-loop packet rejection, reusable bundled presets (DMX-In, ETC Eos, QLab), structured ring-buffered Audit Log, NIC enumeration, and pre-flight conflict guard (port collisions, OSC loopback, multi-NIC wildcard multicast/broadcast warnings, duplicate DMX channels).

### 4. Windows Tauri v2 Desktop App & Accessible Web UI (`apps/windows-tauri`, `web/ui`)
- **Native Windows Shell ([lib.rs](file:///d:/ShowTimer/apps/windows-tauri/src-tauri/src/lib.rs), [windows.rs](file:///d:/ShowTimer/apps/windows-tauri/src-tauri/src/windows.rs), [power.rs](file:///d:/ShowTimer/apps/windows-tauri/src-tauri/src/power.rs))**: Full Tauri v2 IPC command surface, native multi-monitor Stage Display fullscreen launcher, and Win32 `SetThreadExecutionState` wake lock while live.
- **Shared Operator Console & Stage Display ([App.tsx](file:///d:/ShowTimer/web/ui/src/App.tsx), [StageDisplay.tsx](file:///d:/ShowTimer/web/ui/src/components/StageDisplay.tsx), [RunOfShowPanel.tsx](file:///d:/ShowTimer/web/ui/src/components/RunOfShowPanel.tsx), [ShowControlPanel.tsx](file:///d:/ShowTimer/web/ui/src/components/ShowControlPanel.tsx), [SettingsAndSyncPanel.tsx](file:///d:/ShowTimer/web/ui/src/components/SettingsAndSyncPanel.tsx))**:
  - Styled and structured following Modern Web Guidance: native `<dialog>` modals, semantic landmarks & accessible tables, `:focus-visible` high-contrast outlines, `<meta name="color-scheme">` and `<meta name="text-scale">`, `@media (forced-colors: active)` support, color-safe palettes (Standard, High Contrast AAA, Deuteranopia/Protanopia/Tritanopia safe) paired with non-color state icons/borders, tabular numerals, Live Edit Lock, and Hold-to-Confirm safety buttons ([HoldButton.tsx](file:///d:/ShowTimer/web/ui/src/components/HoldButton.tsx)).

### 5. macOS SwiftUI App, UniFFI Bridge & CI (`crates/showtimer-ffi`, `apps/macos-swift`, `.github/workflows`)
- **UniFFI Bridge ([lib.rs](file:///d:/ShowTimer/crates/showtimer-ffi/src/lib.rs), [build-xcframework.sh](file:///d:/ShowTimer/scripts/build-xcframework.sh))**: Exports high-frequency flat `FfiTimerTick`, `ShowTimerFfiObserver` callback protocol, and full JSON CRUD/diagnostics methods cleanly to Swift.
- **macOS SwiftUI App (`ShowTimerShared` + `ShowTimerMac`)**: Platform-agnostic `ShowTimerStore`, `OperatorDashboardView`, `StageDisplayView`, `ShowControlSettingsView`, and `ShowTimerSharedTests` (ready for future iOS/iPadOS targets), wrapped by native macOS `StageDisplayWindowController` (`NSScreen` fullscreen + hotplug recovery), `PowerAndHapticsManager` (`IOPMAssertion`, Force Touch haptics, `UNUserNotificationCenter`), and `RustUniFFIBackend` ([UniFFIBridgeAdapter.swift](file:///d:/ShowTimer/apps/macos-swift/ShowTimerMac/Sources/ShowTimerMac/UniFFIBridgeAdapter.swift)).
- **Cross-Platform CI**: [ci-windows.yml](file:///d:/ShowTimer/.github/workflows/ci-windows.yml) and [ci-macos.yml](file:///d:/ShowTimer/.github/workflows/ci-macos.yml).

### 6. Official Bitfocus Companion Module (`integrations/companion-module-showtimer`)
- Built on `@companion-module/base` ([main.ts](file:///d:/ShowTimer/integrations/companion-module-showtimer/src/main.ts), [actions.ts](file:///d:/ShowTimer/integrations/companion-module-showtimer/src/actions.ts), [feedbacks.ts](file:///d:/ShowTimer/integrations/companion-module-showtimer/src/feedbacks.ts), [variables.ts](file:///d:/ShowTimer/integrations/companion-module-showtimer/src/variables.ts), [presets.ts](file:///d:/ShowTimer/integrations/companion-module-showtimer/src/presets.ts)) with full transport/cue/safety actions, live variables, color feedbacks, and ready-to-drag Stream Deck presets.

---

## Validation Results

| Verification Check | Command | Result |
| :--- | :--- | :--- |
| Rust Formatting | `cargo fmt --all -- --check` | **PASSED** (0 diffs) |
| Rust Strict Linting | `cargo clippy --workspace --all-targets -- -D warnings` | **PASSED** (0 warnings across all 5 crates) |
| `showtimer-core` Unit Tests | `cargo test -p showtimer-core` | **6 / 6 PASSED** (sleep/NTP drift, break absorption, live extension, crash recovery, actuals, SQLite + `.showtimer` round-trip) |
| `showtimer-sync` Tests | `cargo test -p showtimer-sync` | **2 / 2 PASSED** (NTP clock offset filter, real local WS Leader/Follower sync & Producer/Operator RBAC) |
| `showtimer-control` Tests | `cargo test -p showtimer-control` | **11 / 11 PASSED** (OSC round-trip, Art-Net 4 OpDmx, sACN E1.31 priority/Preview_Data/Stream_Terminated, 40Hz DMX Pulse/Fade/HTP/LTP, MIDI MSC, hex TCP/UDP, KMTronic/Numato relays, arming/rehearsal/debounce/loopback safety, conflict analyzer) |
| `showtimer-ffi` Tests & Swift Bindgen | `cargo test -p showtimer-ffi` + `uniffi-bindgen generate --language swift` | **1 / 1 PASSED** + generated `showtimer_ffi.swift` (67 KB) & C headers verified character-for-character against `UniFFIBridgeAdapter.swift` |
| Windows Tauri v2 Desktop Binary | `cargo build -p showtimer-windows` | **PASSED** (`target/debug/showtimer-windows.exe` compiled and linked) |
| Web UI Tests & Production Bundle | `web/ui`: `npm test && npm run build` | **3 / 3 Vitest PASSED**, Vite production bundle built cleanly |
| Bitfocus Companion Module | `integrations/companion-module-showtimer`: `npm run build && npm test` | **`tsc` clean, 2 / 2 Node tests PASSED** |
| macOS SwiftUI / XCFramework | `scripts/build-xcframework.sh` + `swift test` + `swift build` | Wired in [ci-macos.yml](file:///d:/ShowTimer/.github/workflows/ci-macos.yml) (requires macOS/Xcode runner; not executed locally on this Windows host) |
