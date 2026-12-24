import SwiftUI

public struct OperatorDashboardView: View {
    @Bindable var store: ShowTimerStore
    public var onOpenStageDisplay: (() -> Void)?

    @State private var selectedSection: OperatorSection = .rundown
    @State private var stageMessageInput: String = ""
    @State private var stageMessageUrgent: Bool = false
    @State private var newSegmentTitle: String = ""
    @State private var newSegmentDurationSec: Int64 = 300
    @State private var showResetConfirm: Bool = false

    public enum OperatorSection: String, CaseIterable, Identifiable {
        case rundown = "Run of Show"
        case remoteInputs = "Remote Control Inputs"
        case cueOutputs = "Cue & Data Outputs"
        case diagnostics = "Network & Diagnostics"
        case accessibility = "Accessibility & Settings"
        public var id: String { rawValue }
    }

    public init(store: ShowTimerStore, onOpenStageDisplay: (() -> Void)? = nil) {
        self.store = store
        self.onOpenStageDisplay = onOpenStageDisplay
    }

    public var body: some View {
        let palette = ShowTimerPalette.forMode(store.settings.colorSafeMode)
        let accent = palette.accent(for: store.tick.visualState)

        NavigationSplitView {
            List(OperatorSection.allCases, selection: $selectedSection) { section in
                Label(section.rawValue, systemImage: iconFor(section))
                    .tag(section)
            }
            .navigationTitle("ShowTimer")
            .frame(minWidth: 220)
        } detail: {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    // Top Status & Safety Strip
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(store.tick.showTitle)
                                .font(.title2.weight(.bold))
                            Text(TimeFormatterUtil.formatVariance(store.tick.scheduleVarianceMs))
                                .font(.subheadline.weight(.semibold).monospacedDigit())
                                .foregroundStyle(accent)
                        }
                        Spacer()

                        Toggle(isOn: $store.manualEditLock) {
                            Label(store.isEditLocked ? "Locked" : "Editable", systemImage: store.isEditLocked ? "lock.fill" : "lock.open")
                        }
                        .toggleStyle(.button)

                        Button(store.tick.rehearsalMode ? "Exit Rehearsal" : "Rehearsal") {
                            store.toggleRehearsal()
                        }
                        .tint(store.tick.rehearsalMode ? .purple : .secondary)

                        Button(store.tick.outputsArmed ? "OUTPUTS ARMED" : "Outputs Disarmed") {
                            store.setOutputsArmed(!store.tick.outputsArmed)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(store.tick.outputsArmed ? .red : .gray)

                        if let openStage = onOpenStageDisplay {
                            Button("Stage Display", systemImage: "tv") {
                                openStage()
                            }
                            .buttonStyle(.borderedProminent)
                        }
                    }

                    // Primary Live Countdown Hero Card
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            Label(store.tick.visualState.label, systemImage: store.tick.visualState.sfSymbolName)
                                .font(.headline.weight(.bold))
                                .foregroundStyle(accent)
                            Spacer()
                            Text("Cue \(store.tick.activeCueId) · Planned \(TimeFormatterUtil.formatHMS(store.tick.segmentPlannedMs))")
                                .font(.subheadline.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }

                        Text(
                            TimeFormatterUtil.formatCountdown(
                                remainingMs: store.tick.segmentRemainingMs,
                                overtimeMs: store.tick.segmentOvertimeMs
                            )
                        )
                        .font(.system(size: 76 * store.settings.uiTextScale, weight: .black, design: .rounded).monospacedDigit())
                        .foregroundStyle(store.tick.visualState == .overtime ? palette.overtime : .primary)

                        Text(store.tick.activeTitle)
                            .font(.title2.weight(.bold))
                        if !store.tick.activeNotes.isEmpty {
                            Text(store.tick.activeNotes)
                                .font(.callout)
                                .foregroundStyle(.secondary)
                        }

                        ProgressView(value: store.tick.progressRatio)
                            .tint(accent)

                        // Quick Operator Controls
                        HStack(spacing: 10) {
                            Button(store.tick.runState == .running ? "Pause" : "Start / Resume", systemImage: store.tick.runState == .running ? "pause.fill" : "play.fill") {
                                store.toggleStartPause()
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(store.tick.runState == .running ? .orange : .green)
                            .keyboardShortcut(.space, modifiers: [])

                            Button("Prev", systemImage: "backward.end.fill") { store.previousSegment() }
                            Button("Next", systemImage: "forward.end.fill") { store.nextSegment() }
                                .buttonStyle(.borderedProminent)

                            Divider().frame(height: 22)

                            Button("-1m") { store.adjustDuration(seconds: -60) }
                            Button("-30s") { store.adjustDuration(seconds: -30) }
                            Button("+30s") { store.adjustDuration(seconds: 30) }
                            Button("+1m") { store.adjustDuration(seconds: 60) }

                            Spacer()

                            Button("Reset Show", role: .destructive) {
                                showResetConfirm = true
                            }
                            .confirmationDialog("Reset entire show timer?", isPresented: $showResetConfirm) {
                                Button("Reset Show to Cue 1", role: .destructive) { store.resetShow() }
                                Button("Reset Current Segment Only") { store.resetSegment() }
                                Button("Cancel", role: .cancel) {}
                            }
                        }

                        // Stage Display Flash Message
                        HStack {
                            TextField("Stage Display Flash Message…", text: $stageMessageInput)
                                .textFieldStyle(.roundedBorder)
                            Toggle("Urgent", isOn: $stageMessageUrgent)
                                .fixedSize()
                            Button("Send") {
                                guard !stageMessageInput.trimmingCharacters(in: .whitespaces).isEmpty else { return }
                                store.sendStageMessage(stageMessageInput, urgent: stageMessageUrgent)
                            }
                            .buttonStyle(.borderedProminent)
                            Button("Clear") {
                                stageMessageInput = ""
                                store.clearStageMessage()
                            }
                        }
                    }
                    .padding(18)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
                    .overlay(RoundedRectangle(cornerRadius: 14).stroke(accent, lineWidth: 2))

                    // Detail Section
                    switch selectedSection {
                    case .rundown:
                        rundownSection
                    case .remoteInputs:
                        ShowControlSettingsView(store: store, panel: .remoteInputs)
                    case .cueOutputs:
                        ShowControlSettingsView(store: store, panel: .cueOutputs)
                    case .diagnostics:
                        ShowControlSettingsView(store: store, panel: .diagnostics)
                    case .accessibility:
                        accessibilitySection
                    }
                }
                .padding(20)
            }
        }
    }

    private var rundownSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("Run of Show")
                    .font(.title3.weight(.bold))
                Spacer()
                TextField("New segment title…", text: $newSegmentTitle)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 240)
                    .disabled(store.isEditLocked)
                Button("+ Add Segment") {
                    guard !newSegmentTitle.trimmingCharacters(in: .whitespaces).isEmpty else { return }
                    store.addSegment(title: newSegmentTitle, durationSeconds: newSegmentDurationSec)
                    newSegmentTitle = ""
                }
                .disabled(store.isEditLocked || newSegmentTitle.trimmingCharacters(in: .whitespaces).isEmpty)
            }

            ForEach(store.show.segments) { seg in
                let isActive = seg.cueId == store.tick.activeCueId
                HStack {
                    Text(seg.cueId)
                        .font(.headline.monospacedDigit())
                        .frame(width: 42, alignment: .leading)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(seg.title).font(.headline)
                        if !seg.speaker.isEmpty || !seg.notes.isEmpty {
                            Text([seg.speaker, seg.notes].filter { !$0.isEmpty }.joined(separator: " · "))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    Spacer()
                    Text(seg.timingMode.displayLabel)
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(.quaternary, in: Capsule())
                    Text(TimeFormatterUtil.formatHMS(seg.plannedDurationMs))
                        .font(.body.monospacedDigit())
                        .frame(width: 72, alignment: .trailing)
                    Button("Go") { store.jumpToCue(seg.cueId) }
                        .buttonStyle(.bordered)
                }
                .padding(10)
                .background(isActive ? Color.accentColor.opacity(0.18) : Color.secondary.opacity(0.06), in: RoundedRectangle(cornerRadius: 8))
            }
        }
    }

    private var accessibilitySection: some View {
        Form {
            Section("Display & Color-Safe Indicators") {
                Picker("Color-Safe Palette", selection: $store.settings.colorSafeMode) {
                    ForEach(ColorSafeMode.allCases, id: \.self) { mode in
                        Text(mode.displayName).tag(mode)
                    }
                }
                Picker("Clock Format", selection: $store.settings.clockFormat) {
                    Text("24-Hour").tag(ClockFormat.twentyFourHour)
                    Text("12-Hour").tag(ClockFormat.twelveHour)
                }
                Slider(value: $store.settings.uiTextScale, in: 0.85...1.6, step: 0.05) {
                    Text("Operator Text Scale (\(Int(store.settings.uiTextScale * 100))%)")
                }
                Slider(value: $store.settings.stageTextScale, in: 0.75...1.5, step: 0.05) {
                    Text("Stage Text Scale (\(Int(store.settings.stageTextScale * 100))%)")
                }
            }
            Section("Alerts & Operator Safeguards") {
                Toggle("Cue Audio Chimes", isOn: $store.settings.soundEnabled)
                Toggle("Haptic / Vibration Alerts", isOn: $store.settings.vibrationEnabled)
                Toggle("Discreet OS Notifications", isOn: $store.settings.notificationsEnabled)
                Toggle("Auto-Lock Rundown Edits While Live", isOn: $store.settings.editLockWhenLive)
                Toggle("Always Launch with External Outputs Disarmed", isOn: $store.settings.startOutputsDisarmed)
            }
        }
        .formStyle(.grouped)
    }

    private func iconFor(_ section: OperatorSection) -> String {
        switch section {
        case .rundown: return "list.bullet.rectangle"
        case .remoteInputs: return "arrow.down.to.line.circle"
        case .cueOutputs: return "lightbulb.led.fill"
        case .diagnostics: return "network"
        case .accessibility: return "accessibility"
        }
    }
}
