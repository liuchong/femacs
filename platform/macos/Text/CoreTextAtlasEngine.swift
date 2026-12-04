import AppKit
import CoreGraphics
import CoreText
import Foundation
import Metal

struct AtlasGlyphEntry {
    let atlasKind: UInt32 // 0 = mono R8, 1 = color BGRA8_sRGB
    let uvRect: SIMD4<Float>
    let bearingPx: SIMD2<Float>
    let sizePx: SIMD2<Float>
    var lastUsedGen: UInt64
}

private struct GlyphKey: Hashable {
    let fontHandle: UInt64
    let glyphID: CGGlyph
    let sizeQ4: Int32
    let scaleQ2: Int32
    let phaseBin: UInt32
    let flags: UInt32
}

private struct ShelfAllocator {
    let width: Int
    let height: Int
    var cursorX: Int = 1
    var cursorY: Int = 1
    var rowHeight: Int = 0

    mutating func allocate(w: Int, h: Int) -> (Int, Int)? {
        guard w > 0, h > 0, w + 2 <= width, h + 2 <= height else {
            return nil
        }
        if cursorX + w + 1 > width {
            cursorX = 1
            cursorY += rowHeight + 1
            rowHeight = 0
        }
        if cursorY + h + 1 > height {
            return nil
        }
        let result = (cursorX, cursorY)
        cursorX += w + 1
        if h > rowHeight {
            rowHeight = h
        }
        return result
    }

    mutating func reset() {
        cursorX = 1
        cursorY = 1
        rowHeight = 0
    }
}

@MainActor
final class CoreTextAtlasEngine {
    static let shared = CoreTextAtlasEngine()

    private let atlasDim = 4096
    private var device: MTLDevice?
    private weak var residencySet: MTLResidencySet?
    private(set) var monoAtlas: MTLTexture?
    private(set) var colorAtlas: MTLTexture?
    private var retiredAtlases: [MTLTexture] = []
    private var monoShelf = ShelfAllocator(width: 4096, height: 4096)
    private var colorShelf = ShelfAllocator(width: 4096, height: 4096)

    private(set) var evictionCount = 0
    var cachedGlyphCount: Int { glyphCache.count }

    private var glyphCache: [GlyphKey: AtlasGlyphEntry] = [:]
    private var fontRegistry: [UInt64: CTFont] = [:]
    private var imageRegistry: [UInt64: NSImage] = [:]
    private var imageTextures: [UInt64: MTLTexture] = [:]
    private var fringeBitmaps: [Int32: (width: Int, height: Int, alpha: [UInt8])] = [:]
    private var fringeTextures: [Int32: MTLTexture] = [:]

    private init() {}

    private func makeAtlasTexture(device: MTLDevice, pixelFormat: MTLPixelFormat, label: String) -> MTLTexture? {
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: pixelFormat,
            width: atlasDim,
            height: atlasDim,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        desc.storageMode = .shared
        let tex = device.makeTexture(descriptor: desc)
        tex?.label = label
        if let tex {
            residencySet?.addAllocation(tex)
            residencySet?.commit()
        }
        return tex
    }

    func configure(device: MTLDevice, residencySet: MTLResidencySet?) {
        if self.device === device, monoAtlas != nil, colorAtlas != nil {
            if self.residencySet !== residencySet {
                self.residencySet = residencySet
                if let mono = monoAtlas { residencySet?.addAllocation(mono) }
                if let color = colorAtlas { residencySet?.addAllocation(color) }
                residencySet?.commit()
            }
            return
        }
        self.device = device
        self.residencySet = residencySet
        glyphCache.removeAll()
        imageTextures.removeAll()
        fringeTextures.removeAll()
        retiredAtlases.removeAll()
        monoShelf.reset()
        colorShelf.reset()

        monoAtlas = makeAtlasTexture(device: device, pixelFormat: .r8Unorm, label: "FemacsMonoGlyphAtlas")
        colorAtlas = makeAtlasTexture(device: device, pixelFormat: .bgra8Unorm_srgb, label: "FemacsColorGlyphAtlas")
    }

