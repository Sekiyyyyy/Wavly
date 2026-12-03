import AVFoundation
import MediaPlayer
import SwiftUI
import UIKit
import WebKit

private final class WeakScriptHandler: NSObject, WKScriptMessageHandler {
    weak var delegate: WKScriptMessageHandler?
    init(delegate: WKScriptMessageHandler) {
        self.delegate = delegate
    }
    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        delegate?.userContentController(userContentController, didReceive: message)
    }
}

struct WavlyWebView: UIViewRepresentable {
    let url: URL

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeUIView(context: Context) -> WKWebView {
        let contentController = WKUserContentController()
        let weakHandler = WeakScriptHandler(delegate: context.coordinator)
        contentController.add(weakHandler, name: "wavlyOpenExternal")
        contentController.add(weakHandler, name: "wavlyPlayerState")

        let appVersion = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.13.0"
        let bridgeScript = """
        window.wavlyNative = {
          platform: 'ios',
          isNativeApp: true,
          version: '\(appVersion)',
          openExternal: function(url) {
            if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.wavlyOpenExternal) {
              window.webkit.messageHandlers.wavlyOpenExternal.postMessage(String(url));
            }
          },
          sendPlayerState: function(state) {
            if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.wavlyPlayerState) {
              window.webkit.messageHandlers.wavlyPlayerState.postMessage(state);
            }
          }
        };
        """
        contentController.addUserScript(
            WKUserScript(source: bridgeScript, injectionTime: .atDocumentStart, forMainFrameOnly: true)
        )

        let config = WKWebViewConfiguration()
        config.userContentController = contentController
        config.websiteDataStore = .default()
        config.allowsInlineMediaPlayback = true
        config.allowsAirPlayForMediaPlayback = true
        config.allowsPictureInPictureMediaPlayback = true
        config.mediaTypesRequiringUserActionForPlayback = []

        let webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = context.coordinator
        webView.uiDelegate = context.coordinator
        webView.isOpaque = false
        let obsidian = UIColor(red: 9.0 / 255.0, green: 9.0 / 255.0, blue: 13.0 / 255.0, alpha: 1.0)
        webView.backgroundColor = obsidian
        webView.scrollView.backgroundColor = obsidian
        webView.scrollView.bounces = false
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        webView.allowsBackForwardNavigationGestures = true

        context.coordinator.attach(webView: webView)
        webView.load(URLRequest(url: url))
        return webView
    }

    func updateUIView(_ uiView: WKWebView, context: Context) {
        if uiView.url == nil {
            uiView.load(URLRequest(url: url))
        }
    }

    final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
        private weak var webView: WKWebView?
        private var lastArtworkURL: String?
        private var cachedArtwork: MPMediaItemArtwork?
        private var remoteCommandsBound = false

        func attach(webView: WKWebView) {
            self.webView = webView
            bindRemoteCommands()
        }

        private func bindRemoteCommands() {
            guard !remoteCommandsBound else { return }
            remoteCommandsBound = true

            let center = MPRemoteCommandCenter.shared()
            center.playCommand.isEnabled = true
            center.pauseCommand.isEnabled = true
            center.togglePlayPauseCommand.isEnabled = true
            center.nextTrackCommand.isEnabled = true
            center.previousTrackCommand.isEnabled = true

            center.playCommand.addTarget { [weak self] _ in
                self?.dispatchMediaCommand("play")
                return .success
            }
            center.pauseCommand.addTarget { [weak self] _ in
                self?.dispatchMediaCommand("pause")
                return .success
            }
            center.togglePlayPauseCommand.addTarget { [weak self] _ in
                self?.dispatchMediaCommand("play-pause")
                return .success
            }
            center.nextTrackCommand.addTarget { [weak self] _ in
                self?.dispatchMediaCommand("next")
                return .success
            }
            center.previousTrackCommand.addTarget { [weak self] _ in
                self?.dispatchMediaCommand("previous")
                return .success
            }
        }

        private func dispatchMediaCommand(_ command: String) {
            DispatchQueue.main.async { [weak self] in
                self?.webView?.evaluateJavaScript(
                    "window.__wavlyNativeMediaCommand && window.__wavlyNativeMediaCommand('\(command)');",
                    completionHandler: nil
                )
            }
        }

        func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
            if message.name == "wavlyOpenExternal", let raw = message.body as? String, let target = URL(string: raw) {
                if target.scheme == "https" || target.scheme == "http" {
                    DispatchQueue.main.async {
                        UIApplication.shared.open(target)
                    }
                }
                return
            }

            if message.name == "wavlyPlayerState", let dict = message.body as? [String: Any] {
                updateNowPlaying(dict)
            }
        }

        private func updateNowPlaying(_ state: [String: Any]) {
            let hasTrack = (state["hasTrack"] as? Bool) ?? false
            guard hasTrack else {
                MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
                return
            }

            let title = (state["title"] as? String) ?? "Wavly"
            let artist = (state["artist"] as? String) ?? ""
            let playing = (state["playing"] as? Bool) ?? false
            let duration = (state["durationSec"] as? Double) ?? 0
            let artworkURL = state["artworkUrl"] as? String

            var info = MPNowPlayingInfoCenter.default().nowPlayingInfo ?? [:]
            info[MPMediaItemPropertyTitle] = title
            info[MPMediaItemPropertyArtist] = artist
            if duration > 0 {
                info[MPMediaItemPropertyPlaybackDuration] = duration
            }
            info[MPNowPlayingInfoPropertyPlaybackRate] = playing ? 1.0 : 0.0
            if let cachedArtwork = cachedArtwork, artworkURL == lastArtworkURL {
                info[MPMediaItemPropertyArtwork] = cachedArtwork
            }
            MPNowPlayingInfoCenter.default().nowPlayingInfo = info

            if let artworkURL = artworkURL, !artworkURL.isEmpty, artworkURL != lastArtworkURL, let url = URL(string: artworkURL) {
                lastArtworkURL = artworkURL
                URLSession.shared.dataTask(with: url) { [weak self] data, _, _ in
                    guard let self = self, let data = data, let image = UIImage(data: data) else { return }
                    let artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
                    DispatchQueue.main.async {
                        guard self.lastArtworkURL == artworkURL else { return }
                        self.cachedArtwork = artwork
                        var current = MPNowPlayingInfoCenter.default().nowPlayingInfo ?? [:]
                        current[MPMediaItemPropertyArtwork] = artwork
                        MPNowPlayingInfoCenter.default().nowPlayingInfo = current
                    }
                }.resume()
            }
        }

        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
        ) {
            guard let url = navigationAction.request.url else {
                decisionHandler(.allow)
                return
            }
            if url.host == "127.0.0.1" || url.host == "localhost" || url.scheme == "about" || url.scheme == "blob" {
                decisionHandler(.allow)
                return
            }
            if navigationAction.navigationType == .linkActivated, (url.scheme == "https" || url.scheme == "http") {
                UIApplication.shared.open(url)
                decisionHandler(.cancel)
                return
            }
            decisionHandler(.allow)
        }

        func webView(
            _ webView: WKWebView,
            createWebViewWith configuration: WKWebViewConfiguration,
            for navigationAction: WKNavigationAction,
            windowFeatures: WKWindowFeatures
        ) -> WKWebView? {
            if let url = navigationAction.request.url, (url.scheme == "https" || url.scheme == "http") {
                UIApplication.shared.open(url)
            }
            return nil
        }
    }
}
