import SwiftUI

@main
struct SurcoApp: App {
    @State private var model = AppModel()
    @Environment(\.scenePhase) private var phase
    @State private var splash = ProcessInfo.processInfo.environment["SURCO_SCREEN"] == nil

    var body: some Scene {
        WindowGroup {
            ZStack {
                ContentView()
                if splash {
                    Splash(palette: model.palette)
                        .transition(.opacity)
                        .task {
                            try? await Task.sleep(for: .milliseconds(1300))
                            withAnimation(.easeOut(duration: 0.35)) { splash = false }
                        }
                }
            }
            .environment(model)
            .onChange(of: phase, initial: true) { _, now in
                if now == .active { model.startSyncLoop() } else { model.stopSyncLoop() }
            }
        }
    }
}

/// Entrada: el disco entra girando y aparece el nombre.
struct Splash: View {
    let palette: ThemePalette
    @State private var shown = false

    var body: some View {
        ZStack {
            palette.background.ignoresSafeArea()
            VStack(spacing: 22) {
                Vinyl(spinning: true)
                    .environment(\.palette, palette)
                    .frame(width: 140, height: 140)
                    .scaleEffect(shown ? 1 : 0.4)
                    .rotationEffect(.degrees(shown ? 0 : -180))
                Text("Surco")
                    .font(.system(size: 38, weight: .bold, design: .rounded))
                    .foregroundStyle(palette.text)
                    .opacity(shown ? 1 : 0)
                    .offset(y: shown ? 0 : 12)
            }
        }
        .onAppear {
            withAnimation(.spring(response: 0.7, dampingFraction: 0.75)) { shown = true }
        }
    }
}