    func registerFont(_ ctFontPtr: UnsafeRawPointer?) -> UInt64 {
        guard let ctFontPtr else { return 0 }
        let handle = UInt64(UInt(bitPattern: ctFontPtr))
        if fontRegistry[handle] == nil {
            let ctFont = Unmanaged<CTFont>.fromOpaque(ctFontPtr).takeUnretainedValue()
            fontRegistry[handle] = ctFont
        }
        return handle
    }

    func registerImage(_ imagePtr: UnsafeRawPointer?) -> UInt64 {
        guard let imagePtr else { return 0 }
        let handle = UInt64(UInt(bitPattern: imagePtr))
        let img = Unmanaged<NSImage>.fromOpaque(imagePtr).takeUnretainedValue()
        imageRegistry[handle] = img
        imageTextures.removeValue(forKey: handle)
        return handle
    }

    func unregisterImage(_ handle: UInt64) {
        imageRegistry.removeValue(forKey: handle)
        imageTextures.removeValue(forKey: handle)
    }

    func registerFringe(which: Int32, bits: UnsafePointer<UInt16>?, height: Int32, width: Int32) {
        guard let bits, width > 0, height > 0 else { return }
        let w = Int(width)
        let h = Int(height)
        var alpha = [UInt8](repeating: 0, count: w * h)
        for row in 0..<h {
            let rowBits = bits[row]
            for col in 0..<w {
                let bitIndex = (w - 1) - col
                let on = (rowBits & UInt16(1 << min(bitIndex, 15))) != 0
                alpha[row * w + col] = on ? 255 : 0
            }
        }
        fringeBitmaps[which] = (w, h, alpha)
        fringeTextures.removeValue(forKey: which)
    }

