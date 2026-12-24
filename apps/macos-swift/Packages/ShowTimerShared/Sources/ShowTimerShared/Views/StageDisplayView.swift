import SwiftUI

public struct StageDisplayView: View {
    @Bindable var store: ShowTimerStore
    @State private var now = Date()

    private let wallTimer = Timer.publish(every: 0.5, on: .main, in: .common).autoconnect()

    public init(store: ShowTimerStore) {
        self.store = store
    }

    public var body: some View {
        let palette = ShowTimerPalette.forMode(store.settings.colorSafeMode)
        let accent = palette.accent(for: store.tick.visualState)
        let isOvertime = store.tick.visualState == .overtime

        ZStack {
            (isOvertime ? palette.overtimeBg : palette.background)
                .ignoresSafeArea()

            VStack(spacing: 20) {
                // Top Header Strip
                HStack {
                    HStack(spacing: 10) {
                        Text(store.tick.showTitle)
                            .font(.title2.weight(.bold))
                            .foregroundStyle(palette.foreground)
                        if store.tick.rehearsalMode {
                            Text("REHEARSAL \(String(format: "%.1fx", store.tick.rehearsalSpeed))")
                                .font(.caption.weight(.heavy))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 4)
                                .background(Color.purple.opacity(0.35), in: Capsule())
                                .foregroundStyle(.white)
                        }
                    }

                    Spacer()

                    HStack(spacing: 16) {
                        Label(store.tick.visualState.label, systemImage: store.tick.visualState.sfSymbolName)
                            .font(.headline.weight(.bold))
                            .padding(.horizontal, 14)
                            .padding(.vertical, 6)
                            .overlay(Capsule().stroke(accent, lineWidth: 2))
                            .foregroundStyle(accent)

                        Text(TimeFormatterUtil.formatWallClock(date: now, format: store.settings.clockFormat))
                            .font(.title2.weight(.bold).monospacedDigit())
                            .foregroundStyle(palette.foreground)
                    }
                }

                Spacer()

                // Urgent Stage Message Overlay
                if let msg = store.tick.stageMessageText, !msg.isEmpty {
                    Text(msg)
                        .font(.system(size: 40 * store.settings.stageTextScale, weight: .black))
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 28)
                        .padding(.vertical, 16)
                        .frame(maxWidth: .infinity)
                        .background(store.tick.stageMessageUrgent ? palette.overtime : Color.yellow, in: RoundedRectangle(cornerRadius: 16))
                        .foregroundStyle(store.tick.stageMessageUrgent ? .white : .black)
                        .accessibilityAddTraits(.isHeader)
                }

                // Giant Tabular Countdown
                Text(
                    TimeFormatterUtil.formatCountdown(
                        remainingMs: store.tick.segmentRemainingMs,
                        overtimeMs: store.tick.segmentOvertimeMs
                    )
                )
                .font(.system(size: 160 * store.settings.stageTextScale, weight: .black, design: .rounded).monospacedDigit())
                .minimumScaleFactor(0.35)
                .lineLimit(1)
                .foregroundStyle(isOvertime ? palette.overtime : palette.foreground)

                if store.stageLayout != .minimal {
                    VStack(spacing: 6) {
                        Text("[\(store.tick.activeCueId)] \(store.tick.activeTitle)")
                            .font(.system(size: 38 * store.settings.stageTextScale, weight: .bold))
                            .foregroundStyle(palette.foreground)
                            .multilineTextAlignment(.center)
                        if !store.tick.activeSpeaker.isEmpty {
                            Text(store.tick.activeSpeaker)
                                .font(.title2)
                                .foregroundStyle(palette.secondaryText)
                        }
                    }
                }

                Spacer()

                // Progress & Schedule Footer
                VStack(spacing: 12) {
                    ProgressView(value: store.tick.progressRatio)
                        .progressViewStyle(.linear)
                        .tint(accent)
                        .scaleEffect(x: 1, y: 2.5, anchor: .center)

                    HStack {
                        Text(store.tick.nextTitle.isEmpty ? "End of Show" : "Next: [\(store.tick.nextCueId)] \(store.tick.nextTitle)")
                            .font(.title3.weight(.semibold))
                            .foregroundStyle(palette.foreground)
                        Spacer()
                        Text("Event Left: \(TimeFormatterUtil.formatHMS(store.tick.showRemainingMs))")
                            .font(.title3.weight(.semibold).monospacedDigit())
                            .foregroundStyle(palette.secondaryText)
                        Spacer()
                        Text(TimeFormatterUtil.formatVariance(store.tick.scheduleVarianceMs))
                            .font(.headline.weight(.bold).monospacedDigit())
                            .foregroundStyle(accent)
                    }
                }
            }
            .padding(36)
            .overlay(
                RoundedRectangle(cornerRadius: 0)
                    .stroke(accent, lineWidth: isOvertime ? 12 : 6)
                    .ignoresSafeArea()
            )
        }
        .onReceive(wallTimer) { now = $0 }
    }
}
