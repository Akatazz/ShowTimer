---
trigger: model_decision
description: Design standards for LUMOS // ShowTimer UI, Stitch explorations, and future visual work — pro matte broadcast workstation craft with zero AI-dashboard clichés.
---

# LUMOS // ShowTimer — Broadcast Workstation Design Rule

When designing, critiquing, or implementing any UI, theme, icon, or screen for **ShowTimer** (or any **Lumos** ecosystem product):

## 1. Anti-AI-Slop & Hardware Discipline (Mandatory)
- **Never build generic dark-mode SaaS dashboards or "AI infographic" webpages.**
- **No floating rounded cards on navy-slate backgrounds** (`#070b11` / `#0a0f17` with `border-radius: 12px` and drop-shadows). Use a **neutral matte tungsten/charcoal hardware chassis** (`#090A0C`, `#0E1013`, `#121418`, `#181B20`) with crisp `1px` machined seams (`#252930` / `#373D47`) and `0px–2px` architectural edges.
- **No neon glows, drop-shadow halos, dot-grid backgrounds, or translucent glowing status pills.** Status indicators must be **solid, opaque broadcast tally blocks** (inspired by grandMA3, DaVinci Resolve, Ableton Live, and F1 live timing towers).
- **No emojis in production UI controls.** Use crisp geometric technical SVGs or authoritative typographic labels (`LOCKED`, `BUS ARMED`, `REH`, `STAGE OUT`).
- **No decorative wavy clipart or ornamental SVG rings/charts** that don't carry operational telemetry.

## 2. Layout Architecture
- Treat ShowTimer as a **locked-viewport (`100dvb`) flush split-pane desktop workstation**, not a scrolling marketing or admin webpage:
  - Compact top broadcast master bar (`~44px`) with nameplate, show title, solid `SHOW` delta block, master wall clock, and flat interlock switches.
  - Slim left icon-only hardware mode rail (`~52px`).
  - Edge-to-edge horizontal **Race Sector Split Bar** terminating in a straight architectural checkered finish cap.
  - Split primary workspace: Left column houses the flush **Master Countdown Bay** above an independently scrollable sticky-header **Timing Tower**; Right column houses a flush **16:9 Broadcast Multiviewer Stage Confidence Feed**, Pit-Board flash composer, hairline-divided telemetry matrix, and flat silkscreen protocol bus strip.

## 3. Brand Hierarchy & Motorsport / Checkered Flag Identity
- **Parent Brand (LUMOS)**: Keep the twin concentric torus rings + optical core mark clean, precision-etched (`#00D8E8` without glow), and understated — like a laser-etched hardware badge.
- **Product Line (ShowTimer)**: Distinguish ShowTimer via **motorsport pit-wall telemetry & straight architectural checkered-flag motifs** (checkered finish caps on progress/sector tracks, Projected Finish checkered block, and official color-safe race-flag status states: Green Flag `ON TRACK`, Yellow Flag `NEAR END`, Checkered/Amber `WRAP`, Red Flag `OVERTIME`, Purple Sector `REHEARSAL`).
- **Official Protocol Marks**: Render `sACN E1.31`, `Art-Net™ 4`, `Bitfocus Companion` (Warm Gray 50 `#F5F0F1` on Warm Gray 950 `#1A1718`), `OSC`, and `MIDI/MSC` as flat hardware-silkscreen badges — never glossy web stickers. Always include Artistic Licence's required credit (*"Art-Net™ Designed by and Copyright Artistic Licence Engineering Ltd."*) in Art-Net configuration views.

## 4. Live-Show Safety & Accessibility
- Physically isolate destructive controls (`HOLD: RST SEG`, `HOLD: RST SHOW`, `PANIC`) behind a red guard bar and hold-to-confirm interaction.
- Never reuse red overtime/danger styling for normal `BUS ARMED` operational state.
- Never convey state by color alone; pair every race-flag state with a distinct geometric glyph and explicit text label, and preserve High Contrast, Okabe-Ito color-blind safe modes, and `forced-colors: active` fallbacks.