    func imageTexture(for resourceId: UInt64) -> MTLTexture? {
        if let existing = imageTextures[resourceId] {
            return existing
        }
        guard let device, let image = imageRegistry[resourceId] else {
            return nil
        }
        var rect = NSRect(origin: .zero, size: image.size)
        guard let cgImage = image.cgImage(forProposedRect: &rect, context: nil, hints: nil) else {
            return nil
        }
        let w = cgImage.width
        let h = cgImage.height
        guard w > 0, h > 0 else { return nil }

        let bytesPerRow = w * 4
        var buffer = [UInt8](repeating: 0, count: bytesPerRow * h)
        guard let cs = CGColorSpace(name: CGColorSpace.sRGB),
              let ctx = CGContext(
                data: &buffer,
                width: w,
                height: h,
                bitsPerComponent: 8,
                bytesPerRow: bytesPerRow,
                space: cs,
                bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
              )
        else {
            return nil
        }
        ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: w, height: h))

        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm_srgb,
            width: w,
            height: h,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        desc.storageMode = .shared
        guard let tex = device.makeTexture(descriptor: desc) else {
            return nil
        }
        tex.replace(
            region: MTLRegionMake2D(0, 0, w, h),
            mipmapLevel: 0,
            withBytes: buffer,
            bytesPerRow: bytesPerRow
        )
        imageTextures[resourceId] = tex
        return tex
    }

    func fringeTexture(for which: Int32) -> MTLTexture? {
        if let existing = fringeTextures[which] {
            return existing
        }
        guard let device, let spec = fringeBitmaps[which] else {
            return nil
        }
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .r8Unorm,
            width: spec.width,
            height: spec.height,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        desc.storageMode = .shared
        guard let tex = device.makeTexture(descriptor: desc) else {
            return nil
        }
        tex.replace(
            region: MTLRegionMake2D(0, 0, spec.width, spec.height),
            mipmapLevel: 0,
            withBytes: spec.alpha,
            bytesPerRow: spec.width
        )
        fringeTextures[which] = tex
        return tex
    }

    func lookupOrRasterize(
        fontHandle: UInt64,
        glyphID: UInt32,
        fontSizePt: Float,
        scaleFactor: Float,
        phaseBin: UInt32,
        flags: UInt32,
        generation: UInt64
    ) -> AtlasGlyphEntry? {
        let clampedScale = max(scaleFactor, 1.0)
        let sizeQ4 = Int32((fontSizePt * 16.0).rounded())
        let scaleQ2 = Int32((clampedScale * 4.0).rounded())
        let bin = phaseBin & 3
        let key = GlyphKey(
            fontHandle: fontHandle,
            glyphID: CGGlyph(truncatingIfNeeded: glyphID),
            sizeQ4: sizeQ4,
            scaleQ2: scaleQ2,
            phaseBin: bin,
            flags: flags
        )
        if var hit = glyphCache[key] {
            hit.lastUsedGen = generation
            glyphCache[key] = hit
            return hit
        }

        guard let ctFont = fontRegistry[fontHandle] else {
            return nil
        }

        let isColor = (flags & 1) != 0
        let noAntialias = (flags & 2) != 0
        let syntheticItalic = (flags & 4) != 0
        let syntheticBold = (flags & 8) != 0

        var glyph = key.glyphID
        var bounds = CGRect.zero
        _ = CTFontGetBoundingRectsForGlyphs(ctFont, .default, &glyph, &bounds, 1)
        if bounds.isNull || bounds.isEmpty {
            return nil
        }

        let subpixelShiftPt = CGFloat(bin) * (0.25 / CGFloat(clampedScale))
        let padPx = 2
        let minPxX = Int(floor(bounds.minX * CGFloat(clampedScale))) - padPx
        let maxPxX = Int(ceil((bounds.maxX + subpixelShiftPt + (syntheticBold ? 1.0 : 0.0) + (syntheticItalic ? bounds.height * 0.28 : 0.0)) * CGFloat(clampedScale))) + padPx
        let minPxY = Int(floor(bounds.minY * CGFloat(clampedScale))) - padPx
        let maxPxY = Int(ceil(bounds.maxY * CGFloat(clampedScale))) + padPx

        let wPx = max(1, min(256, maxPxX - minPxX))
        let hPx = max(1, min(256, maxPxY - minPxY))

        let targetAtlas: MTLTexture?
        let allocated: (Int, Int)?
        if isColor {
            targetAtlas = colorAtlas
            allocated = colorShelf.allocate(w: wPx, h: hPx) ?? {
                evictOldEntries(colorOnly: true, currentGen: generation)
                return colorShelf.allocate(w: wPx, h: hPx)
            }()
        } else {
            targetAtlas = monoAtlas
            allocated = monoShelf.allocate(w: wPx, h: hPx) ?? {
                evictOldEntries(colorOnly: false, currentGen: generation)
                return monoShelf.allocate(w: wPx, h: hPx)
            }()
        }

        guard let atlas = targetAtlas, let (ax, ay) = allocated else {
            return nil
        }

        if isColor {
            var buf = [UInt8](repeating: 0, count: wPx * hPx * 4)
            guard let cs = CGColorSpace(name: CGColorSpace.sRGB),
                  let ctx = CGContext(
                    data: &buf,
                    width: wPx,
                    height: hPx,
                    bitsPerComponent: 8,
                    bytesPerRow: wPx * 4,
                    space: cs,
                    bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
                  )
            else { return nil }
            ctx.scaleBy(x: CGFloat(clampedScale), y: CGFloat(clampedScale))
            var pos = CGPoint(
                x: -CGFloat(minPxX) / CGFloat(clampedScale) + subpixelShiftPt,
                y: -CGFloat(minPxY) / CGFloat(clampedScale)
            )
            CTFontDrawGlyphs(ctFont, &glyph, &pos, 1, ctx)
            atlas.replace(
                region: MTLRegionMake2D(ax, ay, wPx, hPx),
                mipmapLevel: 0,
                withBytes: buf,
                bytesPerRow: wPx * 4
            )
        } else {
            var buf = [UInt8](repeating: 0, count: wPx * hPx)
            guard let cs = CGColorSpace(name: CGColorSpace.linearGray),
                  let ctx = CGContext(
                    data: &buf,
                    width: wPx,
                    height: hPx,
                    bitsPerComponent: 8,
                    bytesPerRow: wPx,
                    space: cs,
                    bitmapInfo: CGImageAlphaInfo.none.rawValue
                  )
            else { return nil }
            ctx.setShouldAntialias(!noAntialias)
            ctx.setAllowsFontSubpixelPositioning(!noAntialias)
            ctx.setShouldSubpixelPositionFonts(!noAntialias)
            ctx.setAllowsFontSmoothing(!noAntialias)
            ctx.setShouldSmoothFonts(!noAntialias)
            ctx.setFillColor(gray: 1.0, alpha: 1.0)
            ctx.scaleBy(x: CGFloat(clampedScale), y: CGFloat(clampedScale))
            if syntheticItalic {
                ctx.concatenate(CGAffineTransform(a: 1.0, b: 0.0, c: 0.25, d: 1.0, tx: 0.0, ty: 0.0))
            }
            if syntheticBold && !noAntialias {
                ctx.setTextDrawingMode(.fillStroke)
                ctx.setLineWidth(max(0.4, CGFloat(fontSizePt) * 0.025))
                ctx.setStrokeColor(gray: 1.0, alpha: 1.0)
            }
            var pos = CGPoint(
                x: -CGFloat(minPxX) / CGFloat(clampedScale) + subpixelShiftPt,
                y: -CGFloat(minPxY) / CGFloat(clampedScale)
            )
            CTFontDrawGlyphs(ctFont, &glyph, &pos, 1, ctx)
            atlas.replace(
                region: MTLRegionMake2D(ax, ay, wPx, hPx),
                mipmapLevel: 0,
                withBytes: buf,
                bytesPerRow: wPx
            )
        }

        let invW = 1.0 / Float(atlasDim)
        let invH = 1.0 / Float(atlasDim)
        // Top-down Metal UV mapping: CoreGraphics row 0 sits at bottom of buffer (minY -> y = hPx),
        // which in Metal texture coordinates (top = 0) places glyph top at row 0 of the flipped CGContext.
        // Because CGContext y=0 is bottom, row `hPx - 1` is top in CG coords -> ay in MTLTexture.
        let uv = SIMD4<Float>(
            Float(ax) * invW,
            Float(ay) * invH,
            Float(ax + wPx) * invW,
            Float(ay + hPx) * invH
        )
        // In screen top-down pixels relative to baseline:
        // CT glyph top relative to baseline is +maxPxY above baseline => screen offset y = -maxPxY.
        let entry = AtlasGlyphEntry(
            atlasKind: isColor ? 1 : 0,
            uvRect: uv,
            bearingPx: SIMD2<Float>(Float(minPxX), Float(-maxPxY)),
            sizePx: SIMD2<Float>(Float(wPx), Float(hPx)),
            lastUsedGen: generation
        )
        glyphCache[key] = entry
        return entry
    }

    private func evictOldEntries(colorOnly: Bool, currentGen: UInt64) {
        let kind: UInt32 = colorOnly ? 1 : 0
        if colorOnly {
            colorShelf.reset()
            if let old = colorAtlas {
                retiredAtlases.append(old)
            }
            if let device {
                colorAtlas = makeAtlasTexture(device: device, pixelFormat: .bgra8Unorm_srgb, label: "FemacsColorGlyphAtlas")
            }
        } else {
            monoShelf.reset()
            if let old = monoAtlas {
                retiredAtlases.append(old)
            }
            if let device {
                monoAtlas = makeAtlasTexture(device: device, pixelFormat: .r8Unorm, label: "FemacsMonoGlyphAtlas")
            }
        }
        if retiredAtlases.count > 6 {
            let excess = retiredAtlases.count - 6
            for i in 0..<excess {
                residencySet?.removeAllocation(retiredAtlases[i])
            }
            residencySet?.commit()
            retiredAtlases.removeFirst(excess)
        }
        evictionCount += 1
        // Reset cache entries for the swapped atlas so missing glyphs re-populate onto the fresh texture.
        glyphCache = glyphCache.filter { $0.value.atlasKind != kind }
    }
}
