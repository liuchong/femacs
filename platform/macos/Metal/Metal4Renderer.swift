import AppKit
import Foundation
import Metal
import QuartzCore

@_silgen_name("femacs_render_drain_next_snapshot")
private func abi_drain_next_snapshot(_ frameId: UInt64) -> UnsafeRawPointer?

@_silgen_name("femacs_render_snapshot_release")
private func abi_snapshot_release(_ view: UnsafeRawPointer?)

@_silgen_name("femacs_render_record_frame_timing")
private func abi_record_frame_timing(_ frameId: UInt64, _ cpuNs: UInt64, _ gpuNs: UInt64)

private struct ViewportUniformsGPU {
    var viewportPt: SIMD2<Float>
    var viewportPx: SIMD2<Float>
    var scaleFactor: Float
    var edrHeadroom: Float
    var pad0: Float = 0
    var pad1: Float = 0
}

private struct QuadPrimitiveMirror {
    var rgba: SIMD4<Float>
    var x: Float
    var y: Float
    var w: Float
    var h: Float
    var clip_x: Float
    var clip_y: Float
    var clip_w: Float
    var clip_h: Float
    var corner_radius: Float
    var p0: Float
    var p1: Float
    var p2: Float
    var resource_id: UInt64
    var kind: UInt32
    var flags: UInt32
}

private struct GlyphDrawInstanceMirror {
    var dst_rect_px: SIMD4<Float>
    var uv_rect: SIMD4<Float>
    var rgba: SIMD4<Float>
    var atlas_kind: UInt32
    var flags: UInt32
    var pad: SIMD2<Float> = .zero
}

private struct SliceRefMirror {
    var ptr: UnsafeRawPointer?
    var len: UInt32
    var pad: UInt32
}

private struct FrameHeaderMirror {
    var frame_id: UInt64
    var generation: UInt64
    var viewport_w_px: UInt32
    var viewport_h_px: UInt32
    var scale_factor: Float
    var edr_headroom: Float
    var color_space: UInt32
    var clear_full: UInt32
    var background_rgba: (Float, Float, Float, Float)
}

private struct ScrollOpMirror {
    var src_x: Float
    var src_y: Float
    var w: Float
    var h: Float
    var dst_x: Float
    var dst_y: Float
}

private struct GlyphInstanceMirror {
    var glyph_id: UInt32
    var flags: UInt32
    var pos_x: Float
    var pos_y: Float
    var advance_x: Float
    var subpixel_bin: UInt32
}

private struct GlyphRunMirror {
    var font_handle: UInt64
    var font_size_px: Float
    var scale_factor: Float
    var rgba: (Float, Float, Float, Float)
    var clip_x: Float
    var clip_y: Float
    var clip_w: Float
    var clip_h: Float
    var flags: UInt32
    var glyph_offset: UInt32
    var glyph_count: UInt32
    var pad: UInt32
}

private struct ChromeStateMirror {
    var title_ptr: UnsafePointer<UInt8>?
    var title_len: UInt32
    var pad0: UInt32
    var echo_ptr: UnsafePointer<UInt8>?
    var echo_len: UInt32
    var dirty: UInt32
    var alpha: Float
    var dark_mode: UInt32
    var tab_count: UInt32
    var pad1: UInt32
}

private struct ImeCandidateRectMirror {
    var x: Float
    var y: Float
    var w: Float
    var h: Float
    var valid: UInt32
    var pad: UInt32
}

private struct RenderCommandMirror {
    var kind: UInt32
    var index: UInt32
}

private struct RenderFrameSnapshotMirror {
    var arena_handle: UnsafeRawPointer?
    var header: FrameHeaderMirror
    var damages: SliceRefMirror
    var scrolls: SliceRefMirror
    var windows: SliceRefMirror
    var quads: SliceRefMirror
    var glyph_runs: SliceRefMirror
    var glyphs: SliceRefMirror
    var chrome: ChromeStateMirror
    var ime_cursor: ImeCandidateRectMirror
    var commands: SliceRefMirror
}

private struct Metal4Backend {
    let commandQueue: MTL4CommandQueue
    let commandBuffers: [MTL4CommandBuffer]
    let allocators: [MTL4CommandAllocator]
    let argTable: MTL4ArgumentTable
}

private struct Metal3Backend {
    let commandQueue: MTLCommandQueue
}

private enum RendererBackend {
    case metal4(Metal4Backend)
    case metal3(Metal3Backend)
}

@MainActor
final class Metal4Renderer {
    let device: MTLDevice
    let backendName: String
    private let backend: RendererBackend
    private var slotIndex = 0
    private let frameSemaphore = DispatchSemaphore(value: 3)
    private let residencySet: MTLResidencySet?
    private let syncEvent: MTLSharedEvent?
    private var nextEventValue: UInt64 = 1

    private var quadPipeline: MTLRenderPipelineState
    private var undercurlPipeline: MTLRenderPipelineState
    private var glyphMonoPipeline: MTLRenderPipelineState
    private var glyphColorPipeline: MTLRenderPipelineState
    private var compositePipeline: MTLRenderPipelineState

    private var backingTexture: MTLTexture?
    private var scrollScratchTexture: MTLTexture?
    private var backingSizePx = (w: 0, h: 0)
    private var backingInitialized = false
    private var clearColor = MTLClearColor(red: 1, green: 1, blue: 1, alpha: 1)
    private var hasExplicitClearColor = false
    private var needsComposite = true

    private var inFlightStagingBuffers: [[MTLBuffer]] = [[], [], []]
    private var retiredTextures: [[MTLTexture]] = [[], [], []]
    private(set) var shaderMode: String = "mtl4compiler-runtime"
    private(set) var presentedFrameCount: UInt64 = 0

    var lastClearCGColor: CGColor? {
        guard hasExplicitClearColor,
              let cs = CGColorSpace(name: CGColorSpace.extendedLinearDisplayP3) else {
            return nil
        }
        return CGColor(
            colorSpace: cs,
            components: [
                CGFloat(clearColor.red),
                CGFloat(clearColor.green),
                CGFloat(clearColor.blue),
                CGFloat(clearColor.alpha),
            ]
        )
    }

    init?() {
        precondition(MemoryLayout<QuadPrimitiveMirror>.stride == 80)
        precondition(MemoryLayout<QuadPrimitiveMirror>.alignment == 16)
        precondition(MemoryLayout<GlyphRunMirror>.stride == 64)
        precondition(MemoryLayout<GlyphInstanceMirror>.stride == 24)
        precondition(MemoryLayout<ChromeStateMirror>.stride == 48)
        precondition(MemoryLayout<ImeCandidateRectMirror>.stride == 24)
        precondition(MemoryLayout<RenderCommandMirror>.stride == 8)
        precondition(MemoryLayout<RenderFrameSnapshotMirror>.stride == 248)

        guard let dev = MTLCreateSystemDefaultDevice() else {
            fputs("[femacs-metal] failed to create MTLDevice\n", stderr)
            return nil
        }

        if let built = Self.initMetal4(device: dev) {
            self.device = dev
            self.backendName = "metal4"
            self.backend = .metal4(built.backend)
            self.residencySet = built.residencySet
            self.syncEvent = built.syncEvent
            self.shaderMode = built.shaderMode
            self.quadPipeline = built.quad
            self.undercurlPipeline = built.undercurl
            self.glyphMonoPipeline = built.glyphMono
            self.glyphColorPipeline = built.glyphColor
            self.compositePipeline = built.composite
            CoreTextAtlasEngine.shared.configure(device: dev, residencySet: built.residencySet)
            return
        }

        if let built = Self.initMetal3(device: dev) {
            self.device = dev
            self.backendName = "metal3"
            self.backend = .metal3(built.backend)
            self.residencySet = nil
            self.syncEvent = nil
            self.shaderMode = built.shaderMode
            self.quadPipeline = built.quad
            self.undercurlPipeline = built.undercurl
            self.glyphMonoPipeline = built.glyphMono
            self.glyphColorPipeline = built.glyphColor
            self.compositePipeline = built.composite
            CoreTextAtlasEngine.shared.configure(device: dev, residencySet: nil)
            return
        }

        fputs("[femacs-metal] failed to initialize either Metal 4 or Metal 3 backend\n", stderr)
        return nil
    }

