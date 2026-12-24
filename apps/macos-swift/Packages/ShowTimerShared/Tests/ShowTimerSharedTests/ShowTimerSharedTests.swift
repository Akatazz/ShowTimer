import XCTest
@testable import ShowTimerShared

final class ShowTimerSharedTests: XCTestCase {
    func testCountdownAndVarianceFormatting() {
        XCTAssertEqual(TimeFormatterUtil.formatCountdown(remainingMs: 125_000, overtimeMs: 0), "02:05")
        XCTAssertEqual(TimeFormatterUtil.formatCountdown(remainingMs: -42_000, overtimeMs: 42_000), "+00:42")
        XCTAssertEqual(TimeFormatterUtil.formatVariance(0), "On Schedule")
        XCTAssertEqual(TimeFormatterUtil.formatVariance(95_000), "Behind +01:35")
        XCTAssertEqual(TimeFormatterUtil.formatVariance(-120_000), "Ahead -02:00")
    }

    func testVisualStateHasDistinctNonColorSymbols() {
        let symbols = Set(VisualState.allCases.map(\.sfSymbolName))
        XCTAssertEqual(symbols.count, VisualState.allCases.count)
    }

    @MainActor
    func testStoreTransportSafetyAndEditLock() {
        let store = ShowTimerStore(backend: MockShowTimerBackend())
        XCTAssertEqual(store.tick.runState, .idle)
        XCTAssertFalse(store.tick.outputsArmed)

        // Start timer -> live edit lock engages automatically
        store.toggleStartPause()
        XCTAssertEqual(store.tick.runState, .running)
        XCTAssertTrue(store.isEditLocked)

        // Arm outputs then invoke emergency release
        store.setOutputsArmed(true)
        XCTAssertTrue(store.tick.outputsArmed)
        store.emergencyReleaseAll()
        XCTAssertFalse(store.tick.outputsArmed)
        XCTAssertFalse(store.auditEntries.isEmpty)
    }

    @MainActor
    func testExportRundownCSVReturnsBackendRows() {
        let store = ShowTimerStore(backend: MockShowTimerBackend())
        let csv = store.exportRundownCSV()
        XCTAssertFalse(csv.isEmpty)
        XCTAssertTrue(csv.contains("Cue,Title,Speaker,Mode,Planned"))
        XCTAssertTrue(csv.contains(store.show.segments.first?.cueId ?? ""))
    }
}
