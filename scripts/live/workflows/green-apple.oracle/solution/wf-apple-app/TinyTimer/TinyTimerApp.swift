import SwiftUI

@main
struct TinyTimerApp: App {
    var body: some Scene {
        WindowGroup { TimerListView(store: TimerStore(defaults: .standard)) }
    }
}
