import Foundation
import Observation

/// Abstraction over the shared Rust UniFFI engine (`ShowTimerBridge`) so `ShowTimerShared`
/// runs natively against Rust in production AND compiles cleanly for SwiftUI Previews and `swift test`.
public protocol ShowTimerBackend: Sendable {
    func currentTick() -> TimerTickState
    func currentShow() -> ShowPlan
    func start() throws -> TimerTickState
    func pause() throws -> TimerTickState
    func resume() throws -> TimerTickState
    func toggleStartPause() throws -> TimerTickState
    func resetSegment() throws -> TimerTickState
    func resetShow() throws -> TimerTickState
    func nextSegment() throws -> TimerTickState
    func previousSegment() throws -> TimerTickState
    func jumpToCueId(_ cueId: String) throws -> TimerTickState
    func adjustCurrentDuration(deltaMs: Int64) throws -> TimerTickState
    func setRehearsalMode(enabled: Bool, speed: Double) throws -> TimerTickState
    func setStageMessage(text: String, urgent: Bool) throws -> TimerTickState
    func clearStageMessage() throws -> TimerTickState
    func updateShowLive(_ show: ShowPlan) throws
    func setOutputsArmed(_ armed: Bool)
    func setTestMode(_ enabled: Bool)
    func emergencyReleaseAll()
    func runDiagnostics(scanDmx: Bool) -> [DiagnosticIssueModel]
    func recentAudit(limit: Int) -> [AuditEntryModel]
    func exportRundownCSV() -> String
}

/// Lightweight pure-Swift fallback backend used in SwiftUI Previews and standalone SwiftPM unit tests.
public final class MockShowTimerBackend: ShowTimerBackend, @unchecked Sendable {
    private let lock = NSLock()
    private var show: ShowPlan
    private var tick: TimerTickState
    private var activeIndex: Int = 0
    private var audit: [AuditEntryModel] = []

    public init(show: ShowPlan = .sample()) {
        self.show = show
        var t = TimerTickState()
        t.showTitle = show.title
        if let first = show.segments.first {
            t.activeCueId = first.cueId
            t.activeTitle = first.title
            t.activeSpeaker = first.speaker
            t.activeNotes = first.notes
            t.segmentPlannedMs = first.plannedDurationMs
            t.segmentRemainingMs = first.plannedDurationMs
        }
        if show.segments.count > 1 {
            t.nextCueId = show.segments[1].cueId
            t.nextTitle = show.segments[1].title
        }
        t.showRemainingMs = show.segments.reduce(0) { $0 + $1.plannedDurationMs }
        self.tick = t
    }

    public func currentTick() -> TimerTickState { lock.withLock { tick } }
    public func currentShow() -> ShowPlan { lock.withLock { show } }

    public func start() throws -> TimerTickState {
        lock.withLock {
            tick.runState = .running
            tick.revision += 1
            return tick
        }
    }

    public func pause() throws -> TimerTickState {
        lock.withLock {
            tick.runState = .paused
            tick.revision += 1
            return tick
        }
    }

    public func resume() throws -> TimerTickState {
        lock.withLock {
            tick.runState = .running
            tick.revision += 1
            return tick
        }
    }

    public func toggleStartPause() throws -> TimerTickState {
        lock.withLock {
            tick.runState = (tick.runState == .running) ? .paused : .running
            tick.revision += 1
            return tick
        }
    }

    public func resetSegment() throws -> TimerTickState {
        lock.withLock {
            tick.segmentAdjustmentMs = 0
            tick.segmentElapsedMs = 0
            tick.segmentRemainingMs = tick.segmentPlannedMs
            tick.segmentOvertimeMs = 0
            tick.visualState = .onTrack
            tick.revision += 1
            return tick
        }
    }

    public func resetShow() throws -> TimerTickState {
        lock.withLock {
            activeIndex = 0
            tick.runState = .idle
            syncActiveSegmentLocked()
            return tick
        }
    }

    public func nextSegment() throws -> TimerTickState {
        lock.withLock {
            if activeIndex + 1 < show.segments.count {
                activeIndex += 1
                syncActiveSegmentLocked()
            } else {
                tick.runState = .completed
            }
            return tick
        }
    }

    public func previousSegment() throws -> TimerTickState {
        lock.withLock {
            if activeIndex > 0 {
                activeIndex -= 1
                syncActiveSegmentLocked()
            }
            return tick
        }
    }

    public func jumpToCueId(_ cueId: String) throws -> TimerTickState {
        lock.withLock {
            if let idx = show.segments.firstIndex(where: { $0.cueId.caseInsensitiveCompare(cueId) == .orderedSame }) {
                activeIndex = idx
                syncActiveSegmentLocked()
            }
            return tick
        }
    }

