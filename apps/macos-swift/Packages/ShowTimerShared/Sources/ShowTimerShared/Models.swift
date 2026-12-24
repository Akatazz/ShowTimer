import Foundation

public enum TimingMode: String, Codable, CaseIterable, Sendable {
    case duration
    case fixedStart = "fixed_start"
    case breakSegment = "break"
    case optional

    public var displayLabel: String {
        switch self {
        case .duration: return "Duration"
        case .fixedStart: return "Fixed Start"
        case .breakSegment: return "Break"
        case .optional: return "Optional"
        }
    }
}

public enum VisualState: String, Codable, CaseIterable, Sendable {
    case onTrack = "on_track"
    case nearEnd = "near_end"
    case wrap
    case overtime

    public var label: String {
        switch self {
        case .onTrack: return "ON TRACK"
        case .nearEnd: return "NEAR END"
        case .wrap: return "WRAP"
        case .overtime: return "OVERTIME"
        }
    }

    /// Non-color SF Symbol icon for WCAG color-blind accessibility.
    public var sfSymbolName: String {
        switch self {
        case .onTrack: return "checkmark.circle.fill"
        case .nearEnd: return "exclamationmark.triangle.fill"
        case .wrap: return "bell.badge.fill"
        case .overtime: return "xmark.octagon.fill"
        }
    }
}

public enum RunState: String, Codable, Sendable {
    case idle
    case running
    case paused
    case completed
}

public enum ColorSafeMode: String, Codable, CaseIterable, Sendable {
    case standard
    case highContrast = "high_contrast"
    case deuteranopiaSafe = "deuteranopia_safe"
    case protanopiaSafe = "protanopia_safe"
    case tritanopiaSafe = "tritanopia_safe"

    public var displayName: String {
        switch self {
        case .standard: return "Standard Broadcast"
        case .highContrast: return "High Contrast (AAA)"
        case .deuteranopiaSafe: return "Deuteranopia Safe"
        case .protanopiaSafe: return "Protanopia Safe"
        case .tritanopiaSafe: return "Tritanopia Safe"
        }
    }
}

public enum ClockFormat: String, Codable, CaseIterable, Sendable {
    case twelveHour = "twelve_hour"
    case twentyFourHour = "twenty_four_hour"
}

public enum StageLayoutMode: String, Codable, CaseIterable, Sendable {
    case presenter
    case minimal
    case backstage
}

public struct SegmentGroup: Identifiable, Codable, Hashable, Sendable {
    public var id: UUID
    public var title: String
    public var colorToken: String
    public var collapsed: Bool
    public var orderIndex: Int

    enum CodingKeys: String, CodingKey {
        case id, title, collapsed
        case colorToken = "color_token"
        case orderIndex = "order_index"
    }

    public init(id: UUID = UUID(), title: String, colorToken: String = "blue", collapsed: Bool = false, orderIndex: Int = 0) {
        self.id = id
        self.title = title
        self.colorToken = colorToken
        self.collapsed = collapsed
        self.orderIndex = orderIndex
    }
}

public struct Segment: Identifiable, Codable, Hashable, Sendable {
    public var id: UUID
    public var cueId: String
    public var groupId: UUID?
    public var title: String
    public var speaker: String
    public var notes: String
    public var timingMode: TimingMode
    public var plannedDurationMs: Int64
    public var fixedStartTime: String?
    public var hardOut: Bool
    public var absorbOverrun: Bool
    public var minBreakDurationMs: Int64
    public var autoAdvance: Bool
    public var skippable: Bool

    enum CodingKeys: String, CodingKey {
        case id, title, speaker, notes, skippable
        case cueId = "cue_id"
        case groupId = "group_id"
        case timingMode = "timing_mode"
        case plannedDurationMs = "planned_duration_ms"
        case fixedStartTime = "fixed_start_time"
        case hardOut = "hard_out"
        case absorbOverrun = "absorb_overrun"
        case minBreakDurationMs = "min_break_duration_ms"
        case autoAdvance = "auto_advance"
    }

    public init(
        id: UUID = UUID(),
        cueId: String,
        groupId: UUID? = nil,
        title: String,
        speaker: String = "",
        notes: String = "",
        timingMode: TimingMode = .duration,
        plannedDurationMs: Int64 = 300_000,
        fixedStartTime: String? = nil,
        hardOut: Bool = false,
        absorbOverrun: Bool = false,
        minBreakDurationMs: Int64 = 0,
        autoAdvance: Bool = false,
        skippable: Bool = true
    ) {
        self.id = id
        self.cueId = cueId
        self.groupId = groupId
        self.title = title
        self.speaker = speaker
        self.notes = notes
        self.timingMode = timingMode
        self.plannedDurationMs = plannedDurationMs
        self.fixedStartTime = fixedStartTime
        self.hardOut = hardOut
        self.absorbOverrun = absorbOverrun
        self.minBreakDurationMs = minBreakDurationMs
        self.autoAdvance = autoAdvance
        self.skippable = skippable
    }
}

public struct ShowPlan: Identifiable, Codable, Sendable {
    public var id: UUID
    public var schemaVersion: Int
    public var title: String
    public var subtitle: String
    public var timezone: String
    public var groups: [SegmentGroup]
    public var segments: [Segment]
    public var createdAtUtcMs: Int64
    public var updatedAtUtcMs: Int64

    enum CodingKeys: String, CodingKey {
        case id, title, subtitle, timezone, groups, segments
        case schemaVersion = "schema_version"
        case createdAtUtcMs = "created_at_utc_ms"
        case updatedAtUtcMs = "updated_at_utc_ms"
    }

