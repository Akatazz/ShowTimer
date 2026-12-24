import AppKit
import SwiftUI
import ShowTimerShared

/// Manages a dedicated native macOS Stage Display `NSWindow` pinned to any external
/// `NSScreen` (HDMI/SDI confidence monitor or projector), recovering automatically if displays hotplug.
@MainActor
final class StageDisplayWindowController {
    private var stageWindow: NSWindow?
    private var preferredScreenName: String?
    private var screenObserver: NSObjectProtocol?

    init() {
        screenObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                self?.repositionToPreferredScreen()
            }
        }
    }

    deinit {
        if let obs = screenObserver {
            NotificationCenter.default.removeObserver(obs)
        }
    }

    func availableScreens() -> [NSScreen] {
        NSScreen.screens
    }

    func openStageDisplay(store: ShowTimerStore, screenIndex: Int? = nil, fullscreen: Bool = true) {
        let screens = NSScreen.screens
        let chosenScreen: NSScreen? = {
            if let idx = screenIndex, screens.indices.contains(idx) {
                return screens[idx]
            }
            // Prefer first non-main external display when available
            return screens.first(where: { $0 != NSScreen.main }) ?? NSScreen.main
        }()

        preferredScreenName = chosenScreen?.localizedName

        if let existing = stageWindow {
            position(window: existing, on: chosenScreen, fullscreen: fullscreen)
            existing.makeKeyAndOrderFront(nil)
            return
        }

        let frame = chosenScreen?.frame ?? NSRect(x: 100, y: 100, width: 1280, height: 720)
        let styleMask: NSWindow.StyleMask = fullscreen
            ? [.borderless, .fullSizeContentView]
            : [.titled, .closable, .resizable, .miniaturizable]

        let window = NSWindow(
            contentRect: frame,
            styleMask: styleMask,
            backing: .buffered,
            defer: false
        )
        window.title = "ShowTimer — Stage Display"
        window.isReleasedWhenClosed = false
        window.backgroundColor = .black
        window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        window.level = fullscreen ? .floating : .normal
        window.contentView = NSHostingView(rootView: StageDisplayView(store: store))

        position(window: window, on: chosenScreen, fullscreen: fullscreen)
        window.makeKeyAndOrderFront(nil)
        self.stageWindow = window
    }

    func closeStageDisplay() {
        stageWindow?.close()
        stageWindow = nil
    }

    private func repositionToPreferredScreen() {
        guard let window = stageWindow, let targetName = preferredScreenName else { return }
        if let match = NSScreen.screens.first(where: { $0.localizedName == targetName }) {
            window.setFrame(match.frame, display: true)
        }
    }

    private func position(window: NSWindow, on screen: NSScreen?, fullscreen: Bool) {
        guard let target = screen else { return }
        if fullscreen {
            window.setFrame(target.frame, display: true)
        } else {
            let rect = NSRect(
                x: target.visibleFrame.midX - 640,
                y: target.visibleFrame.midY - 360,
                width: 1280,
                height: 720
            )
            window.setFrame(rect, display: true)
        }
    }
}