    private struct BuiltPipelines<B> {
        let backend: B
        let residencySet: MTLResidencySet?
        let syncEvent: MTLSharedEvent?
        let shaderMode: String
        let quad: MTLRenderPipelineState
        let undercurl: MTLRenderPipelineState
        let glyphMono: MTLRenderPipelineState
        let glyphColor: MTLRenderPipelineState
        let composite: MTLRenderPipelineState
    }

    private static func initMetal4(device dev: MTLDevice) -> BuiltPipelines<Metal4Backend>? {
        guard let queue = dev.makeMTL4CommandQueue(),
              let compiler = try? dev.makeCompiler(descriptor: MTL4CompilerDescriptor())
        else {
            return nil
        }

        var bufs: [MTL4CommandBuffer] = []
        var allocs: [MTL4CommandAllocator] = []
        for _ in 0..<3 {
            guard let cb = dev.makeCommandBuffer(),
                  let alloc = dev.makeCommandAllocator() else {
                fputs("[femacs-metal4] failed to create MTL4CommandBuffer / MTL4CommandAllocator\n", stderr)
                return nil
            }
            bufs.append(cb)
            allocs.append(alloc)
        }

        let argDesc = MTL4ArgumentTableDescriptor()
        argDesc.maxBufferBindCount = 4
        argDesc.maxTextureBindCount = 4
        argDesc.maxSamplerStateBindCount = 2
        guard let table = try? dev.makeArgumentTable(descriptor: argDesc) else {
            fputs("[femacs-metal4] failed to create MTL4ArgumentTable\n", stderr)
            return nil
        }

        let resDesc = MTLResidencySetDescriptor()
        let resSet = try? dev.makeResidencySet(descriptor: resDesc)
        if let resSet {
            queue.addResidencySet(resSet)
        }

        guard let (library, mode) = loadShaderLibraryMTL4(device: dev, compiler: compiler) else {
            fputs("[femacs-metal4] failed to load or compile FemacsShaders\n", stderr)
            return nil
        }

        func makePipe(vertex: String, fragment: String, blending: Bool) -> MTLRenderPipelineState? {
            let vDesc = MTL4LibraryFunctionDescriptor()
            vDesc.library = library
            vDesc.name = vertex
            let fDesc = MTL4LibraryFunctionDescriptor()
            fDesc.library = library
            fDesc.name = fragment

            let pDesc = MTL4RenderPipelineDescriptor()
            pDesc.vertexFunctionDescriptor = vDesc
            pDesc.fragmentFunctionDescriptor = fDesc
            guard let att = pDesc.colorAttachments[0] else {
                return nil
            }
            att.pixelFormat = .rgba16Float
            if blending {
                att.blendingState = .enabled
                att.sourceRGBBlendFactor = .sourceAlpha
                att.destinationRGBBlendFactor = .oneMinusSourceAlpha
                att.rgbBlendOperation = .add
                att.sourceAlphaBlendFactor = .one
                att.destinationAlphaBlendFactor = .oneMinusSourceAlpha
                att.alphaBlendOperation = .add
            } else {
                att.blendingState = .disabled
            }
            do {
                return try compiler.makeRenderPipelineState(descriptor: pDesc, compilerTaskOptions: nil)
            } catch {
                fputs("[femacs-metal4] makeRenderPipelineState(\(vertex)/\(fragment)) failed: \(error)\n", stderr)
                return nil
            }
        }

        guard let pQuad = makePipe(vertex: "quad_vertex", fragment: "quad_fragment", blending: true),
              let pCurl = makePipe(vertex: "quad_vertex", fragment: "undercurl_fragment", blending: true),
              let pGlyphM = makePipe(vertex: "glyph_vertex", fragment: "glyph_mono_fragment", blending: true),
              let pGlyphC = makePipe(vertex: "glyph_vertex", fragment: "glyph_color_fragment", blending: true),
              let pComp = makePipe(vertex: "composite_vertex", fragment: "composite_fragment", blending: false)
        else {
            return nil
        }

        let backend = Metal4Backend(
            commandQueue: queue,
            commandBuffers: bufs,
            allocators: allocs,
            argTable: table
        )
        return BuiltPipelines(
            backend: backend,
            residencySet: resSet,
            syncEvent: dev.makeSharedEvent(),
            shaderMode: mode,
            quad: pQuad,
            undercurl: pCurl,
            glyphMono: pGlyphM,
            glyphColor: pGlyphC,
            composite: pComp
        )
    }

    private static func initMetal3(device dev: MTLDevice) -> BuiltPipelines<Metal3Backend>? {
        guard let queue = dev.makeCommandQueue() else {
            fputs("[femacs-metal3] failed to create MTLCommandQueue\n", stderr)
            return nil
        }
        guard let (library, mode) = loadShaderLibraryMTL3(device: dev) else {
            fputs("[femacs-metal3] failed to load or compile FemacsShaders\n", stderr)
            return nil
        }

        func makePipe(vertex: String, fragment: String, blending: Bool) -> MTLRenderPipelineState? {
            guard let vFn = library.makeFunction(name: vertex),
                  let fFn = library.makeFunction(name: fragment) else {
                fputs("[femacs-metal3] missing shader function \(vertex) / \(fragment)\n", stderr)
                return nil
            }
            let pDesc = MTLRenderPipelineDescriptor()
            pDesc.vertexFunction = vFn
            pDesc.fragmentFunction = fFn
            guard let att = pDesc.colorAttachments[0] else {
                return nil
            }
            att.pixelFormat = .rgba16Float
            if blending {
                att.isBlendingEnabled = true
                att.sourceRGBBlendFactor = .sourceAlpha
                att.destinationRGBBlendFactor = .oneMinusSourceAlpha
                att.rgbBlendOperation = .add
                att.sourceAlphaBlendFactor = .one
                att.destinationAlphaBlendFactor = .oneMinusSourceAlpha
                att.alphaBlendOperation = .add
            } else {
                att.isBlendingEnabled = false
            }
            do {
                return try dev.makeRenderPipelineState(descriptor: pDesc)
            } catch {
                fputs("[femacs-metal3] makeRenderPipelineState(\(vertex)/\(fragment)) failed: \(error)\n", stderr)
                return nil
            }
        }

        guard let pQuad = makePipe(vertex: "quad_vertex", fragment: "quad_fragment", blending: true),
              let pCurl = makePipe(vertex: "quad_vertex", fragment: "undercurl_fragment", blending: true),
              let pGlyphM = makePipe(vertex: "glyph_vertex", fragment: "glyph_mono_fragment", blending: true),
              let pGlyphC = makePipe(vertex: "glyph_vertex", fragment: "glyph_color_fragment", blending: true),
              let pComp = makePipe(vertex: "composite_vertex", fragment: "composite_fragment", blending: false)
        else {
            return nil
        }

        return BuiltPipelines(
            backend: Metal3Backend(commandQueue: queue),
            residencySet: nil,
            syncEvent: nil,
            shaderMode: mode,
            quad: pQuad,
            undercurl: pCurl,
            glyphMono: pGlyphM,
            glyphColor: pGlyphC,
            composite: pComp
        )
    }

