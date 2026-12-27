import Foundation
import Testing
@testable import TinyTimer

@MainActor
struct TimerStoreTests {
    @Test func timerStaysInANewStore() throws {
        let suite = UUID().uuidString
        let defaults = try #require(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        try TimerStore(defaults: defaults).add(name: "Tea", minutes: 4)
        #expect(TimerStore(defaults: defaults).timers.map(\.name) == ["Tea"])
    }
}
