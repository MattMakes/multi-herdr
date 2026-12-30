import SwiftUI
import WidgetKit

struct Moment: TimelineEntry {
    let date: Date
}

struct Provider: TimelineProvider {
    func placeholder(in context: Context) -> Moment { Moment(date: .now) }

    func getSnapshot(in context: Context, completion: @escaping (Moment) -> Void) {
        completion(Moment(date: .now))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<Moment>) -> Void) {
        completion(Timeline(entries: [Moment(date: .now)], policy: .never))
    }
}

@main
struct TinyTimerWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "TinyTimer", provider: Provider()) { _ in
            Label("Timers", systemImage: "timer").containerBackground(.background, for: .widget)
        }
        .configurationDisplayName("TinyTimer")
        .supportedFamilies([.systemSmall])
    }
}