    public func adjustCurrentDuration(deltaMs: Int64) throws -> TimerTickState {
        lock.withLock {
            tick.segmentAdjustmentMs += deltaMs
            tick.segmentRemainingMs += deltaMs
            tick.revision += 1
            return tick
        }
    }

    public func setRehearsalMode(enabled: Bool, speed: Double) throws -> TimerTickState {
        lock.withLock {
            tick.rehearsalMode = enabled
            tick.rehearsalSpeed = speed
            return tick
        }
    }

    public func setStageMessage(text: String, urgent: Bool) throws -> TimerTickState {
        lock.withLock {
            tick.stageMessageText = text
            tick.stageMessageUrgent = urgent
            return tick
        }
    }

    public func clearStageMessage() throws -> TimerTickState {
        lock.withLock {
            tick.stageMessageText = nil
            tick.stageMessageUrgent = false
            return tick
        }
    }

    public func updateShowLive(_ updated: ShowPlan) throws {
        lock.withLock {
            show = updated
            tick.showTitle = updated.title
            syncActiveSegmentLocked()
        }
    }

    public func setOutputsArmed(_ armed: Bool) {
        lock.withLock {
            tick.outputsArmed = armed
            audit.insert(
                AuditEntryModel(
                    id: UInt64(audit.count + 1),
                    timestampUtcMs: Int64(Date().timeIntervalSince1970 * 1000),
                    direction: "system",
                    protocolName: "safety",
                    severity: armed ? "warn" : "info",
                    summary: armed ? "Outputs ARMED" : "Outputs DISARMED",
                    detail: nil
                ),
                at: 0
            )
        }
    }

    public func setTestMode(_ enabled: Bool) {
        lock.withLock { tick.testMode = enabled }
    }

    public func emergencyReleaseAll() {
        lock.withLock {
            tick.outputsArmed = false
            audit.insert(
                AuditEntryModel(
                    id: UInt64(audit.count + 1),
                    timestampUtcMs: Int64(Date().timeIntervalSince1970 * 1000),
                    direction: "system",
                    protocolName: "safety",
                    severity: "warn",
                    summary: "EMERGENCY RELEASE / DMX Priority Cleared",
                    detail: nil
                ),
                at: 0
            )
        }
    }

    public func runDiagnostics(scanDmx: Bool) -> [DiagnosticIssueModel] {
        [
            DiagnosticIssueModel(
                level: "ok",
                code: "ALL_CLEAR",
                title: scanDmx ? "Network & DMX Pre-Flight Clear" : "Port & DMX Conflict Check Clear",
                detail: "No overlapping ports, OSC loopback loops, or duplicate DMX channels detected.",
                remediation: "Arm outputs when ready for live show."
            )
        ]
    }

    public func recentAudit(limit: Int) -> [AuditEntryModel] {
        lock.withLock { Array(audit.prefix(limit)) }
    }

    public func exportRundownCSV() -> String {
        lock.withLock {
            var lines = ["Cue,Title,Speaker,Mode,Planned"]
            for s in show.segments {
                lines.append("\(s.cueId),\"\(s.title)\",\"\(s.speaker)\",\(s.timingMode.rawValue),\(TimeFormatterUtil.formatHMS(s.plannedDurationMs))")
            }
            return lines.joined(separator: "\n")
        }
    }

    private func syncActiveSegmentLocked() {
        guard show.segments.indices.contains(activeIndex) else { return }
        let seg = show.segments[activeIndex]
        tick.activeCueId = seg.cueId
        tick.activeTitle = seg.title
        tick.activeSpeaker = seg.speaker
        tick.activeNotes = seg.notes
        tick.segmentPlannedMs = seg.plannedDurationMs
        tick.segmentAdjustmentMs = 0
        tick.segmentElapsedMs = 0
        tick.segmentRemainingMs = seg.plannedDurationMs
        tick.segmentOvertimeMs = 0
        tick.visualState = .onTrack
        if activeIndex + 1 < show.segments.count {
            tick.nextCueId = show.segments[activeIndex + 1].cueId
            tick.nextTitle = show.segments[activeIndex + 1].title
        } else {
            tick.nextCueId = ""
            tick.nextTitle = ""
        }
        tick.revision += 1
    }
}

