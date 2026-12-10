import AppKit
import CoreGraphics
import Foundation
import Metal
import QuartzCore
import SwiftUI

@_silgen_name("femacs_render_begin_frame")
private func abi_begin_frame(
    _ frameId: UInt64,
    _ viewportWPx: UInt32,
    _ viewportHPx: UInt32,
    _ scaleFactor: Float,
    _ edrHeadroom: Float,
    _ colorSpace: UInt32
)

@_silgen_name("femacs_render_commit_frame")
private func abi_commit_frame(_ frameId: UInt64) -> UInt64

@_silgen_name("femacs_render_destroy_frame")
private func abi_destroy_frame(_ frameId: UInt64)

@_silgen_name("femacs_render_get_frame_stats")
private func abi_get_frame_stats(_ frameId: UInt64, _ outStats: UnsafeMutableRawPointer?) -> Bool

@_silgen_name("femacs_render_ime_cursor_rect")
private func abi_get_ime_cursor_rect(_ frameId: UInt64, _ outRect: UnsafeMutableRawPointer?) -> Bool

private struct DiagFrameTimingStats {
    var sample_count: UInt64 = 0
    var last_cpu_ns: UInt64 = 0
    var last_gpu_ns: UInt64 = 0
    var p50_ns: UInt64 = 0
    var p95_ns: UInt64 = 0
    var p99_ns: UInt64 = 0
    var max_ns: UInt64 = 0
}

private struct DiagImeCandidateRect {
    var x: Float = 0
    var y: Float = 0
    var w: Float = 0
    var h: Float = 0
    var valid: UInt32 = 0
    var pad: UInt32 = 0
}

@MainActor
private final class PassthroughHostingView<Content: View>: NSHostingView<Content> {
    override func hitTest(_ point: NSPoint) -> NSView? {
        nil
    }
}

@MainActor
final class FemacsMetalSurfaceHost: NSObject {
    let frameId: UInt64
    weak var ownerView: NSView?
    let metalLayer = CAMetalLayer()
    let chromeStore = WorkspaceChromeStore()
    private var renderer: Metal4Renderer?
    private var displayLink: CADisplayLink?
    private var chromeHostingView: PassthroughHostingView<LiquidGlassChromeOverlay>?
    private var liveResize = false
    private var liveResizeSeen = false
    private var presentsWithTransactionUsed = false
    private let diagPath: String? = ProcessInfo.processInfo.environment["FEMACS_METAL_DIAG_PATH"]

    init?(frameId: UInt64, ownerView: NSView) {
        guard let renderer = Metal4Renderer() else {
            return nil
        }
        self.frameId = frameId
        self.ownerView = ownerView
        self.renderer = renderer
        super.init()

        ownerView.wantsLayer = true
        metalLayer.device = renderer.device
        metalLayer.pixelFormat = .rgba16Float
        metalLayer.colorspace = CGColorSpace(name: CGColorSpace.extendedLinearDisplayP3)
        metalLayer.wantsExtendedDynamicRangeContent = true
        metalLayer.framebufferOnly = true
        metalLayer.isOpaque = true
        metalLayer.presentsWithTransaction = false
        metalLayer.zPosition = -10
        metalLayer.contentsGravity = .topLeft
        metalLayer.autoresizingMask = [.layerWidthSizable, .layerHeightSizable]
        metalLayer.actions = [
            "bounds": NSNull(),
            "position": NSNull(),
            "frame": NSNull(),
            "contentsScale": NSNull(),
        ]

        let sub = ownerView.bounds
        let scale = ownerView.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0
        metalLayer.frame = sub
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: max(1, sub.width * scale), height: max(1, sub.height * scale))

        if let hostLayer = ownerView.layer {
            hostLayer.addSublayer(metalLayer)
        } else {
            ownerView.layer = metalLayer
        }

        let overlay = PassthroughHostingView(rootView: LiquidGlassChromeOverlay(store: chromeStore))
        overlay.translatesAutoresizingMaskIntoConstraints = false
        overlay.wantsLayer = true
        overlay.layer?.backgroundColor = NSColor.clear.cgColor
        ownerView.addSubview(overlay, positioned: .above, relativeTo: nil)
        NSLayoutConstraint.activate([
            overlay.leadingAnchor.constraint(equalTo: ownerView.leadingAnchor),
            overlay.trailingAnchor.constraint(equalTo: ownerView.trailingAnchor),
            overlay.topAnchor.constraint(equalTo: ownerView.topAnchor),
            overlay.bottomAnchor.constraint(equalTo: ownerView.bottomAnchor),
        ])
        self.chromeHostingView = overlay