    public static func sample() -> ShowPlan {
        let g1 = SegmentGroup(title: "Opening Session", colorToken: "blue", orderIndex: 0)
        let g2 = SegmentGroup(title: "Keynote & Panel", colorToken: "violet", orderIndex: 1)
        let now = Int64(Date().timeIntervalSince1970 * 1000)
        return ShowPlan(
            id: UUID(),
            schemaVersion: 1,
            title: "Annual Tech Summit — Main Stage",
            subtitle: "Live Keynote & Breakout Run of Show",
            timezone: "Local",
            groups: [g1, g2],
            segments: [
                Segment(cueId: "1", groupId: g1.id, title: "Doors Open & Walk-In", speaker: "Audio/LX Crew", notes: "House at 70%", plannedDurationMs: 300_000, autoAdvance: true),
                Segment(cueId: "2", groupId: g1.id, title: "Welcome & Housekeeping", speaker: "Alex Rivera (MC)", notes: "Handheld Mic 1", plannedDurationMs: 180_000),
                Segment(cueId: "3", groupId: g2.id, title: "Opening Keynote", speaker: "Dr. Maya Lin", notes: "Lav Mic 2 + LX Cue 12", plannedDurationMs: 900_000),
                Segment(cueId: "4", groupId: g2.id, title: "Networking Break", speaker: "", notes: "Absorbs up to 5m overrun", timingMode: .breakSegment, plannedDurationMs: 600_000, absorbOverrun: true, minBreakDurationMs: 300_000),
                Segment(cueId: "5", groupId: g2.id, title: "Closing Remarks", speaker: "Alex Rivera (MC)", notes: "Bring house lights up on Wrap", plannedDurationMs: 240_000)
            ],
            createdAtUtcMs: now,
            updatedAtUtcMs: now
        )
    }
}

public struct TimerTickState: Sendable, Equatable {
    public var revision: UInt64 = 0
    public var showTitle: String = "ShowTimer"
    public var runState: RunState = .idle
    public var visualState: VisualState = .onTrack
    public var rehearsalMode: Bool = false
    public var rehearsalSpeed: Double = 1.0
    public var activeCueId: String = "1"
    public var activeTitle: String = "Ready"
    public var activeSpeaker: String = ""
    public var activeNotes: String = ""
    public var nextCueId: String = ""
    public var nextTitle: String = ""
    public var segmentPlannedMs: Int64 = 300_000
    public var segmentAdjustmentMs: Int64 = 0
    public var segmentElapsedMs: Int64 = 0
    public var segmentRemainingMs: Int64 = 300_000
    public var segmentOvertimeMs: Int64 = 0
    public var progressRatio: Double = 0.0
    public var showElapsedMs: Int64 = 0
    public var showRemainingMs: Int64 = 0
    public var projectedEndUtcMs: Int64 = 0
    public var scheduleVarianceMs: Int64 = 0
    public var stageMessageText: String? = nil
    public var stageMessageUrgent: Bool = false
    public var outputsArmed: Bool = false
    public var testMode: Bool = false

    public init() {}
}

public struct AppSettingsModel: Codable, Sendable, Equatable {
    public var uiTextScale: Double = 1.0
    public var stageTextScale: Double = 1.0
    public var colorSafeMode: ColorSafeMode = .standard
    public var clockFormat: ClockFormat = .twentyFourHour
    public var soundEnabled: Bool = true
    public var vibrationEnabled: Bool = true
    public var notificationsEnabled: Bool = true
    public var editLockWhenLive: Bool = true
    public var holdToConfirmResetMs: Int = 600
    public var startOutputsDisarmed: Bool = true

    public init() {}
}

public struct AuditEntryModel: Identifiable, Codable, Sendable {
    public var id: UInt64
    public var timestampUtcMs: Int64
    public var direction: String
    public var protocolName: String
    public var severity: String
    public var summary: String
    public var detail: String?

    enum CodingKeys: String, CodingKey {
        case id, direction, severity, summary, detail
        case timestampUtcMs = "timestamp_utc_ms"
        case protocolName = "protocol"
    }
}

public struct DiagnosticIssueModel: Identifiable, Codable, Sendable {
    public var id: String { code + title }
    public var level: String
    public var code: String
    public var title: String
    public var detail: String
    public var remediation: String
}

public enum TimeFormatterUtil {
    public static func formatCountdown(remainingMs: Int64, overtimeMs: Int64) -> String {
        if overtimeMs > 0 {
            return "+" + formatHMS(overtimeMs)
        }
        return formatHMS(max(0, remainingMs))
    }

    public static func formatHMS(_ ms: Int64) -> String {
        let absSec = abs(ms) / 1000
        let h = absSec / 3600
        let m = (absSec % 3600) / 60
        let s = absSec % 60
        if h > 0 {
            return String(format: "%02d:%02d:%02d", h, m, s)
        }
        return String(format: "%02d:%02d", m, s)
    }

    public static func formatVariance(_ varianceMs: Int64) -> String {
        if abs(varianceMs) < 1000 {
            return "On Schedule"
        } else if varianceMs > 0 {
            return "Behind +\(formatHMS(varianceMs))"
        } else {
            return "Ahead -\(formatHMS(-varianceMs))"
        }
    }

    public static func formatWallClock(date: Date, format: ClockFormat) -> String {
        let df = DateFormatter()
        df.dateFormat = format == .twentyFourHour ? "HH:mm:ss" : "h:mm:ss a"
        return df.string(from: date)
    }
}
