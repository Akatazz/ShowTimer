import SwiftUI

/// Strictly separated Show Control Settings panels:
/// - Remote Control Inputs (OSC, Bitfocus Companion, MIDI/MSC, TCP/UDP, GPI)
/// - Cue & Data Outputs (Master Arm, Test Mode, Panic Release, Art-Net 4, sACN E1.31)
/// - Network & Diagnostics (Conflict Check, DMX Network Scan, Audit Log)
public struct ShowControlSettingsView: View {
    public enum Panel {
        case remoteInputs
        case cueOutputs
        case diagnostics
    }

    @Bindable var store: ShowTimerStore
    public let panel: Panel

    public init(store: ShowTimerStore, panel: Panel) {
        self.store = store
        self.panel = panel
    }

    public var body: some View {
        switch panel {
        case .remoteInputs:
            Form {
                Section("OSC Input Server (UDP)") {
                    Toggle("Enable OSC Remote Control Input", isOn: $store.oscInEnabled)
                    TextField("Bind Interface IP", text: $store.oscInBindInterface)
                    Stepper("OSC UDP Port: \(store.oscInPort)", value: $store.oscInPort, in: 1024...65535)
                    Text("Supported: /showtimer/start, /pause, /toggle, /next, /prev, /reset, /jump/cue <id>, /adjust <sec>, /message <text>")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Section("Bitfocus Companion (Bidirectional WebSocket / HTTP)") {
                    Toggle("Enable Companion API Listener", isOn: $store.companionEnabled)
                    Stepper("Companion Port: \(store.companionPort)", value: $store.companionPort, in: 1024...65535)
                    Text("Connect companion-module-showtimer to ws://<mac-ip>:\(store.companionPort)/ws/companion for Stream Deck variables and feedbacks.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Section("MIDI / MSC & Auxiliary Inputs") {
                    Toggle("Enable MIDI / MIDI Show Control (CoreMIDI)", isOn: $store.midiInEnabled)
                }
            }
            .formStyle(.grouped)

        case .cueOutputs:
            Form {
                Section("Safety & Manual Override") {
                    HStack {
                        Button(store.tick.outputsArmed ? "OUTPUTS ARMED — Disarm" : "Outputs Disarmed — Arm Live") {
                            store.setOutputsArmed(!store.tick.outputsArmed)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(store.tick.outputsArmed ? .red : .green)

                        Button(store.tick.testMode ? "Test Mode: ON (sACN Preview)" : "Enable Test Mode") {
                            store.setTestMode(!store.tick.testMode)
                        }
                        .buttonStyle(.bordered)

                        Spacer()

                        Button("PANIC / Release DMX", role: .destructive) {
                            store.emergencyReleaseAll()
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(.red)
                    }
                }

                Section("Art-Net 4 Lighting Output (UDP 6454)") {
                    Toggle("Enable Art-Net 4 Output", isOn: $store.artNetEnabled)
                    TextField("Target Node or Broadcast IP", text: $store.artNetTargetIp)
                    Stepper("Art-Net Universe: \(store.artNetUniverse)", value: $store.artNetUniverse, in: 0...32767)
                }

                Section("sACN / ANSI E1.31 Lighting Output (UDP 5568)") {
                    Toggle("Enable sACN E1.31 Output", isOn: $store.sacnEnabled)
                    Stepper("sACN Universe: \(store.sacnUniverse)", value: $store.sacnUniverse, in: 1...63999)
                    Stepper("Priority (0–200): \(store.sacnPriority)", value: $store.sacnPriority, in: 0...200)
                    Toggle("Set E1.31 Preview_Data Flag in Test Mode", isOn: $store.sacnPreviewInTest)
                }
            }
            .formStyle(.grouped)

        case .diagnostics:
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    Button("Run Conflict Diagnostics") { store.runDiagnostics(scanDmx: false) }
                    Button("Scan Art-Net & sACN Network") { store.runDiagnostics(scanDmx: true) }
                        .buttonStyle(.borderedProminent)
                }

                ForEach(store.diagnostics) { issue in
                    VStack(alignment: .leading, spacing: 4) {
                        Text("[\(issue.level.uppercased())] \(issue.title)")
                            .font(.headline)
                        Text(issue.detail).font(.subheadline)
                        Text("Guidance: \(issue.remediation)")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10))
                }

                Text("Command & Cue Audit Log")
                    .font(.headline)
                    .padding(.top, 8)

                if store.auditEntries.isEmpty {
                    Text("No commands or cue triggers logged yet.")
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(store.auditEntries) { entry in
                        Text("[\(entry.direction.uppercased())/\(entry.protocolName)] (\(entry.severity)) \(entry.summary)")
                            .font(.system(.caption, design: .monospaced))
                    }
                }
            }
        }
    }
}