        let link = ownerView.displayLink(target: self, selector: #selector(displayLinkTick(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        self.displayLink = link
    }

    func teardown() {
        flushDiagnostics(force: true)
        displayLink?.invalidate()
        displayLink = nil
        chromeHostingView?.removeFromSuperview()
        chromeHostingView = nil
        metalLayer.removeFromSuperlayer()
        abi_destroy_frame(frameId)
    }

    deinit {
        abi_destroy_frame(frameId)
    }

    func updateGeometry() {
        guard let ownerView else { return }
        let bounds = ownerView.bounds
        let scale = ownerView.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        metalLayer.frame = bounds
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(
            width: max(1, (bounds.width * scale).rounded()),
            height: max(1, (bounds.height * scale).rounded())
        )
        CATransaction.commit()
        renderer?.markNeedsComposite()
    }

    func setLiveResize(_ active: Bool) {
        liveResize = active
        if active {
            liveResizeSeen = true
            presentsWithTransactionUsed = true
        }
        metalLayer.presentsWithTransaction = active
        if active {
            presentNow()
        }
    }

    func presentNow() {
        guard let ownerView else { return }
        updateGeometryIfNeeded(view: ownerView)
        let scale = ownerView.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0
        let headroom = ownerView.window?.screen?.maximumExtendedDynamicRangeColorComponentValue ?? 1.0
        renderer?.renderIfNeeded(
            frameId: frameId,
            layer: metalLayer,
            scaleFactor: scale,
            edrHeadroom: headroom,
            chromeStore: chromeStore
        )
        if let bg = renderer?.lastClearCGColor, ownerView.layer?.backgroundColor != bg {
            ownerView.layer?.backgroundColor = bg
        }
        if let count = renderer?.presentedFrameCount, count == 1 || count % 10 == 0 {
            flushDiagnostics(force: false)
        }
    }

    private func flushDiagnostics(force: Bool) {
        guard let path = diagPath, !path.isEmpty, let renderer else { return }
        var stats = DiagFrameTimingStats()
        _ = withUnsafeMutablePointer(to: &stats) { abi_get_frame_stats(frameId, $0) }
        var ime = DiagImeCandidateRect()
        _ = withUnsafeMutablePointer(to: &ime) { abi_get_ime_cursor_rect(frameId, $0) }
        let headroom = ownerView?.window?.screen?.maximumExtendedDynamicRangeColorComponentValue ?? 1.0
        let scale = ownerView?.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0
        let obj: [String: Any] = [
            "frame_id": frameId,
            "renderer": renderer.backendName,
            "shader_mode": renderer.shaderMode,
            "pixel_format": "rgba16Float",
            "colorspace": "extendedLinearDisplayP3",
            "scale_factor": scale,
            "edr_headroom": headroom,
            "preferred_fps": 120,
            "liquid_glass_active": chromeHostingView != nil,
            "title": chromeStore.title,
            "echo": chromeStore.echoText,
            "is_dark_mode": chromeStore.isDarkMode,
            "live_resize_seen": liveResizeSeen,
            "presents_with_transaction_used": presentsWithTransactionUsed,
            "presented_frame_count": renderer.presentedFrameCount,
            "atlas_cached_glyphs": CoreTextAtlasEngine.shared.cachedGlyphCount,
            "atlas_evictions": CoreTextAtlasEngine.shared.evictionCount,
            "sample_count": stats.sample_count,
            "last_cpu_ns": stats.last_cpu_ns,
            "last_gpu_ns": stats.last_gpu_ns,
            "p50_ns": stats.p50_ns,
            "p95_ns": stats.p95_ns,
            "p99_ns": stats.p99_ns,
            "max_ns": stats.max_ns,
            "ime_valid": ime.valid != 0,
            "ime_rect": [ime.x, ime.y, ime.w, ime.h],
            "forced": force,
        ]
        if let data = try? JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]) {
            try? data.write(to: URL(fileURLWithPath: path), options: .atomic)
        }
    }

    private func updateGeometryIfNeeded(view: NSView) {
        let scale = view.window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2.0
        let targetW = max(1, (view.bounds.width * scale).rounded())
        let targetH = max(1, (view.bounds.height * scale).rounded())
        if metalLayer.drawableSize.width != targetW || metalLayer.drawableSize.height != targetH {
            updateGeometry()
        }
    }

    @objc private func displayLinkTick(_ sender: CADisplayLink) {
        presentNow()
    }
}