    private static func loadPrecompiledShaderLibrary(device: MTLDevice) -> MTLLibrary? {
        if let metallibURL = Bundle.main.url(forResource: "FemacsShaders", withExtension: "metallib"),
           let lib = try? device.makeLibrary(URL: metallibURL) {
            return lib
        }
        return nil
    }

    private static func loadShaderSource() -> String? {
        if let url = Bundle.main.url(forResource: "FemacsShaders", withExtension: "metal"),
           let txt = try? String(contentsOf: url, encoding: .utf8) {
            return txt
        }
        let repoFallback = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            .appendingPathComponent("platform/macos/Shaders/FemacsShaders.metal")
        if let txt = try? String(contentsOf: repoFallback, encoding: .utf8) {
            return txt
        }
        fputs("[femacs-metal] FemacsShaders.metal source not found in Bundle or cwd\n", stderr)
        return nil
    }

    private static func loadShaderLibraryMTL4(device: MTLDevice, compiler: MTL4Compiler) -> (MTLLibrary, String)? {
        if let lib = loadPrecompiledShaderLibrary(device: device) {
            return (lib, "metallib")
        }
        guard let sourceText = loadShaderSource() else { return nil }
        let desc = MTL4LibraryDescriptor()
        desc.name = "FemacsShaders"
        desc.source = sourceText
        desc.options = MTLCompileOptions()
        do {
            return (try compiler.makeLibrary(descriptor: desc), "mtl4compiler-runtime")
        } catch {
            fputs("[femacs-metal4] runtime Metal shader compilation failed: \(error)\n", stderr)
            return nil
        }
    }

    private static func loadShaderLibraryMTL3(device: MTLDevice) -> (MTLLibrary, String)? {
        if let lib = loadPrecompiledShaderLibrary(device: device) {
            return (lib, "metallib")
        }
        guard let sourceText = loadShaderSource() else { return nil }
        do {
            return (try device.makeLibrary(source: sourceText, options: MTLCompileOptions()), "metal3-runtime")
        } catch {
            fputs("[femacs-metal3] runtime Metal shader compilation failed: \(error)\n", stderr)
            return nil
        }
    }

    func markNeedsComposite() {
        needsComposite = true
    }

    private struct AllocatedBacking {
        let newBacking: MTLTexture
        let oldBacking: MTLTexture?
        let oldW: Int
        let oldH: Int
        let preserveOld: Bool
    }

    private func allocateBackingTexturesIfNeeded(
        widthPx: Int,
        heightPx: Int,
        slot: Int,
        preserveOld: Bool
    ) -> AllocatedBacking? {
        let w = max(1, widthPx)
        let h = max(1, heightPx)
        if backingTexture != nil && backingSizePx.w == w && backingSizePx.h == h {
            return nil
        }

        let oldBacking = backingTexture
        let oldScratch = scrollScratchTexture
        let oldW = backingSizePx.w
        let oldH = backingSizePx.h
        let shouldPreserve = preserveOld && backingInitialized && oldW > 0 && oldH > 0

        backingSizePx = (w, h)
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba16Float,
            width: w,
            height: h,
            mipmapped: false
        )
        desc.usage = [.renderTarget, .shaderRead]
        desc.storageMode = .private
        let newBacking = device.makeTexture(descriptor: desc)
        newBacking?.label = "FemacsRetainedBacking"
        let newScratch = device.makeTexture(descriptor: desc)
        newScratch?.label = "FemacsScrollScratch"
        backingTexture = newBacking
        scrollScratchTexture = newScratch

        if let oldBacking {
            retiredTextures[slot].append(oldBacking)
        }
        if let oldScratch {
            retiredTextures[slot].append(oldScratch)
        }
        if let b = newBacking {
            residencySet?.addAllocation(b)
        }
        if let s = newScratch {
            residencySet?.addAllocation(s)
        }
        residencySet?.commit()

        backingInitialized = true
        needsComposite = true

