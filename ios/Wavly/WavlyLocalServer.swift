import Foundation
import Network

/// Lightweight embedded localhost HTTP server & direct streaming proxy for Wavly iOS.
///
/// Serves the bundled `web-dist` SPA from a stable loopback origin (`http://127.0.0.1:48219`)
/// so IndexedDB offline downloads, Liked Songs, and playlists persist permanently across launches,
/// and handles `/__wavly_proxy?url=...` natively via URLSession with full Range support.
final class WavlyLocalServer: ObservableObject {
    static let shared = WavlyLocalServer()

    @Published private(set) var baseURL: URL?

    private var listener: NWListener?
    private let queue = DispatchQueue(label: "com.wavly.music.ios.server", qos: .userInitiated)
    private let webDistURL: URL?
    private let urlSession: URLSession

    private static let chromeUA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36"

    private static let allowedExactHosts: Set<String> = [
        "music.youtube.com",
        "www.youtube.com",
        "youtube.com",
        "jnn-pa.googleapis.com",
        "translate.googleapis.com",
        "open.spotify.com",
        "api-partner.spotify.com",
        "music.apple.com",
        "api.deezer.com",
        "www.deezer.com",
        "deezer.com",
        "soundcloud.com",
        "api.listenbrainz.org",
        "www.last.fm",
        "ws.audioscrobbler.com",
        "lrclib.net",
        "wavly.kyverse.my.id",
        "wavly-web.vercel.app",
    ]

    private static let mimeTypes: [String: String] = [
        "html": "text/html; charset=utf-8",
        "js": "application/javascript; charset=utf-8",
        "mjs": "application/javascript; charset=utf-8",
        "css": "text/css; charset=utf-8",
        "svg": "image/svg+xml",
        "png": "image/png",
        "jpg": "image/jpeg",
        "jpeg": "image/jpeg",
        "webp": "image/webp",
        "ico": "image/x-icon",
        "json": "application/json; charset=utf-8",
        "woff2": "font/woff2",
        "wasm": "application/wasm",
        "webmanifest": "application/manifest+json",
    ]

    private static let hopByHopHeaders: Set<String> = [
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailers",
        "transfer-encoding",
        "upgrade",
        "set-cookie",
        "content-encoding",
        "content-length",
    ]

    private init() {
        self.webDistURL = Bundle.main.resourceURL?.appendingPathComponent("web-dist", isDirectory: true)
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 30
        config.timeoutIntervalForResource = 120
        config.httpMaximumConnectionsPerHost = 8
        self.urlSession = URLSession(configuration: config)
    }

    func start() {
        queue.async { [weak self] in
            guard let self = self else { return }
            if self.listener != nil { return }
            self.startListening(preferredPorts: [48219, 48220, 0])
        }
    }

    func ensureRunning() {
        queue.async { [weak self] in
            guard let self = self else { return }
            if let existing = self.listener {
                switch existing.state {
                case .ready, .setup, .waiting:
                    return
                default:
                    existing.cancel()
                    self.listener = nil
                }
            }
            self.startListening(preferredPorts: [48219, 48220, 0])
        }
    }

    private func startListening(preferredPorts: [UInt16]) {
        guard let portNum = preferredPorts.first else { return }
        let remaining = Array(preferredPorts.dropFirst())

        let params = NWParameters.tcp
        params.allowLocalEndpointReuse = true
        params.requiredLocalEndpoint = NWEndpoint.hostPort(
            host: NWEndpoint.Host("127.0.0.1"),
            port: portNum == 0 ? .any : (NWEndpoint.Port(rawValue: portNum) ?? .any)
        )

        do {
            let newListener = try NWListener(using: params)
            newListener.stateUpdateHandler = { [weak self] state in
                guard let self = self else { return }
                switch state {
                case .ready:
                    if let actualPort = newListener.port?.rawValue {
                        let url = URL(string: "http://127.0.0.1:\(actualPort)/home")
                        DispatchQueue.main.async {
                            self.baseURL = url
                        }
                    }
                case .failed:
                    newListener.cancel()
                    self.listener = nil
                    if !remaining.isEmpty {
                        self.startListening(preferredPorts: remaining)
                    }
                default:
                    break
                }
            }
            newListener.newConnectionHandler = { [weak self] connection in
                self?.handleConnection(connection)
            }
            self.listener = newListener
            newListener.start(queue: queue)
        } catch {
            if !remaining.isEmpty {
                startListening(preferredPorts: remaining)
            }
        }
    }

    private func handleConnection(_ connection: NWConnection) {
        connection.start(queue: queue)
        readRequest(connection: connection, buffer: Data())
    }