@MainActor
private enum MetalHostRegistry {
    static var hosts: [UInt64: FemacsMetalSurfaceHost] = [:]
}

@_cdecl("femacs_metal_attach_view")
public func femacs_metal_attach_view(_ frameId: UInt64, _ viewPtr: UnsafeMutableRawPointer?) {
    guard let viewPtr else { return }
    let viewAddr = UInt(bitPattern: viewPtr)
    MainActor.assumeIsolated {
        guard let ptr = UnsafeMutableRawPointer(bitPattern: viewAddr) else { return }
        let view = Unmanaged<NSView>.fromOpaque(ptr).takeUnretainedValue()
        if let existing = MetalHostRegistry.hosts[frameId], existing.ownerView === view {
            existing.updateGeometry()
            return
        }
        if let host = FemacsMetalSurfaceHost(frameId: frameId, ownerView: view) {
            MetalHostRegistry.hosts[frameId] = host
            host.presentNow()
        }
    }
}

@_cdecl("femacs_metal_detach_view")
public func femacs_metal_detach_view(_ frameId: UInt64) {
    MainActor.assumeIsolated {
        MetalHostRegistry.hosts.removeValue(forKey: frameId)?.teardown()
    }
}

@_cdecl("femacs_metal_update_backing_size")
public func femacs_metal_update_backing_size(_ frameId: UInt64) {
    MainActor.assumeIsolated {
        MetalHostRegistry.hosts[frameId]?.updateGeometry()
    }
}

@_cdecl("femacs_metal_set_live_resize")
public func femacs_metal_set_live_resize(_ frameId: UInt64, _ active: Bool) {
    MainActor.assumeIsolated {
        MetalHostRegistry.hosts[frameId]?.setLiveResize(active)
    }
}

@_cdecl("femacs_metal_request_present")
public func femacs_metal_request_present(_ frameId: UInt64) {
    MainActor.assumeIsolated {
        MetalHostRegistry.hosts[frameId]?.presentNow()
    }
}

@_cdecl("femacs_metal_register_font")
public func femacs_metal_register_font(_ ctFontPtr: UnsafeRawPointer?) -> UInt64 {
    let fontAddr = UInt(bitPattern: ctFontPtr)
    return MainActor.assumeIsolated {
        CoreTextAtlasEngine.shared.registerFont(UnsafeRawPointer(bitPattern: fontAddr))
    }
}

@_cdecl("femacs_metal_register_image")
public func femacs_metal_register_image(_ nsImagePtr: UnsafeRawPointer?) -> UInt64 {
    let imageAddr = UInt(bitPattern: nsImagePtr)
    return MainActor.assumeIsolated {
        CoreTextAtlasEngine.shared.registerImage(UnsafeRawPointer(bitPattern: imageAddr))
    }
}

@_cdecl("femacs_metal_unregister_image")
public func femacs_metal_unregister_image(_ resourceId: UInt64) {
    MainActor.assumeIsolated {
        CoreTextAtlasEngine.shared.unregisterImage(resourceId)
    }
}

@_cdecl("femacs_metal_register_fringe")
public func femacs_metal_register_fringe(
    _ which: Int32,
    _ bits: UnsafePointer<UInt16>?,
    _ height: Int32,
    _ width: Int32
) {
    let bitsAddr = UInt(bitPattern: bits)
    MainActor.assumeIsolated {
        CoreTextAtlasEngine.shared.registerFringe(
            which: which,
            bits: UnsafePointer<UInt16>(bitPattern: bitsAddr),
            height: height,
            width: width
        )
    }
}

public struct FemacsMetalRepresentable: NSViewRepresentable {
    public let frameId: UInt64
    public let makeView: () -> NSView

    public init(frameId: UInt64, makeView: @escaping () -> NSView) {
        self.frameId = frameId
        self.makeView = makeView
    }

    public func makeNSView(context: Context) -> NSView {
        let view = makeView()
        let ptr = Unmanaged.passUnretained(view).toOpaque()
        femacs_metal_attach_view(frameId, ptr)
        return view
    }

    public func updateNSView(_ nsView: NSView, context: Context) {
        femacs_metal_update_backing_size(frameId)
    }
}
