import SwiftUI

@main
struct SurcoApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environment(model)
                .preferredColorScheme(.dark)
                .tint(Palette.accent)
        }
    }
}
