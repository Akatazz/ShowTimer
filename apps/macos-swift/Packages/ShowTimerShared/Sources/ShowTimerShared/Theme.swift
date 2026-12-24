import SwiftUI

public struct ShowTimerPalette: Sendable {
    public let background: Color
    public let surface: Color
    public let foreground: Color
    public let secondaryText: Color
    public let onTrack: Color
    public let nearEnd: Color
    public let wrap: Color
    public let overtime: Color
    public let overtimeBg: Color

    public static func forMode(_ mode: ColorSafeMode) -> ShowTimerPalette {
        switch mode {
        case .standard:
            // LUMOS × ShowTimer Pit-Wall Telemetry Palette (Pitch Obsidian + Race Flags)
            return ShowTimerPalette(
                background: Color(red: 0.012, green: 0.020, blue: 0.031),
                surface: Color(red: 0.039, green: 0.059, blue: 0.090),
                foreground: Color(red: 0.973, green: 0.980, blue: 0.988),
                secondaryText: Color(red: 0.620, green: 0.690, blue: 0.780),
                onTrack: Color(red: 0.063, green: 0.725, blue: 0.506),
                nearEnd: Color(red: 0.918, green: 0.702, blue: 0.031),
                wrap: Color(red: 0.976, green: 0.451, blue: 0.086),
                overtime: Color(red: 0.937, green: 0.267, blue: 0.267),
                overtimeBg: Color(red: 0.137, green: 0.024, blue: 0.039)
            )
        case .highContrast:
            return ShowTimerPalette(
                background: .black,
                surface: Color(white: 0.10),
                foreground: .white,
                secondaryText: Color(white: 0.85),
                onTrack: Color(red: 0.0, green: 1.0, blue: 0.5),
                nearEnd: Color(red: 1.0, green: 0.88, blue: 0.0),
                wrap: Color(red: 1.0, green: 0.55, blue: 0.0),
                overtime: Color(red: 1.0, green: 0.2, blue: 0.2),
                overtimeBg: Color(red: 0.30, green: 0.0, blue: 0.0)
            )
        case .deuteranopiaSafe, .protanopiaSafe:
            // Okabe-Ito color-blind safe palette (Blue / Amber-Gold / Sky / Vermilion-Magenta)
            return ShowTimerPalette(
                background: Color(red: 0.04, green: 0.05, blue: 0.09),
                surface: Color(red: 0.10, green: 0.12, blue: 0.18),
                foreground: .white,
                secondaryText: Color(white: 0.78),
                onTrack: Color(red: 0.0, green: 0.45, blue: 0.70),
                nearEnd: Color(red: 0.94, green: 0.89, blue: 0.26),
                wrap: Color(red: 0.90, green: 0.62, blue: 0.0),
                overtime: Color(red: 0.80, green: 0.47, blue: 0.65),
                overtimeBg: Color(red: 0.24, green: 0.07, blue: 0.18)
            )
        case .tritanopiaSafe:
            return ShowTimerPalette(
                background: Color(red: 0.04, green: 0.05, blue: 0.09),
                surface: Color(red: 0.10, green: 0.12, blue: 0.18),
                foreground: .white,
                secondaryText: Color(white: 0.78),
                onTrack: Color(red: 0.0, green: 0.62, blue: 0.62),
                nearEnd: Color(red: 0.95, green: 0.68, blue: 0.72),
                wrap: Color(red: 0.90, green: 0.38, blue: 0.38),
                overtime: Color(red: 0.85, green: 0.10, blue: 0.18),
                overtimeBg: Color(red: 0.26, green: 0.03, blue: 0.06)
            )
        }
    }

    public func accent(for state: VisualState) -> Color {
        switch state {
        case .onTrack: return onTrack
        case .nearEnd: return nearEnd
        case .wrap: return wrap
        case .overtime: return overtime
        }
    }
}
