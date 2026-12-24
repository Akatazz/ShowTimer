# ShowTimer

Cross-platform live event timing and professional show-control suite built on a **shared Rust core** powering both a **Windows desktop app (Rust + Tauri v2)** and a **macOS native app (Swift / SwiftUI via UniFFI)**, plus an embedded **LAN Web Stage Display** and official **Bitfocus Companion** module.

## Architecture

- **`crates/showtimer-core`**: Drift-free anchor-based timing engine (continuous boot clock + UTC wall-clock reconciliation across screen locks/sleep and NTP jumps), schedule variance & break overrun absorption solver, SQLite WAL crash-recovery storage, `.showtimer` portable bundle + CSV/Markdown/Actuals export, and `rodio` synthesized cue audio chimes.
- **`crates/showtimer-sync`**: Embedded Axum HTTP/WebSocket server, LAN Web Stage Display (`/stage`), Leader/Follower/Hot-Standby clock-offset synchronization, role-gated remote cue updates, and mDNS (`_showtimer._tcp.local.`) discovery.
- **`crates/showtimer-control`**: Strictly separated **Remote Control Inputs** (OSC Server + two-way feedback, Bitfocus Companion bidirectional WS/HTTP API, MIDI/MSC In, Raw TCP/UDP In, Serial GPI) and **Cue & Data Outputs** (Art-Net 4 + ArtPoll scanner, ANSI E1.31 sACN with Priority / Preview_Data / 3× Stream_Terminated + source monitor, 40Hz HTP/LTP DMX compositor, OSC Out, MIDI/MSC Out, TCP/UDP Out, HTTP Webhooks, Serial/IP Relays), Master Arm/Test Mode/Panic interlocks, anti-bounce/loop protection, audit log, and pre-flight network conflict diagnostics.
- **`crates/showtimer-ffi`**: UniFFI bindings and `uniffi-bindgen` runner generating `ShowTimerCore.xcframework` + Swift wrapper for Apple platforms.
- **`web/ui`**: Accessible, color-safe React + TypeScript Operator Console and Stage Display shared by Windows Tauri v2 and LAN web tablets.
- **`apps/windows-tauri`**: Tauri v2 Windows desktop app with native multi-monitor Stage Display window management and Win32 `SetThreadExecutionState` sleep guard.
- **`apps/macos-swift`**: SwiftUI macOS app (`ShowTimerMac`) built over iOS/iPadOS-ready `ShowTimerShared`, AppKit `NSScreen` Stage Display controller, `IOPMAssertion` wake lock, and Force Touch haptics.
- **`integrations/companion-module-showtimer`**: Official Bitfocus Companion v3/v4 module (`@companion-module/base`) with Actions, Feedbacks, Variables, and Stream Deck presets.

## Quick Verification Commands

```bash
# Rust core, sync, control, and UniFFI bridge tests
cargo test -p showtimer-core -p showtimer-sync -p showtimer-control -p showtimer-ffi

# Web UI unit tests & production bundle
cd web/ui && npm ci && npm test && npm run build

# Bitfocus Companion module build & tests
cd integrations/companion-module-showtimer && npm ci && npm run build && npm test

# Windows Tauri desktop build (requires MSVC Build Tools on Windows)
cargo build -p showtimer-windows

# macOS Universal XCFramework + SwiftUI build (on macOS with Xcode)
./scripts/build-xcframework.sh
cd apps/macos-swift/Packages/ShowTimerShared && swift test
cd ../../ShowTimerMac && swift build -c release
```
