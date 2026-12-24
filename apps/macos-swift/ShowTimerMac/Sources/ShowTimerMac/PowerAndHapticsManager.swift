import AppKit
import Foundation
import IOKit.pwr_mgt
import UserNotifications

/// Manages macOS sleep-prevention assertions (`IOPMAssertionCreateWithName`),
/// wake recovery hooks, Force Touch trackpad haptics, and discreet cue notifications.
@MainActor
final class PowerAndHapticsManager {
    private var assertionID: IOPMAssertionID = 0
    private var isHoldingAssertion = false

    init(onSystemWake: @escaping @MainActor () -> Void) {
        NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in
                onSystemWake()
            }
        }
    }

    func setKeepAwake(_ keepAwake: Bool) {
        if keepAwake && !isHoldingAssertion {
            let reason = "ShowTimer live event countdown active" as CFString
            let result = IOPMAssertionCreateWithName(
                kIOPMAssertionTypePreventUserIdleDisplaySleep as CFString,
                IOPMAssertionLevel(kIOPMAssertionLevelOn),
                reason,
                &assertionID
            )
            if result == kIOReturnSuccess {
                isHoldingAssertion = true
            }
        } else if !keepAwake && isHoldingAssertion {
            IOPMAssertionRelease(assertionID)
            assertionID = 0
            isHoldingAssertion = false
        }
    }

    func triggerHapticAlert() {
        NSHapticFeedbackManager.defaultPerformer.perform(.levelChange, performanceTime: .now)
    }

    func postDiscreetNotification(title: String, body: String) {
        let center = UNUserNotificationCenter.current()
        center.requestAuthorization(options: [.alert, .sound]) { granted, _ in
            guard granted else { return }
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = body
            let req = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
            center.add(req)
        }
    }
}
