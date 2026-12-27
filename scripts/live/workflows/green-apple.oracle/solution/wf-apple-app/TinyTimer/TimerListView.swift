import SwiftUI

struct TimerListView: View {
    let store: TimerStore
    @State private var name = ""
    @State private var minutes = 5
    @State private var showsForm = false

    var body: some View {
        NavigationStack {
            List(store.timers) { timer in
                LabeledContent(timer.name, value: "\(timer.minutes) min")
            }
            .navigationTitle("Timers")
            .toolbar { Button("Add timer", systemImage: "plus") { showsForm = true } }
            .sheet(isPresented: $showsForm) { form }
        }
    }

    private var form: some View {
        Form {
            TextField("Name", text: $name)
            Stepper("\(minutes) minutes", value: $minutes, in: 1...120)
            Button("Save", action: save).disabled(name.isEmpty)
        }
    }

    private func save() {
        try? store.add(name: name, minutes: minutes)
        name = ""
        showsForm = false
    }
}
