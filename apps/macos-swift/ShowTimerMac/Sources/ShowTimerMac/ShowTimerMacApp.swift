import AppKit
import SwiftUI
import ShowTimerShared

@main
struct ShowTimerMacApp: App {
    @State private var store: ShowTimerStore
    private let stageController = StageDisplayWindowController()
    private let powerManager: PowerAndHapticsManager

    init() {
        let appSupport = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first?
            .appendingPathComponent("ShowTimer", isDirectory: true)
        let dbPath = appSupport?.appendingPathComponent("showtimer.db").path ?? ":memory:"

        #if canImport(ShowTimerCoreKit)
        let rustBackend = try? RustUniFFIBackend(dbPath: dbPath)
        let initialStore = ShowTimerStore(backend: rustBackend ?? MockShowTimerBackend())
        #else
        let rustBackend: AnyObject? = nil
        let initialStore = ShowTimerStore(backend: MockShowTimerBackend())
        #endif

        let pm = PowerAndHapticsManager {
            // Wake hook: Rust core evaluates continuous mach_continuous_time automatically.
        }
        self.powerManager = pm
        self._store = State(initialValue: initialStore)

        #if canImport(ShowTimerCoreKit)
        if let rb = rustBackend {
            rb.attachObserver(
                onTick: { tick in
                    Task { @MainActor in
                        initialStore.applyExternalTick(tick)
                        pm.setKeepAwake(tick.runState == .running)
                    }
                },
                onAlert: { _, label, vibrate, notify in
                    Task { @MainActor in
                        if vibrate { pm.triggerHapticAlert() }
                        if notify { pm.postDiscreetNotification(title: "ShowTimer Cue Alert", body: label) }
                    }
                }
            )
        }
        #endif
    }

    var body: some Scene {
        WindowGroup("ShowTimer") {
            OperatorDashboardView(store: store) {
                stageController.openStageDisplay(store: store, fullscreen: true)
            }
            .frame(minWidth: 1024, minHeight: 680)
        }
        .commands {
            CommandMenu("Show Control") {
                Button("Start / Pause") { store.toggleStartPause() }
                    .keyboardShortcut(.space, modifiers: [.command])
                Button("Next Segment") { store.nextSegment() }
                    .keyboardShortcut(.rightArrow, modifiers: [.command])
                Button("Previous Segment") { store.previousSegment() }
                    .keyboardShortcut(.leftArrow, modifiers: [.command])
                Divider()
                Button("Open Fullscreen Stage Display") {
                    stageController.openStageDisplay(store: store, fullscreen: true)
                }
                .keyboardShortcut("f", modifiers: [.command, .shift])
                Button("Close Stage Display") {
                    stageController.closeStageDisplay()
                }
                Divider()
                Button(store.tick.outputsArmed ? "Disarm External Outputs" : "Arm External Outputs") {
                    store.setOutputsArmed(!store.tick.outputsArmed)
                }
                Button("PANIC / Emergency Release DMX") {
                    store.emergencyReleaseAll()
                }
                .keyboardShortcut(".", modifiers: [.command, .shift])
            }
        }
    }
}
