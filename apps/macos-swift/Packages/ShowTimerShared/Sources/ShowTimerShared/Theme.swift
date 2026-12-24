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
            return ShowTimerPalette(
                background: Color(red: 0.04, green: 0.06, blue: 0.09),
                surface: Color(red: 0.09, green: 0.12, blue: 0.17),
                foreground: Color(red: 0.97, green: 0.98, blue: 1.0),
                secondaryText: Color(red: 0.65, green: 0.72, blue: 0.82),
                onTrack: Color(red: 0.13, green: 0.77, blue: 0.37),
                nearEnd: Color(red: 0.96, green: 0.62, blue: 0.04),
                wrap: Color(red: 0.98, green: 0.45, blue: 0.09),
                overtime: Color(red: 0.94, green: 0.27, blue: 0.27),
                overtimeBg: Color(red: 0.22, green: 0.03, blue: 0.05)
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