    private func readRequest(connection: NWConnection, buffer: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [weak self] content, _, isComplete, error in
            guard let self = self else {
                connection.cancel()
                return
            }
            var nextBuffer = buffer
            if let content = content, !content.isEmpty {
                nextBuffer.append(content)
            }

            let separator = Data("\r\n\r\n".utf8)
            if let headerRange = nextBuffer.range(of: separator) {
                let headerData = nextBuffer.subdata(in: 0..<headerRange.lowerBound)
                let bodyStart = headerRange.upperBound
                if let parsed = self.parseRequestHead(headerData) {
                    let expectedLen = parsed.contentLength
                    let currentBodyLen = nextBuffer.count - bodyStart
                    if currentBodyLen >= expectedLen || isComplete || error != nil {
                        let bodyData: Data? = expectedLen > 0
                            ? nextBuffer.subdata(in: bodyStart..<min(nextBuffer.count, bodyStart + expectedLen))
                            : nil
                        self.dispatchRequest(
                            method: parsed.method,
                            rawTarget: parsed.target,
                            headers: parsed.headers,
                            body: bodyData,
                            connection: connection
                        )
                        return
                    }
                } else {
                    self.sendResponse(connection: connection, status: 400, headers: ["Content-Type": "text/plain"], body: Data("Bad Request".utf8))
                    return
                }
            }

            if isComplete || error != nil || nextBuffer.count > 16 * 1024 * 1024 {
                connection.cancel()
                return
            }
            self.readRequest(connection: connection, buffer: nextBuffer)
        }
    }

    private struct ParsedHead {
        let method: String
        let target: String
        let headers: [String: String]
        let contentLength: Int
    }

    private func parseRequestHead(_ data: Data) -> ParsedHead? {
        guard let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1) else {
            return nil
        }
        let lines = text.components(separatedBy: "\r\n")
        guard let requestLine = lines.first else { return nil }
        let parts = requestLine.split(separator: " ", maxSplits: 2)
        guard parts.count >= 2 else { return nil }
        let method = String(parts[0]).uppercased()
        let target = String(parts[1])

        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            if let colon = line.firstIndex(of: ":") {
                let key = line[..<colon].trimmingCharacters(in: .whitespaces).lowercased()
                let value = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
                if !key.isEmpty {
                    headers[key] = value
                }
            }
        }
        let contentLength = Int(headers["content-length"] ?? "0") ?? 0
        return ParsedHead(method: method, target: target, headers: headers, contentLength: max(0, contentLength))
    }

    private func dispatchRequest(
        method: String,
        rawTarget: String,
        headers: [String: String],
        body: Data?,
        connection: NWConnection
    ) {
        if rawTarget.hasPrefix("/__wavly_proxy") {
            handleProxy(method: method, rawTarget: rawTarget, headers: headers, body: body, connection: connection)
            return
        }
        serveStatic(method: method, rawTarget: rawTarget, connection: connection)
    }

    private func isAllowedHost(_ host: String) -> Bool {
        let lower = host.lowercased()
        if Self.allowedExactHosts.contains(lower) { return true }
        if lower == "googlevideo.com" || lower.hasSuffix(".googlevideo.com") { return true }
        return false
    }

    private func handleProxy(
        method: String,
        rawTarget: String,
        headers: [String: String],
        body: Data?,
        connection: NWConnection
    ) {
        if method == "OPTIONS" {
            sendResponse(
                connection: connection,
                status: 204,
                headers: [
                    "Access-Control-Allow-Origin": "*",
                    "Access-Control-Allow-Methods": "GET, POST, HEAD, OPTIONS",
                    "Access-Control-Allow-Headers": "*",
                ],
                body: Data()
            )
            return
        }

        let pathOnly = rawTarget.split(separator: "?", maxSplits: 1).first.map(String.init) ?? rawTarget
        if pathOnly == "/__wavly_proxy/health" {
            sendResponse(
                connection: connection,
                status: 200,
                headers: [
                    "Content-Type": "application/json",
                    "Cache-Control": "no-store",
                    "Access-Control-Allow-Origin": "*",
                ],
                body: Data("{\"ok\":true,\"mode\":\"direct-proxy\"}".utf8)
            )
            return
        }

        guard let components = URLComponents(string: "http://127.0.0.1" + rawTarget),
              let rawDest = components.queryItems?.first(where: { $0.name == "url" })?.value,
              let destURL = URL(string: rawDest),
              let scheme = destURL.scheme?.lowercased(),
              (scheme == "https" || scheme == "http"),
              let host = destURL.host,
              isAllowedHost(host)
        else {
            sendResponse(
                connection: connection,
                status: 403,
                headers: ["Content-Type": "text/plain", "Access-Control-Allow-Origin": "*"],
                body: Data("Forbidden proxy target".utf8)
            )
            return
        }

        var upstreamReq = URLRequest(url: destURL)
        upstreamReq.httpMethod = method
        if method != "GET" && method != "HEAD" {
            upstreamReq.httpBody = body
        }

        let forwarded = ["range", "accept", "accept-language", "content-type", "x-goog-api-key", "x-user-agent", "authorization", "app-platform"]
        for key in forwarded {
            if let val = headers[key], !val.isEmpty {
                upstreamReq.setValue(val, forHTTPHeaderField: key)
            }
        }
        upstreamReq.setValue(Self.chromeUA, forHTTPHeaderField: "User-Agent")

        let lowerHost = host.lowercased()
        if lowerHost == "music.youtube.com" {
            upstreamReq.setValue("https://music.youtube.com", forHTTPHeaderField: "Origin")
            upstreamReq.setValue("https://music.youtube.com/", forHTTPHeaderField: "Referer")
            upstreamReq.setValue("https://music.youtube.com", forHTTPHeaderField: "X-Origin")
        } else if lowerHost == "www.youtube.com" || lowerHost == "youtube.com" || lowerHost == "jnn-pa.googleapis.com" {
            upstreamReq.setValue("https://www.youtube.com", forHTTPHeaderField: "Origin")
            upstreamReq.setValue("https://www.youtube.com/", forHTTPHeaderField: "Referer")
            upstreamReq.setValue("https://www.youtube.com", forHTTPHeaderField: "X-Origin")
        } else if lowerHost == "googlevideo.com" || lowerHost.hasSuffix(".googlevideo.com") {
            let queryItems = URLComponents(url: destURL, resolvingAgainstBaseURL: false)?.queryItems
            let isVisionOS = queryItems?.first(where: { $0.name == "c" })?.value == "VISIONOS"
            if !isVisionOS {
                upstreamReq.setValue("https://www.youtube.com", forHTTPHeaderField: "Origin")
                upstreamReq.setValue("https://www.youtube.com/", forHTTPHeaderField: "Referer")
            }
        }

        let task = urlSession.dataTask(with: upstreamReq) { [weak self] data, response, error in
            guard let self = self else {
                connection.cancel()
                return
            }
            if let error = error {
                self.sendResponse(
                    connection: connection,
                    status: 502,
                    headers: ["Content-Type": "text/plain", "Access-Control-Allow-Origin": "*"],
                    body: Data("Proxy error: \(error.localizedDescription)".utf8)
                )
                return
            }
            guard let httpRes = response as? HTTPURLResponse else {
                self.sendResponse(
                    connection: connection,
                    status: 502,
                    headers: ["Content-Type": "text/plain", "Access-Control-Allow-Origin": "*"],
                    body: Data("Invalid upstream response".utf8)
                )
                return
            }

            var outHeaders: [String: String] = [
                "Access-Control-Allow-Origin": "*",
                "Access-Control-Expose-Headers": "*",
            ]
            for (rawKey, rawVal) in httpRes.allHeaderFields {
                let key = String(describing: rawKey)
                let lower = key.lowercased()
                if Self.hopByHopHeaders.contains(lower) { continue }
                if lower.hasPrefix("access-control-") { continue }
                outHeaders[key] = String(describing: rawVal)
            }
            let payload = (method == "HEAD") ? Data() : (data ?? Data())
            self.sendResponse(connection: connection, status: httpRes.statusCode, headers: outHeaders, body: payload)
        }
        task.resume()
    }

    private func serveStatic(method: String, rawTarget: String, connection: NWConnection) {
        guard let root = webDistURL else {
            sendResponse(connection: connection, status: 500, headers: ["Content-Type": "text/plain"], body: Data("Missing bundled web-dist".utf8))
            return
        }

        let pathOnly = rawTarget.split(separator: "?", maxSplits: 1).first.map(String.init) ?? "/"
        let decoded = pathOnly.removingPercentEncoding ?? pathOnly
        let trimmed = decoded.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let candidate = trimmed.isEmpty
            ? root.appendingPathComponent("index.html")
            : root.appendingPathComponent(trimmed).standardizedFileURL

        let rootPath = root.standardizedFileURL.path
        var finalURL = candidate
        var isDir: ObjCBool = false
        let exists = FileManager.default.fileExists(atPath: finalURL.path, isDirectory: &isDir)
        if !finalURL.path.hasPrefix(rootPath) || !exists || isDir.boolValue {
            finalURL = root.appendingPathComponent("index.html")
        }

        guard let fileData = try? Data(contentsOf: finalURL) else {
            sendResponse(connection: connection, status: 404, headers: ["Content-Type": "text/plain"], body: Data("Not Found".utf8))
            return
        }

        let ext = finalURL.pathExtension.lowercased()
        let contentType = Self.mimeTypes[ext] ?? "application/octet-stream"
        var headers: [String: String] = [
            "Content-Type": contentType,
            "Cache-Control": ext == "html" ? "no-cache" : "public, max-age=86400",
        ]
        if ext == "wasm" {
            headers["Cross-Origin-Resource-Policy"] = "same-origin"
        }
        let body = (method == "HEAD") ? Data() : fileData
        sendResponse(connection: connection, status: 200, headers: headers, body: body)
    }

    private func sendResponse(connection: NWConnection, status: Int, headers: [String: String], body: Data) {
        let reason = HTTPURLResponse.localizedString(forStatusCode: status)
        var head = "HTTP/1.1 \(status) \(reason)\r\n"
        for (k, v) in headers {
            head += "\(k): \(v)\r\n"
        }
        head += "Content-Length: \(body.count)\r\n"
        head += "Connection: close\r\n\r\n"

        var packet = Data(head.utf8)
        packet.append(body)

        connection.send(content: packet, completion: .contentProcessed { _ in
            connection.cancel()
        })
    }
}
