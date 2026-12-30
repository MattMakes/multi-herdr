import Foundation
import Observation

struct TinyTimer: Codable, Identifiable, Equatable {
    var id = UUID()
    let name: String
    let minutes: Int
}

@MainActor @Observable
final class TimerStore {
    private static let key = "timers"
    private let defaults: UserDefaults
    private(set) var timers: [TinyTimer]

    init(defaults: UserDefaults) {
        self.defaults = defaults
        let saved = defaults.data(forKey: Self.key) ?? Data("[]".utf8)
        timers = (try? JSONDecoder().decode([TinyTimer].self, from: saved)) ?? []
    }

    func add(name: String, minutes: Int) throws {
        timers.append(TinyTimer(name: name, minutes: minutes))
        defaults.set(try JSONEncoder().encode(timers), forKey: Self.key)
    }
}
