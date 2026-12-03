import AVFoundation
import SwiftUI

@main
struct WavlyApp: App {
    @Environment(\.scenePhase) private var scenePhase
    @StateObject private var server = WavlyLocalServer.shared

    init() {
        configureAudioSession()
        NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification,
            object: nil,
            queue: .main
        ) { _ in
            configureAudioSession()
        }
    }

    var body: some Scene {
        WindowGroup {
            ZStack {
                Color(red: 9.0 / 255.0, green: 9.0 / 255.0, blue: 13.0 / 255.0)
                    .ignoresSafeArea()

                if let url = server.baseURL {
                    WavlyWebView(url: url)
                        .ignoresSafeArea(edges: .bottom)
                } else {
                    VStack(spacing: 12) {
                        ProgressView()
                            .tint(.white)
                        Text("Wavly")
                            .font(.system(size: 17, weight: .bold))
                            .foregroundColor(.white.opacity(0.85))
                    }
                }
            }
            .preferredColorScheme(.dark)
            .onAppear {
                server.start()
            }
            .onChange(of: scenePhase) { phase in
                if phase == .active {
                    configureAudioSession()
                    server.ensureRunning()
                }
            }
        }
    }
}

private func configureAudioSession() {
    let session = AVAudioSession.sharedInstance()
    try? session.setCategory(.playback, mode: .default, options: [])
    try? session.setActive(true)
}
