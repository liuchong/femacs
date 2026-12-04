import AppKit
import Observation
import SwiftUI
import WebKit

@Observable
@MainActor
final class WorkspaceChromeStore {
    var title: String = "FEmacs"
    var echoText: String = ""
    var isDirty: Bool = false
    var alpha: CGFloat = 1.0
    var isDarkMode: Bool = true
    var showGlassEcho: Bool = false
    var lastFrameMs: Double = 0.0
    var glyphCount: Int = 0
    var isMetal4Active: Bool = true
    var webURL: URL?
    var webVisible: Bool = false

    func applySnapshot(title: String?, echo: String?, dirty: Bool, alpha: Float, dark: Bool) {
        if let title, !title.isEmpty {
            self.title = title
        }
        if let echo {
            self.echoText = echo
            self.showGlassEcho = !echo.isEmpty
        }
        self.isDirty = dirty
        if alpha.isFinite && alpha > 0 {
            self.alpha = CGFloat(alpha)
        }
        self.isDarkMode = dark
    }

    func updateTelemetry(frameMs: Double, glyphs: Int) {
        self.lastFrameMs = frameMs
        self.glyphCount = glyphs
        self.isMetal4Active = true
    }
}

struct LiquidGlassChromeOverlay: View {
    let store: WorkspaceChromeStore

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            Color.clear
            VStack {
                Spacer()
                if store.showGlassEcho && !store.echoText.isEmpty {
                    GlassEffectContainer {
                        HStack(spacing: 8) {
                            Text(store.echoText)
                                .font(.system(.callout, design: .monospaced))
                                .lineLimit(1)
                                .truncationMode(.tail)
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 7)
                        .glassEffect(.regular, in: Capsule())
                    }
                    .padding(.bottom, 14)
                    .padding(.horizontal, 18)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            if store.isMetal4Active {
                GlassEffectContainer {
                    HStack(spacing: 6) {
                        Circle()
                            .fill(store.isDirty ? Color.orange : Color.green)
                            .frame(width: 6, height: 6)
                        Text(String(format: "Metal 4 · %.1fms", max(0.1, store.lastFrameMs)))
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .glassEffect(.regular, in: Capsule())
                }
                .padding(.trailing, 24)
                .padding(.bottom, 42)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .allowsHitTesting(false)
    }
}

struct WebSurfaceView: View {
    let url: URL?

    var body: some View {
        WebSurfaceRepresentable(url: url)
    }
}

private struct WebSurfaceRepresentable: NSViewRepresentable {
    let url: URL?

    func makeNSView(context: Context) -> WKWebView {
        let cfg = WKWebViewConfiguration()
        let view = WKWebView(frame: .zero, configuration: cfg)
        if let url {
            view.load(URLRequest(url: url))
        }
        return view
    }

    func updateNSView(_ nsView: WKWebView, context: Context) {
        if let url, nsView.url != url {
            nsView.load(URLRequest(url: url))
        }
    }
}