        guard let newBacking else { return nil }
        return AllocatedBacking(
            newBacking: newBacking,
            oldBacking: oldBacking,
            oldW: oldW,
            oldH: oldH,
            preserveOld: shouldPreserve
        )
    }

    private func ensureBackingTexturesMTL4(
        widthPx: Int,
        heightPx: Int,
        commandBuffer: MTL4CommandBuffer,
        slot: Int,
        preserveOld: Bool
    ) {
        guard let alloc = allocateBackingTexturesIfNeeded(
            widthPx: widthPx,
            heightPx: heightPx,
            slot: slot,
            preserveOld: preserveOld
        ) else {
            return
        }

        // Always initialize new VRAM backing so uninitialized memory is never composited.
        let initPass = MTL4RenderPassDescriptor()
        initPass.colorAttachments[0]?.texture = alloc.newBacking
        initPass.colorAttachments[0]?.loadAction = .clear
        initPass.colorAttachments[0]?.storeAction = .store
        initPass.colorAttachments[0]?.clearColor = clearColor
        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: initPass) {
            enc.barrier(afterQueueStages: [.blit, .fragment], beforeStages: [.vertex, .fragment], visibilityOptions: .device)
            enc.endEncoding()
        }

        if alloc.preserveOld, let oldBacking = alloc.oldBacking {
            let copyW = min(alloc.oldW, backingSizePx.w)
            let copyH = min(alloc.oldH, backingSizePx.h)
            if copyW > 0, copyH > 0, let comp = commandBuffer.makeComputeCommandEncoder() {
                comp.barrier(afterQueueStages: [.fragment, .blit], beforeStages: .blit, visibilityOptions: .device)
                comp.copy(
                    sourceTexture: oldBacking,
                    sourceSlice: 0,
                    sourceLevel: 0,
                    sourceOrigin: MTLOriginMake(0, 0, 0),
                    sourceSize: MTLSizeMake(copyW, copyH, 1),
                    destinationTexture: alloc.newBacking,
                    destinationSlice: 0,
                    destinationLevel: 0,
                    destinationOrigin: MTLOriginMake(0, 0, 0)
                )
                comp.endEncoding()
            }
        }
    }

    private func ensureBackingTexturesMTL3(
        widthPx: Int,
        heightPx: Int,
        commandBuffer: MTLCommandBuffer,
        slot: Int,
        preserveOld: Bool
    ) {
        guard let alloc = allocateBackingTexturesIfNeeded(
            widthPx: widthPx,
            heightPx: heightPx,
            slot: slot,
            preserveOld: preserveOld
        ) else {
            return
        }

        let initPass = MTLRenderPassDescriptor()
        initPass.colorAttachments[0].texture = alloc.newBacking
        initPass.colorAttachments[0].loadAction = .clear
        initPass.colorAttachments[0].storeAction = .store
        initPass.colorAttachments[0].clearColor = clearColor
        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: initPass) {
            enc.endEncoding()
        }

        if alloc.preserveOld, let oldBacking = alloc.oldBacking {
            let copyW = min(alloc.oldW, backingSizePx.w)
            let copyH = min(alloc.oldH, backingSizePx.h)
            if copyW > 0, copyH > 0, let blit = commandBuffer.makeBlitCommandEncoder() {
                blit.copy(
                    from: oldBacking,
                    sourceSlice: 0,
                    sourceLevel: 0,
                    sourceOrigin: MTLOriginMake(0, 0, 0),
                    sourceSize: MTLSizeMake(copyW, copyH, 1),
                    to: alloc.newBacking,
                    destinationSlice: 0,
                    destinationLevel: 0,
                    destinationOrigin: MTLOriginMake(0, 0, 0)
                )
                blit.endEncoding()
            }
        }
    }

    private func stageData(_ bytes: UnsafeRawPointer, count: Int, slot: Int) -> MTLBuffer? {
        guard count > 0 else { return nil }
        let aligned = max(256, (count + 255) & ~255)
        guard let buf = device.makeBuffer(length: aligned, options: .storageModeShared) else {
            return nil
        }
        memcpy(buf.contents(), bytes, count)
        inFlightStagingBuffers[slot].append(buf)
        residencySet?.addAllocation(buf)
        return buf
    }

    private func clippedScrollRect(
        _ op: ScrollOpMirror,
        snapScale: Float,
        widthPx: Int,
        heightPx: Int
    ) -> (sx: Int, sy: Int, dx: Int, dy: Int, sw: Int, sh: Int)? {
        let sx0 = Int((op.src_x * snapScale).rounded())
        let sy0 = Int((op.src_y * snapScale).rounded())
        let dx0 = Int((op.dst_x * snapScale).rounded())
        let dy0 = Int((op.dst_y * snapScale).rounded())
        let rw = Int((op.w * snapScale).rounded())
        let rh = Int((op.h * snapScale).rounded())

        let clipL = max(0, max(-sx0, -dx0))
        let clipT = max(0, max(-sy0, -dy0))
        let sx = sx0 + clipL
        let sy = sy0 + clipT
        let dx = dx0 + clipL
        let dy = dy0 + clipT
        let sw = min(rw - clipL, min(widthPx - sx, widthPx - dx))
        let sh = min(rh - clipT, min(heightPx - sy, heightPx - dy))

        guard sw > 0, sh > 0, (sx != dx || sy != dy) else {
            return nil
        }
        return (sx, sy, dx, dy, sw, sh)
    }

    private func encodeScrollOpMTL4(
        _ op: ScrollOpMirror,
        snapScale: Float,
        widthPx: Int,
        heightPx: Int,
        backing: MTLTexture,
        scratch: MTLTexture,
        comp: MTL4ComputeCommandEncoder
    ) {
        guard let rect = clippedScrollRect(op, snapScale: snapScale, widthPx: widthPx, heightPx: heightPx) else {
            return
        }

        comp.copy(
            sourceTexture: backing,
            sourceSlice: 0,
            sourceLevel: 0,
            sourceOrigin: MTLOriginMake(rect.sx, rect.sy, 0),
            sourceSize: MTLSizeMake(rect.sw, rect.sh, 1),
            destinationTexture: scratch,
            destinationSlice: 0,
            destinationLevel: 0,
            destinationOrigin: MTLOriginMake(0, 0, 0)
        )
        comp.barrier(afterEncoderStages: .blit, beforeEncoderStages: .blit, visibilityOptions: .device)
        comp.copy(
            sourceTexture: scratch,
            sourceSlice: 0,
            sourceLevel: 0,
            sourceOrigin: MTLOriginMake(0, 0, 0),
            sourceSize: MTLSizeMake(rect.sw, rect.sh, 1),
            destinationTexture: backing,
            destinationSlice: 0,
            destinationLevel: 0,
            destinationOrigin: MTLOriginMake(rect.dx, rect.dy, 0)
        )
        comp.barrier(afterEncoderStages: .blit, beforeEncoderStages: .blit, visibilityOptions: .device)
    }

    private func encodeScrollOpMTL3(
        _ op: ScrollOpMirror,
        snapScale: Float,
        widthPx: Int,
        heightPx: Int,
        backing: MTLTexture,
        scratch: MTLTexture,
        blit: MTLBlitCommandEncoder
    ) {
        guard let rect = clippedScrollRect(op, snapScale: snapScale, widthPx: widthPx, heightPx: heightPx) else {
            return
        }

        blit.copy(
            from: backing,
            sourceSlice: 0,
            sourceLevel: 0,
            sourceOrigin: MTLOriginMake(rect.sx, rect.sy, 0),
            sourceSize: MTLSizeMake(rect.sw, rect.sh, 1),
            to: scratch,
            destinationSlice: 0,
            destinationLevel: 0,
            destinationOrigin: MTLOriginMake(0, 0, 0)
        )
        blit.copy(
            from: scratch,
            sourceSlice: 0,
            sourceLevel: 0,
            sourceOrigin: MTLOriginMake(0, 0, 0),
            sourceSize: MTLSizeMake(rect.sw, rect.sh, 1),
            to: backing,
            destinationSlice: 0,
            destinationLevel: 0,
            destinationOrigin: MTLOriginMake(rect.dx, rect.dy, 0)
        )
    }

    private enum QuadBatchKind {
        case textured(MTLTexture)
        case undercurl(Int)
        case solid(Int)
    }

    private func nextQuadBatch(
        _ qRaw: UnsafePointer<QuadPrimitiveMirror>,
        startIndex i: Int,
        endIndex: Int
    ) -> (nextIndex: Int, batch: QuadBatchKind?) {
        let q = qRaw[i]
        if q.kind == 7 || q.kind == 8 {
            let tex = (q.kind == 7)
                ? CoreTextAtlasEngine.shared.imageTexture(for: q.resource_id)
                : CoreTextAtlasEngine.shared.fringeTexture(for: Int32(bitPattern: UInt32(truncatingIfNeeded: q.resource_id)))
            return (i + 1, tex.map { .textured($0) })
        } else if q.kind == 5 {
            var end = i + 1
            while end < endIndex && qRaw[end].kind == 5 {
                end += 1
            }
            return (end, .undercurl(end - i))
        } else {
            var end = i + 1
            while end < endIndex && qRaw[end].kind != 5 && qRaw[end].kind != 7 && qRaw[end].kind != 8 {
                end += 1
            }
            return (end, .solid(end - i))
        }
    }

    private func encodeQuadRangeMTL4(
        _ qRaw: UnsafePointer<QuadPrimitiveMirror>,
        startIndex: Int,
        endIndex: Int,
        qBuf: MTLBuffer,
        uniBuf: MTLBuffer,
        argTable: MTL4ArgumentTable,
        enc: MTL4RenderCommandEncoder
    ) {
        var i = startIndex
        while i < endIndex {
            let (nextIdx, batch) = nextQuadBatch(qRaw, startIndex: i, endIndex: endIndex)
            let qOffset = UInt64(i * MemoryLayout<QuadPrimitiveMirror>.stride)
            switch batch {
            case .textured(let tex):
                residencySet?.addAllocation(tex)
                residencySet?.commit()
                argTable.setAddress(uniBuf.gpuAddress, index: 0)
                argTable.setAddress(qBuf.gpuAddress + qOffset, index: 1)
                argTable.setTexture(tex.gpuResourceID, index: 0)
                enc.setRenderPipelineState(quadPipeline)
                enc.setArgumentTable(argTable, stages: [.vertex, .fragment])
                enc.drawPrimitives(primitiveType: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: 1)
            case .undercurl(let count):
                argTable.setAddress(uniBuf.gpuAddress, index: 0)
                argTable.setAddress(qBuf.gpuAddress + qOffset, index: 1)
                enc.setRenderPipelineState(undercurlPipeline)
                enc.setArgumentTable(argTable, stages: [.vertex, .fragment])
                enc.drawPrimitives(primitiveType: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: count)
            case .solid(let count):
                argTable.setAddress(uniBuf.gpuAddress, index: 0)
                argTable.setAddress(qBuf.gpuAddress + qOffset, index: 1)
                enc.setRenderPipelineState(quadPipeline)
                enc.setArgumentTable(argTable, stages: [.vertex, .fragment])
                enc.drawPrimitives(primitiveType: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: count)
            case nil:
                break
            }
            i = nextIdx
        }
    }

    private func encodeQuadRangeMTL3(
        _ qRaw: UnsafePointer<QuadPrimitiveMirror>,
        startIndex: Int,
        endIndex: Int,
        qBuf: MTLBuffer,
        uniBuf: MTLBuffer,
        enc: MTLRenderCommandEncoder
    ) {
        var i = startIndex
        while i < endIndex {
            let (nextIdx, batch) = nextQuadBatch(qRaw, startIndex: i, endIndex: endIndex)
            let qOffset = i * MemoryLayout<QuadPrimitiveMirror>.stride
            switch batch {
            case .textured(let tex):
                enc.setRenderPipelineState(quadPipeline)
                enc.setVertexBuffer(uniBuf, offset: 0, index: 0)
                enc.setVertexBuffer(qBuf, offset: qOffset, index: 1)
                enc.setFragmentTexture(tex, index: 0)
                enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: 1)
            case .undercurl(let count):
                enc.setRenderPipelineState(undercurlPipeline)
                enc.setVertexBuffer(uniBuf, offset: 0, index: 0)
                enc.setVertexBuffer(qBuf, offset: qOffset, index: 1)
                enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: count)
            case .solid(let count):
                enc.setRenderPipelineState(quadPipeline)
                enc.setVertexBuffer(uniBuf, offset: 0, index: 0)
                enc.setVertexBuffer(qBuf, offset: qOffset, index: 1)
                enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: count)
            case nil:
                break
            }
            i = nextIdx
        }
    }

    private struct PreparedGlyphBatches {
        let clipBuf: MTLBuffer
        let monoBuf: MTLBuffer?
        let monoCount: Int
        let monoAtlas: MTLTexture?
        let colorBuf: MTLBuffer?
        let colorCount: Int
        let colorAtlas: MTLTexture?
    }

    private func prepareGlyphBatches(
        _ run: GlyphRunMirror,
        glyphs: UnsafeBufferPointer<GlyphInstanceMirror>,
        snapScale: Float,
        generation: UInt64,
        slot: Int
    ) -> PreparedGlyphBatches? {
        let startIdx = Int(run.glyph_offset)
        let endIdx = min(glyphs.count, startIdx + Int(run.glyph_count))
        guard startIdx < endIdx else { return nil }

        var monoDraws: [GlyphDrawInstanceMirror] = []
        var colorDraws: [GlyphDrawInstanceMirror] = []
        let fg = SIMD4<Float>(run.rgba.0, run.rgba.1, run.rgba.2, run.rgba.3)

        for gIdx in startIdx..<endIdx {
            let inst = glyphs[gIdx]
            let xPxFloat = inst.pos_x * snapScale
            let bin = inst.subpixel_bin & 3
            guard let entry = CoreTextAtlasEngine.shared.lookupOrRasterize(
                fontHandle: run.font_handle,
                glyphID: inst.glyph_id,
                fontSizePt: run.font_size_px,
                scaleFactor: snapScale,
                phaseBin: bin,
                flags: run.flags,
                generation: generation
            ) else {
                continue
            }
            let dstX = floor(xPxFloat) + entry.bearingPx.x
            let dstY = floor(inst.pos_y * snapScale) + entry.bearingPx.y
            let drawInst = GlyphDrawInstanceMirror(
                dst_rect_px: SIMD4<Float>(dstX, dstY, entry.sizePx.x, entry.sizePx.y),
                uv_rect: entry.uvRect,
                rgba: fg,
                atlas_kind: entry.atlasKind,
                flags: run.flags
            )
            if entry.atlasKind == 1 {
                colorDraws.append(drawInst)
            } else {
                monoDraws.append(drawInst)
            }
        }

        var clipPt = SIMD4<Float>(run.clip_x, run.clip_y, run.clip_w, run.clip_h)
        guard let clipBuf = stageData(&clipPt, count: MemoryLayout<SIMD4<Float>>.stride, slot: slot) else {
            return nil
        }

        let monoBuf = !monoDraws.isEmpty
            ? stageData(monoDraws, count: monoDraws.count * MemoryLayout<GlyphDrawInstanceMirror>.stride, slot: slot)
            : nil
        let colorBuf = !colorDraws.isEmpty
            ? stageData(colorDraws, count: colorDraws.count * MemoryLayout<GlyphDrawInstanceMirror>.stride, slot: slot)
            : nil

        return PreparedGlyphBatches(
            clipBuf: clipBuf,
            monoBuf: monoBuf,
            monoCount: monoDraws.count,
            monoAtlas: CoreTextAtlasEngine.shared.monoAtlas,
            colorBuf: colorBuf,
            colorCount: colorDraws.count,
            colorAtlas: CoreTextAtlasEngine.shared.colorAtlas
        )
    }

    private func encodeGlyphRunMTL4(
        _ run: GlyphRunMirror,
        glyphs: UnsafeBufferPointer<GlyphInstanceMirror>,
        snapScale: Float,
        generation: UInt64,
        uniBuf: MTLBuffer,
        slot: Int,
        argTable: MTL4ArgumentTable,
        enc: MTL4RenderCommandEncoder
    ) {
        guard let batches = prepareGlyphBatches(
            run, glyphs: glyphs, snapScale: snapScale, generation: generation, slot: slot
        ) else {
            return
        }

        if let gBuf = batches.monoBuf, let atlas = batches.monoAtlas, batches.monoCount > 0 {
            residencySet?.commit()
            argTable.setAddress(uniBuf.gpuAddress, index: 0)
            argTable.setAddress(gBuf.gpuAddress, index: 1)
            argTable.setAddress(batches.clipBuf.gpuAddress, index: 2)
            argTable.setTexture(atlas.gpuResourceID, index: 0)
            enc.setRenderPipelineState(glyphMonoPipeline)
            enc.setArgumentTable(argTable, stages: [.vertex, .fragment])
            enc.drawPrimitives(primitiveType: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: batches.monoCount)
        }
        if let gBuf = batches.colorBuf, let atlas = batches.colorAtlas, batches.colorCount > 0 {
            residencySet?.commit()
            argTable.setAddress(uniBuf.gpuAddress, index: 0)
            argTable.setAddress(gBuf.gpuAddress, index: 1)
            argTable.setAddress(batches.clipBuf.gpuAddress, index: 2)
            argTable.setTexture(atlas.gpuResourceID, index: 0)
            enc.setRenderPipelineState(glyphColorPipeline)
            enc.setArgumentTable(argTable, stages: [.vertex, .fragment])
            enc.drawPrimitives(primitiveType: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: batches.colorCount)
        }
    }

    private func encodeGlyphRunMTL3(
        _ run: GlyphRunMirror,
        glyphs: UnsafeBufferPointer<GlyphInstanceMirror>,
        snapScale: Float,
        generation: UInt64,
        uniBuf: MTLBuffer,
        slot: Int,
        enc: MTLRenderCommandEncoder
    ) {
        guard let batches = prepareGlyphBatches(
            run, glyphs: glyphs, snapScale: snapScale, generation: generation, slot: slot
        ) else {
            return
        }

        if let gBuf = batches.monoBuf, let atlas = batches.monoAtlas, batches.monoCount > 0 {
            enc.setRenderPipelineState(glyphMonoPipeline)
            enc.setVertexBuffer(uniBuf, offset: 0, index: 0)
            enc.setVertexBuffer(gBuf, offset: 0, index: 1)
            enc.setVertexBuffer(batches.clipBuf, offset: 0, index: 2)
            enc.setFragmentTexture(atlas, index: 0)
            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: batches.monoCount)
        }
        if let gBuf = batches.colorBuf, let atlas = batches.colorAtlas, batches.colorCount > 0 {
            enc.setRenderPipelineState(glyphColorPipeline)
            enc.setVertexBuffer(uniBuf, offset: 0, index: 0)
            enc.setVertexBuffer(gBuf, offset: 0, index: 1)
            enc.setVertexBuffer(batches.clipBuf, offset: 0, index: 2)
            enc.setFragmentTexture(atlas, index: 0)
            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 6, instanceCount: batches.colorCount)
        }
    }

    func renderIfNeeded(frameId: UInt64, layer: CAMetalLayer, scaleFactor: CGFloat, edrHeadroom: CGFloat, chromeStore: WorkspaceChromeStore?) {
        var drained: [UnsafeRawPointer] = []
        while let raw = abi_drain_next_snapshot(frameId) {
            drained.append(raw)
        }
        if drained.isEmpty && !needsComposite {
            return
        }

        // Pre-seed clearColor before potential backing texture creation on resize.
        for rawPtr in drained {
            let snap = rawPtr.assumingMemoryBound(to: RenderFrameSnapshotMirror.self).pointee
            if snap.header.clear_full != 0 {
                let bg = snap.header.background_rgba
                clearColor = MTLClearColor(red: Double(bg.0), green: Double(bg.1), blue: Double(bg.2), alpha: Double(bg.3))
                hasExplicitClearColor = true
            }
        }

        let drawableSize = layer.drawableSize
        let widthPx = max(1, Int(drawableSize.width.rounded()))
        let heightPx = max(1, Int(drawableSize.height.rounded()))

        frameSemaphore.wait()
        let startNs = DispatchTime.now().uptimeNanoseconds
        let slot = slotIndex
        slotIndex = (slotIndex + 1) % 3

        for oldBuf in inFlightStagingBuffers[slot] {
            residencySet?.removeAllocation(oldBuf)
        }
        inFlightStagingBuffers[slot].removeAll(keepingCapacity: true)
        for oldTex in retiredTextures[slot] {
            residencySet?.removeAllocation(oldTex)
        }
        retiredTextures[slot].removeAll(keepingCapacity: true)

        switch backend {
        case .metal4(let m4):
            renderMetal4(
                m4: m4,
                slot: slot,
                startNs: startNs,
                frameId: frameId,
                layer: layer,
                widthPx: widthPx,
                heightPx: heightPx,
                scaleFactor: scaleFactor,
                edrHeadroom: edrHeadroom,
                chromeStore: chromeStore,
                drained: drained
            )
        case .metal3(let m3):
            renderMetal3(
                m3: m3,
                slot: slot,
                startNs: startNs,
                frameId: frameId,
                layer: layer,
                widthPx: widthPx,
                heightPx: heightPx,
                scaleFactor: scaleFactor,
                edrHeadroom: edrHeadroom,
                chromeStore: chromeStore,
                drained: drained
            )
        }
    }

    private func applyChrome(_ snap: RenderFrameSnapshotMirror, to chromeStore: WorkspaceChromeStore?) {
        guard let chromeStore else { return }
        let titleStr: String? = snap.chrome.title_ptr.flatMap {
            snap.chrome.title_len > 0 ? String(decoding: UnsafeBufferPointer(start: $0, count: Int(snap.chrome.title_len)), as: UTF8.self) : ""
        }
        let echoStr: String? = snap.chrome.echo_ptr.flatMap {
            snap.chrome.echo_len > 0 ? String(decoding: UnsafeBufferPointer(start: $0, count: Int(snap.chrome.echo_len)), as: UTF8.self) : ""
        }
        chromeStore.applySnapshot(
            title: titleStr,
            echo: echoStr,
            dirty: snap.chrome.dirty != 0,
            alpha: snap.chrome.alpha,
            dark: snap.chrome.dark_mode != 0
        )
    }

    private func stageViewportUniform(
        widthPx: Int,
        heightPx: Int,
        scaleFactor: CGFloat,
        edrHeadroom: CGFloat,
        slot: Int
    ) -> (scale: Float, uniBuf: MTLBuffer?) {
        let s = Float(max(scaleFactor, 1.0))
        var uniform = ViewportUniformsGPU(
            viewportPt: SIMD2<Float>(Float(widthPx) / s, Float(heightPx) / s),
            viewportPx: SIMD2<Float>(Float(widthPx), Float(heightPx)),
            scaleFactor: s,
            edrHeadroom: Float(max(edrHeadroom, 1.0))
        )
        let uniBuf = stageData(&uniform, count: MemoryLayout<ViewportUniformsGPU>.stride, slot: slot)
        return (s, uniBuf)
    }

    private func renderMetal4(
        m4: Metal4Backend,
        slot: Int,
        startNs: UInt64,
        frameId: UInt64,
        layer: CAMetalLayer,
        widthPx: Int,
        heightPx: Int,
        scaleFactor: CGFloat,
        edrHeadroom: CGFloat,
        chromeStore: WorkspaceChromeStore?,
        drained: [UnsafeRawPointer]
    ) {
        let allocator = m4.allocators[slot]
        let commandBuffer = m4.commandBuffers[slot]
        let argTable = m4.argTable
        allocator.reset()

        commandBuffer.beginCommandBuffer(allocator: allocator)
        if let resSet = residencySet {
            commandBuffer.useResidencySet(resSet)
        }

        ensureBackingTexturesMTL4(
            widthPx: widthPx,
            heightPx: heightPx,
            commandBuffer: commandBuffer,
            slot: slot,
            preserveOld: true
        )

        guard let backing = backingTexture, let scratch = scrollScratchTexture else {
            commandBuffer.endCommandBuffer()
            frameSemaphore.signal()
            for r in drained { abi_snapshot_release(r) }
            return
        }

        let (s, uniBuf) = stageViewportUniform(
            widthPx: widthPx, heightPx: heightPx, scaleFactor: scaleFactor, edrHeadroom: edrHeadroom, slot: slot
        )

        for rawPtr in drained {
            let snap = rawPtr.assumingMemoryBound(to: RenderFrameSnapshotMirror.self).pointee
            let snapScale = snap.header.scale_factor > 0 ? snap.header.scale_factor : s
            let generation = snap.header.generation
            applyChrome(snap, to: chromeStore)

            let qCount = Int(snap.quads.len)
            let qRaw = snap.quads.ptr?.assumingMemoryBound(to: QuadPrimitiveMirror.self)
            let qBuf = (qCount > 0 && qRaw != nil)
                ? stageData(qRaw!, count: qCount * MemoryLayout<QuadPrimitiveMirror>.stride, slot: slot)
                : nil

            let runsBuf = snap.glyph_runs.ptr.map {
                UnsafeBufferPointer(start: $0.assumingMemoryBound(to: GlyphRunMirror.self), count: Int(snap.glyph_runs.len))
            }
            let glyphsBuf = snap.glyphs.ptr.map {
                UnsafeBufferPointer(start: $0.assumingMemoryBound(to: GlyphInstanceMirror.self), count: Int(snap.glyphs.len))
            }
            let scrollsBuf = snap.scrolls.ptr.map {
                UnsafeBufferPointer(start: $0.assumingMemoryBound(to: ScrollOpMirror.self), count: Int(snap.scrolls.len))
            }

            if qBuf != nil {
                residencySet?.commit()
            }

            if snap.commands.len > 0, let cmdPtr = snap.commands.ptr {
                let cmds = UnsafeBufferPointer(
                    start: cmdPtr.assumingMemoryBound(to: RenderCommandMirror.self),
                    count: Int(snap.commands.len)
                )
                var cmdIdx = 0
                while cmdIdx < cmds.count {
                    let cmd = cmds[cmdIdx]
                    switch cmd.kind {
                    case 0: // ClearFull
                        let bg = snap.header.background_rgba
                        clearColor = MTLClearColor(red: Double(bg.0), green: Double(bg.1), blue: Double(bg.2), alpha: Double(bg.3))
                        hasExplicitClearColor = true
                        let pass = MTL4RenderPassDescriptor()
                        pass.colorAttachments[0]?.texture = backing
                        pass.colorAttachments[0]?.loadAction = .clear
                        pass.colorAttachments[0]?.storeAction = .store
                        pass.colorAttachments[0]?.clearColor = clearColor
                        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: pass) {
                            enc.barrier(afterQueueStages: [.blit, .fragment], beforeStages: [.vertex, .fragment], visibilityOptions: .device)
                            enc.endEncoding()
                        }
                        cmdIdx += 1

                    case 1: // Scroll
                        var end = cmdIdx
                        while end < cmds.count && cmds[end].kind == 1 {
                            end += 1
                        }
                        if let scrollsBuf, let comp = commandBuffer.makeComputeCommandEncoder() {
                            comp.barrier(afterQueueStages: [.fragment, .blit], beforeStages: .blit, visibilityOptions: .device)
                            for cIdx in cmdIdx..<end {
                                let opIdx = Int(cmds[cIdx].index)
                                if opIdx < scrollsBuf.count {
                                    encodeScrollOpMTL4(
                                        scrollsBuf[opIdx],
                                        snapScale: snapScale,
                                        widthPx: widthPx,
                                        heightPx: heightPx,
                                        backing: backing,
                                        scratch: scratch,
                                        comp: comp
                                    )
                                }
                            }
                            comp.endEncoding()
                        }
                        cmdIdx = end

                    default: // Interleaved Quad (2) / GlyphRun (3) in strict Painter's Order
                        var end = cmdIdx
                        while end < cmds.count && (cmds[end].kind == 2 || cmds[end].kind == 3) {
                            end += 1
                        }
                        let pass = MTL4RenderPassDescriptor()
                        pass.colorAttachments[0]?.texture = backing
                        pass.colorAttachments[0]?.loadAction = .load
                        pass.colorAttachments[0]?.storeAction = .store
                        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: pass), let uniBuf {
                            enc.barrier(afterQueueStages: [.blit, .fragment], beforeStages: [.vertex, .fragment], visibilityOptions: .device)
                            enc.setViewport(MTLViewport(originX: 0, originY: 0, width: Double(widthPx), height: Double(heightPx), znear: 0, zfar: 1))
                            var cIdx = cmdIdx
                            while cIdx < end {
                                let c = cmds[cIdx]
                                if c.kind == 2 {
                                    var qEndCmd = cIdx + 1
                                    var expectedNextIdx = c.index + 1
                                    while qEndCmd < end && cmds[qEndCmd].kind == 2 && cmds[qEndCmd].index == expectedNextIdx {
                                        expectedNextIdx += 1
                                        qEndCmd += 1
                                    }
                                    if let qRaw, let qBuf {
                                        let qStart = Int(c.index)
                                        let qFinish = min(qCount, qStart + (qEndCmd - cIdx))
                                        if qStart < qFinish {
                                            encodeQuadRangeMTL4(
                                                qRaw, startIndex: qStart, endIndex: qFinish,
                                                qBuf: qBuf, uniBuf: uniBuf, argTable: argTable, enc: enc
                                            )
                                        }
                                    }
                                    cIdx = qEndCmd
                                } else {
                                    let runIdx = Int(c.index)
                                    if let runsBuf, let glyphsBuf, runIdx < runsBuf.count {
                                        encodeGlyphRunMTL4(
                                            runsBuf[runIdx],
                                            glyphs: glyphsBuf,
                                            snapScale: snapScale,
                                            generation: generation,
                                            uniBuf: uniBuf,
                                            slot: slot,
                                            argTable: argTable,
                                            enc: enc
                                        )
                                    }
                                    cIdx += 1
                                }
                            }
                            enc.endEncoding()
                        }
                        cmdIdx = end
                    }
                }
            }
            abi_snapshot_release(rawPtr)
        }

        // Composite persistent backing texture onto CAMetalLayer drawable
        let beforeDrawableNs = DispatchTime.now().uptimeNanoseconds
        guard let drawable = layer.nextDrawable() else {
            commandBuffer.endCommandBuffer()
            frameSemaphore.signal()
            return
        }
        let afterDrawableNs = DispatchTime.now().uptimeNanoseconds

        let presentPass = MTL4RenderPassDescriptor()
        presentPass.colorAttachments[0]?.texture = drawable.texture
        presentPass.colorAttachments[0]?.loadAction = .dontCare
        presentPass.colorAttachments[0]?.storeAction = .store
        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: presentPass) {
            enc.barrier(afterQueueStages: [.fragment, .blit], beforeStages: .fragment, visibilityOptions: .device)
            enc.setViewport(MTLViewport(originX: 0, originY: 0, width: Double(drawable.texture.width), height: Double(drawable.texture.height), znear: 0, zfar: 1))
            residencySet?.commit()
            argTable.setTexture(backing.gpuResourceID, index: 0)
            enc.setRenderPipelineState(compositePipeline)
            enc.setArgumentTable(argTable, stages: [.vertex, .fragment])
            enc.drawPrimitives(primitiveType: .triangle, vertexStart: 0, vertexCount: 3)
            enc.endEncoding()
        }
        commandBuffer.endCommandBuffer()

        let cpuEndNs = DispatchTime.now().uptimeNanoseconds
        let cpuDurationNs = (beforeDrawableNs &- startNs) &+ (cpuEndNs &- afterDrawableNs)
        let sem = frameSemaphore
        let commitOpts = MTL4CommitOptions()
        commitOpts.addFeedbackHandler { feedback in
            let gpuNs: UInt64 = feedback.gpuEndTime > feedback.gpuStartTime
                ? UInt64((feedback.gpuEndTime - feedback.gpuStartTime) * 1_000_000_000.0)
                : cpuDurationNs
            abi_record_frame_timing(frameId, cpuDurationNs, gpuNs)
            sem.signal()
        }

        m4.commandQueue.waitForDrawable(drawable)
        m4.commandQueue.commit([commandBuffer], options: commitOpts)
        if layer.presentsWithTransaction {
            if let syncEvent {
                let val = nextEventValue
                nextEventValue &+= 1
                m4.commandQueue.signalEvent(syncEvent, value: val)
                _ = syncEvent.wait(untilSignaledValue: val, timeoutMS: 16)
            }
            drawable.present()
        } else {
            m4.commandQueue.signalDrawable(drawable)
            drawable.present()
        }
        presentedFrameCount += 1
        needsComposite = false
    }

    private func renderMetal3(
        m3: Metal3Backend,
        slot: Int,
        startNs: UInt64,
        frameId: UInt64,
        layer: CAMetalLayer,
        widthPx: Int,
        heightPx: Int,
        scaleFactor: CGFloat,
        edrHeadroom: CGFloat,
        chromeStore: WorkspaceChromeStore?,
        drained: [UnsafeRawPointer]
    ) {
        guard let commandBuffer = m3.commandQueue.makeCommandBuffer() else {
            frameSemaphore.signal()
            for r in drained { abi_snapshot_release(r) }
            return
        }

        ensureBackingTexturesMTL3(
            widthPx: widthPx,
            heightPx: heightPx,
            commandBuffer: commandBuffer,
            slot: slot,
            preserveOld: true
        )

        guard let backing = backingTexture, let scratch = scrollScratchTexture else {
            frameSemaphore.signal()
            for r in drained { abi_snapshot_release(r) }
            return
        }

        let (s, uniBuf) = stageViewportUniform(
            widthPx: widthPx, heightPx: heightPx, scaleFactor: scaleFactor, edrHeadroom: edrHeadroom, slot: slot
        )

        for rawPtr in drained {
            let snap = rawPtr.assumingMemoryBound(to: RenderFrameSnapshotMirror.self).pointee
            let snapScale = snap.header.scale_factor > 0 ? snap.header.scale_factor : s
            let generation = snap.header.generation
            applyChrome(snap, to: chromeStore)

            let qCount = Int(snap.quads.len)
            let qRaw = snap.quads.ptr?.assumingMemoryBound(to: QuadPrimitiveMirror.self)
            let qBuf = (qCount > 0 && qRaw != nil)
                ? stageData(qRaw!, count: qCount * MemoryLayout<QuadPrimitiveMirror>.stride, slot: slot)
                : nil

            let runsBuf = snap.glyph_runs.ptr.map {
                UnsafeBufferPointer(start: $0.assumingMemoryBound(to: GlyphRunMirror.self), count: Int(snap.glyph_runs.len))
            }
            let glyphsBuf = snap.glyphs.ptr.map {
                UnsafeBufferPointer(start: $0.assumingMemoryBound(to: GlyphInstanceMirror.self), count: Int(snap.glyphs.len))
            }
            let scrollsBuf = snap.scrolls.ptr.map {
                UnsafeBufferPointer(start: $0.assumingMemoryBound(to: ScrollOpMirror.self), count: Int(snap.scrolls.len))
            }

            if snap.commands.len > 0, let cmdPtr = snap.commands.ptr {
                let cmds = UnsafeBufferPointer(
                    start: cmdPtr.assumingMemoryBound(to: RenderCommandMirror.self),
                    count: Int(snap.commands.len)
                )
                var cmdIdx = 0
                while cmdIdx < cmds.count {
                    let cmd = cmds[cmdIdx]
                    switch cmd.kind {
                    case 0: // ClearFull
                        let bg = snap.header.background_rgba
                        clearColor = MTLClearColor(red: Double(bg.0), green: Double(bg.1), blue: Double(bg.2), alpha: Double(bg.3))
                        hasExplicitClearColor = true
                        let pass = MTLRenderPassDescriptor()
                        pass.colorAttachments[0].texture = backing
                        pass.colorAttachments[0].loadAction = .clear
                        pass.colorAttachments[0].storeAction = .store
                        pass.colorAttachments[0].clearColor = clearColor
                        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: pass) {
                            enc.endEncoding()
                        }
                        cmdIdx += 1

                    case 1: // Scroll
                        var end = cmdIdx
                        while end < cmds.count && cmds[end].kind == 1 {
                            end += 1
                        }
                        if let scrollsBuf, let blit = commandBuffer.makeBlitCommandEncoder() {
                            for cIdx in cmdIdx..<end {
                                let opIdx = Int(cmds[cIdx].index)
                                if opIdx < scrollsBuf.count {
                                    encodeScrollOpMTL3(
                                        scrollsBuf[opIdx],
                                        snapScale: snapScale,
                                        widthPx: widthPx,
                                        heightPx: heightPx,
                                        backing: backing,
                                        scratch: scratch,
                                        blit: blit
                                    )
                                }
                            }
                            blit.endEncoding()
                        }
                        cmdIdx = end

                    default: // Interleaved Quad (2) / GlyphRun (3) in strict Painter's Order
                        var end = cmdIdx
                        while end < cmds.count && (cmds[end].kind == 2 || cmds[end].kind == 3) {
                            end += 1
                        }
                        let pass = MTLRenderPassDescriptor()
                        pass.colorAttachments[0].texture = backing
                        pass.colorAttachments[0].loadAction = .load
                        pass.colorAttachments[0].storeAction = .store
                        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: pass), let uniBuf {
                            enc.setViewport(MTLViewport(originX: 0, originY: 0, width: Double(widthPx), height: Double(heightPx), znear: 0, zfar: 1))
                            var cIdx = cmdIdx
                            while cIdx < end {
                                let c = cmds[cIdx]
                                if c.kind == 2 {
                                    var qEndCmd = cIdx + 1
                                    var expectedNextIdx = c.index + 1
                                    while qEndCmd < end && cmds[qEndCmd].kind == 2 && cmds[qEndCmd].index == expectedNextIdx {
                                        expectedNextIdx += 1
                                        qEndCmd += 1
                                    }
                                    if let qRaw, let qBuf {
                                        let qStart = Int(c.index)
                                        let qFinish = min(qCount, qStart + (qEndCmd - cIdx))
                                        if qStart < qFinish {
                                            encodeQuadRangeMTL3(
                                                qRaw, startIndex: qStart, endIndex: qFinish,
                                                qBuf: qBuf, uniBuf: uniBuf, enc: enc
                                            )
                                        }
                                    }
                                    cIdx = qEndCmd
                                } else {
                                    let runIdx = Int(c.index)
                                    if let runsBuf, let glyphsBuf, runIdx < runsBuf.count {
                                        encodeGlyphRunMTL3(
                                            runsBuf[runIdx],
                                            glyphs: glyphsBuf,
                                            snapScale: snapScale,
                                            generation: generation,
                                            uniBuf: uniBuf,
                                            slot: slot,
                                            enc: enc
                                        )
                                    }
                                    cIdx += 1
                                }
                            }
                            enc.endEncoding()
                        }
                        cmdIdx = end
                    }
                }
            }
            abi_snapshot_release(rawPtr)
        }

        // Composite persistent backing texture onto CAMetalLayer drawable
        let beforeDrawableNs = DispatchTime.now().uptimeNanoseconds
        guard let drawable = layer.nextDrawable() else {
            frameSemaphore.signal()
            return
        }
        let afterDrawableNs = DispatchTime.now().uptimeNanoseconds

        let presentPass = MTLRenderPassDescriptor()
        presentPass.colorAttachments[0].texture = drawable.texture
        presentPass.colorAttachments[0].loadAction = .dontCare
        presentPass.colorAttachments[0].storeAction = .store
        if let enc = commandBuffer.makeRenderCommandEncoder(descriptor: presentPass) {
            enc.setViewport(MTLViewport(originX: 0, originY: 0, width: Double(drawable.texture.width), height: Double(drawable.texture.height), znear: 0, zfar: 1))
            enc.setRenderPipelineState(compositePipeline)
            enc.setFragmentTexture(backing, index: 0)
            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            enc.endEncoding()
        }

        let cpuEndNs = DispatchTime.now().uptimeNanoseconds
        let cpuDurationNs = (beforeDrawableNs &- startNs) &+ (cpuEndNs &- afterDrawableNs)
        let sem = frameSemaphore
        commandBuffer.addCompletedHandler { completed in
            let gpuNs: UInt64 = completed.gpuEndTime > completed.gpuStartTime
                ? UInt64((completed.gpuEndTime - completed.gpuStartTime) * 1_000_000_000.0)
                : cpuDurationNs
            abi_record_frame_timing(frameId, cpuDurationNs, gpuNs)
            sem.signal()
        }

        if layer.presentsWithTransaction {
            commandBuffer.commit()
            commandBuffer.waitUntilScheduled()
            drawable.present()
        } else {
            commandBuffer.present(drawable)
            commandBuffer.commit()
        }
        presentedFrameCount += 1
        needsComposite = false
    }
}
