import Foundation
import ShowTimerShared

#if canImport(ShowTimerCoreKit)
import ShowTimerCoreKit

/// Concrete adapter connecting `ShowTimerShared` directly to the compiled Rust UniFFI engine (`ShowTimerBridge`).
public final class RustUniFFIBackend: ShowTimerBackend, @unchecked Sendable {
    private let bridge: ShowTimerBridge
    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()

    public init(dbPath: String, stageDistDir: String? = nil) throws {
        self.bridge = try ShowTimerBridge(dbPath: dbPath, stageDistDir: stageDistDir)
    }

    public func attachObserver(
        onTick: @escaping @Sendable (TimerTickState) -> Void,
        onAlert: @escaping @Sendable (String, String, Bool, Bool) -> Void
    ) {
        let obs = ObserverProxy(onTick: onTick, onAlert: onAlert)
        bridge.setObserver(obs: obs)
    }

    public func currentTick() -> TimerTickState { mapTick(bridge.currentTick()) }
    public func currentShow() -> ShowPlan {
        guard let raw = try? bridge.getCurrentShowJson(),
              let data = raw.data(using: .utf8),
              let plan = try? decoder.decode(ShowPlan.self, from: data) else {
            return .sample()
        }
        return plan
    }

    public func start() throws -> TimerTickState { mapTick(try bridge.start()) }
    public func pause() throws -> TimerTickState { mapTick(try bridge.pause()) }
    public func resume() throws -> TimerTickState { mapTick(try bridge.resume()) }
    public func toggleStartPause() throws -> TimerTickState { mapTick(try bridge.toggleStartPause()) }
    public func resetSegment() throws -> TimerTickState { mapTick(try bridge.resetSegment()) }
    public func resetShow() throws -> TimerTickState { mapTick(try bridge.resetShow()) }
    public func nextSegment() throws -> TimerTickState { mapTick(try bridge.nextSegment()) }
    public func previousSegment() throws -> TimerTickState { mapTick(try bridge.previousSegment()) }
    public func jumpToCueId(_ cueId: String) throws -> TimerTickState { mapTick(try bridge.jumpToCueId(cueId: cueId)) }
    public func adjustCurrentDuration(deltaMs: Int64) throws -> TimerTickState { mapTick(try bridge.adjustCurrentDurationMs(deltaMs: deltaMs)) }
    public func setRehearsalMode(enabled: Bool, speed: Double) throws -> TimerTickState { mapTick(try bridge.setRehearsalMode(enabled: enabled, speedMultiplier: speed)) }
    public func setStageMessage(text: String, urgent: Bool) throws -> TimerTickState {
        mapTick(try bridge.setStageMessage(text: text, urgent: urgent, flash: true, ttlMs: nil))
    }
    public func clearStageMessage() throws -> TimerTickState { mapTick(try bridge.clearStageMessage()) }

    public func updateShowLive(_ show: ShowPlan) throws {
        let data = try encoder.encode(show)
        if let json = String(data: data, encoding: .utf8) {
            _ = try bridge.updateShowLiveJson(showJson: json)
        }
    }

    public func setOutputsArmed(_ armed: Bool) { bridge.setOutputsArmed(armed: armed) }
    public func setTestMode(_ enabled: Bool) { bridge.setTestMode(enabled: enabled) }
    public func emergencyReleaseAll() { bridge.emergencyReleaseAll() }

    public func runDiagnostics(scanDmx: Bool) -> [DiagnosticIssueModel] {
        struct DiagEnvelope: Decodable { let issues: [DiagnosticIssueModel] }
        guard let raw = try? bridge.runDiagnosticsJson(scanDmx: scanDmx),
              let data = raw.data(using: .utf8),
              let parsed = try? decoder.decode(DiagEnvelope.self, from: data) else {
            return []
        }
        return parsed.issues
    }

    public func recentAudit(limit: Int) -> [AuditEntryModel] {
        guard let raw = try? bridge.recentAuditJson(limit: UInt32(limit)),
              let data = raw.data(using: .utf8),
              let entries = try? decoder.decode([AuditEntryModel].self, from: data) else {
            return []
        }
        return entries
    }

    public func exportRundownCSV() -> String { bridge.exportRundownCsv() }

    private final class ObserverProxy: ShowTimerFfiObserver, @unchecked Sendable {
        let onTickCb: @Sendable (TimerTickState) -> Void
        let onAlertCb: @Sendable (String, String, Bool, Bool) -> Void

        init(
            onTick: @escaping @Sendable (TimerTickState) -> Void,
            onAlert: @escaping @Sendable (String, String, Bool, Bool) -> Void
        ) {
            self.onTickCb = onTick
            self.onAlertCb = onAlert
        }

        func onTick(tick: FfiTimerTick) {
            onTickCb(mapTick(tick))
        }

        func onAlert(alertId: String, label: String, visualState: String, soundName: String, vibrate: Bool, notify: Bool) {
            onAlertCb(alertId, label, vibrate, notify)
        }
    }
}

private func mapTick(_ t: FfiTimerTick) -> TimerTickState {
    var out = TimerTickState()
    out.revision = t.revision
    out.showTitle = t.showTitle
    out.runState = RunState(rawValue: t.runState) ?? .idle
    out.visualState = VisualState(rawValue: t.visualState) ?? .onTrack
    out.rehearsalMode = t.rehearsalMode
    out.rehearsalSpeed = t.rehearsalSpeed
    out.activeCueId = t.activeCueId
    out.activeTitle = t.activeTitle
    out.activeSpeaker = t.activeSpeaker
    out.activeNotes = t.activeNotes
    out.nextCueId = t.nextCueId
    out.nextTitle = t.nextTitle
    out.segmentPlannedMs = t.segmentPlannedMs
    out.segmentAdjustmentMs = t.segmentAdjustmentMs
    out.segmentElapsedMs = t.segmentElapsedMs
    out.segmentRemainingMs = t.segmentRemainingMs
    out.segmentOvertimeMs = t.segmentOvertimeMs
    out.progressRatio = t.progressRatio
    out.showElapsedMs = t.showElapsedMs
    out.showRemainingMs = t.showRemainingMs
    out.projectedEndUtcMs = t.projectedEndUtcMs
    out.scheduleVarianceMs = t.scheduleVarianceMs
    out.stageMessageText = t.stageMessageText
    out.stageMessageUrgent = t.stageMessageUrgent
    out.outputsArmed = t.outputsArmed
    out.testMode = t.testMode
    return out
}
#endif