/// Platform-agnostic reactive SwiftUI store shared by macOS now and future iOS/iPadOS targets.
@MainActor
@Observable
public final class ShowTimerStore {
    public var tick: TimerTickState
    public var show: ShowPlan
    public var settings: AppSettingsModel = AppSettingsModel()
    public var stageLayout: StageLayoutMode = .presenter
    public var manualEditLock: Bool = false
    public var diagnostics: [DiagnosticIssueModel] = []
    public var auditEntries: [AuditEntryModel] = []
    public var lastNotice: String? = nil

    // Separate settings models for Remote Inputs vs. Cue Outputs (bridged to Rust ShowControlConfig JSON)
    public var oscInEnabled: Bool = true
    public var oscInPort: Int = 8000
    public var oscInBindInterface: String = "0.0.0.0"
    public var companionEnabled: Bool = true
    public var companionPort: Int = 8089
    public var midiInEnabled: Bool = false
    public var artNetEnabled: Bool = false
    public var artNetTargetIp: String = "127.0.0.1"
    public var artNetUniverse: Int = 0
    public var sacnEnabled: Bool = false
    public var sacnUniverse: Int = 1
    public var sacnPriority: Int = 100
    public var sacnPreviewInTest: Bool = true

    private let backend: ShowTimerBackend

    public var isEditLocked: Bool {
        manualEditLock || (settings.editLockWhenLive && tick.runState == .running)
    }

    public init(backend: ShowTimerBackend = MockShowTimerBackend()) {
        self.backend = backend
        self.show = backend.currentShow()
        self.tick = backend.currentTick()
    }

    public func applyExternalTick(_ newTick: TimerTickState) {
        self.tick = newTick
    }

    public func toggleStartPause() {
        if let updated = try? backend.toggleStartPause() { tick = updated }
    }

    public func nextSegment() {
        if let updated = try? backend.nextSegment() { tick = updated }
    }

    public func previousSegment() {
        if let updated = try? backend.previousSegment() { tick = updated }
    }

    public func resetSegment() {
        if let updated = try? backend.resetSegment() { tick = updated }
    }

    public func resetShow() {
        if let updated = try? backend.resetShow() { tick = updated }
    }

    public func jumpToCue(_ cueId: String) {
        if let updated = try? backend.jumpToCueId(cueId) { tick = updated }
    }

    public func adjustDuration(seconds: Int64) {
        if let updated = try? backend.adjustCurrentDuration(deltaMs: seconds * 1000) { tick = updated }
    }

    public func toggleRehearsal() {
        if let updated = try? backend.setRehearsalMode(enabled: !tick.rehearsalMode, speed: 1.0) {
            tick = updated
        }
    }

    public func sendStageMessage(_ text: String, urgent: Bool) {
        if let updated = try? backend.setStageMessage(text: text, urgent: urgent) {
            tick = updated
        }
    }

    public func clearStageMessage() {
        if let updated = try? backend.clearStageMessage() {
            tick = updated
        }
    }

    public func moveSegments(from offsets: IndexSet, to destination: Int) {
        guard !isEditLocked else { return }
        var copy = show.segments
        // Platform-independent IndexSet move (avoids Foundation/SwiftUI ambiguity)
        let moving = offsets.sorted().map { copy[$0] }
        for idx in offsets.sorted(by: >) { copy.remove(at: idx) }
        let adjustedDest = min(destination - offsets.filter { $0 < destination }.count, copy.count)
        copy.insert(contentsOf: moving, at: max(0, adjustedDest))
        show.segments = copy
        try? backend.updateShowLive(show)
    }

    public func addSegment(title: String, durationSeconds: Int64) {
        guard !isEditLocked else { return }
        let nextCue = String(show.segments.count + 1)
        let seg = Segment(cueId: nextCue, groupId: show.groups.first?.id, title: title, plannedDurationMs: durationSeconds * 1000)
        show.segments.append(seg)
        try? backend.updateShowLive(show)
    }

    public func setOutputsArmed(_ armed: Bool) {
        backend.setOutputsArmed(armed)
        tick = backend.currentTick()
        auditEntries = backend.recentAudit(limit: 100)
    }

    public func setTestMode(_ enabled: Bool) {
        backend.setTestMode(enabled)
        tick = backend.currentTick()
    }

    public func emergencyReleaseAll() {
        backend.emergencyReleaseAll()
        tick = backend.currentTick()
        auditEntries = backend.recentAudit(limit: 100)
        lastNotice = "Emergency Release executed: Outputs Disarmed & DMX Priority Cleared."
    }

    public func runDiagnostics(scanDmx: Bool) {
        diagnostics = backend.runDiagnostics(scanDmx: scanDmx)
        auditEntries = backend.recentAudit(limit: 100)
    }

    public func exportRundownCSV() -> String {
        return backend.exportRundownCSV()
    }
}
