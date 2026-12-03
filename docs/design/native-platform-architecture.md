# FEmacs Native Multi-Platform & Core Performance Architecture

## 1. Architecture Positioning & Non-Negotiable Principles

FEmacs pursues uncompromising runtime speed, input responsiveness, and visual fidelity across every target platform through a **single-core, platform-native** architecture:

- **Unified High-Speed Rust Core + 100% Native Platform Frontends**: Core buffer storage, text indexing, Lisp execution, garbage collection, concurrency, networking, codecs, and UI scene generation live in Rust; each OS frontend uses its first-tier native UI framework, GPU API, typography engine, and IME bridge directly, with zero cross-platform rendering compromise layers.
- **100% Observable Lisp & Data Compatibility**: Every architectural replacement preserves Lisp primitive semantics, buffer/marker/overlay/text-property invariants, undo boundaries, `.el`/`.elc` bytecode compatibility, SQLite/image/crypto behavior, and terminal/GUI user workflows.
- **Clean Architecture Without Legacy Dual Paths**: Each subsystem cuts cleanly to the target design in complete batches—no internal version tags, parallel legacy/new compatibility shims, or silent half-migrations.
- **Strict Workspace Crate Isolation**: Standalone language crates (`lisp-vm`, `lisp-std`, `lisp`, `elisp`) remain strictly isolated from editor UI, rendering ABI, and OS frontend toolchains; editor-specific rendering contracts live in `crates/femacs-render-abi`, modern terminal rendering in `crates/femacs-tty`, and OS shells under `platform/*`.

```
  ┌─────────────────────────────────────────────────────────────────────┐
  │               Native OS & Modern Terminal Frontends                 │
  │  macOS: SwiftUI Liquid Glass + thin AppKit/IME + Metal 4 + CoreText │
  │  Linux: Pure-Rust Wayland + Vulkan 1.3+ + HarfBuzz/FreeType         │
  │  Windows: WinUI 3 + thin Win32/TSF + Direct3D 12 + DirectWrite      │
  │  Android: Jetpack Compose + SurfaceView/Choreographer + Vulkan 1.3  │
  │  Terminal: femacs-tty (DEC 2026 sync, CSI u keys, TrueColor, Sixel) │
  └───────────────▲───────────────────────────────────────┬─────────────┘
                  │ Double-Buffered Display List          │ Lock-Free
                  │ (RenderFrameSnapshot C-ABI arena)     │ Input/IME
                  │                                       ▼
  ┌───────────────┴─────────────────────────────────────────────────────┐
  │                 Render & Input Bridge (`femacs-render-abi`)         │
  │     `DamageRect` / `WindowSurface` / `QuadPrimitive` / `GlyphRun`   │
  └───────────────▲───────────────────────────────────────┬─────────────┘
                  │                                       │
  ┌───────────────┴───────────────────────────────────────▼─────────────┐
  │                 Shared Rust Editor Core (`femacs-host` + `lisp-vm`) │
  │  • Rope / SumTree + NEON/AVX2 SIMD Buffer & Search Engine           │
  │  • Direct-Threaded Bytecode VM + Cranelift Tiered JIT / AOT         │
  │  • Generational Nursery + Incremental/Concurrent Tri-Color GC       │
  │  • No-GIL `isolate_vm` Workers (Tree-sitter, LSP, Search, AOT)      │
  │  • Pure-Rust Runtime Stack (`rustls`, codecs, `moxcms`, XML/HTML)   │
  └─────────────────────────────────────────────────────────────────────┘
```

---

## 2. Unified Rust-to-Native Render Bridge (`crates/femacs-render-abi`)

The traditional per-glyph immediate-mode draw callbacks (`update_frame` and platform-specific `redisplay_interface` hooks in `dispnew.rs` / `xdisp.rs`) are replaced by an explicit, data-oriented **Display List & Input Channel** boundary across a pure `#[repr(C)]` ABI.

### 2.1 Immutable Double-Buffered Display List (`RenderFrameSnapshot`)

On each display cycle, the Lisp core produces a self-contained immutable frame arena consumed asynchronously by the platform GPU thread at VSync without blocking Lisp execution:

| Component | Key Fields & Contents | Purpose |
| --- | --- | --- |
| `FrameHeader` | `frame_id`, `generation`, `viewport_px`, `scale_factor`, `color_space` (`Srgb \| DisplayP3 \| ExtendedLinearDisplayP3 \| Hdr10Pq`), `background_rgba`, `edr_headroom` | Surface geometry, wide-gamut/HDR target, monotonicity guard |
| `DamageRect` slice | `x`, `y`, `width`, `height` (physical pixels), `flags` | Partial redraw and scissor optimization when scrolling is inactive |
| `WindowSurface` slice | `window_id`, `clip_rect`, `left_fringe`, `right_fringe`, `divider_quad`, `scroll_offset_px`, `overlay_flags` | Window-level clipping, subpixel smooth scrolling, overlays/popups |
| `QuadPrimitive` slice | `rect`, `corner_radius`, `rgba_linear`, `kind` (`Background \| Selection \| Border \| Cursor \| Underline \| Undercurl \| Strikethrough \| Image`), `param0..param3` | Instanced rectangles, cursors, inline images, and analytical SDF decorations |
| `GlyphRun` + `GlyphInstance` | `FontId`, linear RGBA color, shaping flags, packed `(glyph_id, pos_x, pos_y, advance_x, subpixel_bin, cluster_flags)` | Pre-shaped glyph batches indexed into platform GPU glyph atlases |
| `ChromeState` | Title string slices, `dirty_flag`, `tab_bar_items`, `menu_model`, `toolbar_actions`, `minibuffer_hud`, `echo_status` | Native window chrome, tabs, menus, and HUD state |

### 2.2 Reverse Lock-Free Input & IME Channel (`InputEventQueue`)

Native frontends push timestamped events (`timestamp_ns`) into a lock-free SPSC ring buffer consumed by the editor event loop:

- **Keyboard Events**: Hardware physical scancode, resolved logical key/character, modifier bitmask, repeat flag, dead-key state.
- **IME Composition Events**: Non-blocking `preedit` UTF-8 text, `selected_range`, `commit` text, and `ImeCandidateQuery` reading the active cursor anchor rectangle (`x, y, width, height`) atomically from the latest `RenderFrameSnapshot`.
- **Pointer, Gesture & Scroll**: High-precision trackpad momentum deltas (`scroll_delta_px`, phase `Began | Changed | Ended | Momentum`), pinch/magnify, mouse/stylus buttons, pressure, drag-and-drop URIs/payloads.
- **Environment Notifications**: Display refresh rate / ProMotion changes, backing scale factor changes, wide-gamut / EDR headroom updates, system light/dark appearance changes, clipboard ownership/content updates.

### 2.3 Memory Ownership & Concurrency Invariants

- Rust allocates `RenderFrameSnapshot` payloads inside generation-tagged arenas behind C-ABI `femacs_render_snapshot_retain` / `femacs_render_snapshot_release` reference counts.
- Platform render threads hold only immutable shared views (`*const RenderFrameSnapshot`) for the active frame; Lisp mutates the back arena cleanly without cross-thread locks during VSync presentation.
- Font descriptors are interned as stable `FontId` handles; glyph shaping queries cross once at font resolution/shaping boundaries rather than per frame.

---

## 3. Native Platform Frontend Architectures

### 3.1 macOS (macOS 26+ Native Stack — Priority 1)

- **UI Chrome (Swift 6 + SwiftUI Liquid Glass)**:
  - `FemacsApp`, `@Observable` `WorkspaceChromeStore`, `LiquidGlassChromeView` using native `.glassEffect()` and `GlassEffectContainer` for toolbars, tabs, sidebars, inspectors, command palette, and echo/minibuffer surfaces.
  - Native SwiftUI `WebView` replaces the legacy web widget layer.
- **Thin AppKit Input, IME & Surface Bridge (~500 lines)**:
  - `FemacsMetalView` (`NSViewRepresentable` wrapping a single minimal `NSView + NSTextInputClient`) owns keyboard dispatch, CJK/dead-key IME preedit & candidate anchoring, trackpad momentum, drag-and-drop, and `NSPasteboard`.
  - Hosts `CAMetalLayer` configured for Display P3 / extended-range `rgba16Float` (`EDR` headroom aware) with `presentsWithTransaction = true` during live window resize so frame borders never lag or flash blank edges.
  - Paced via `NSView.displayLink(target:selector:)` locked to adaptive ProMotion 120Hz VSync (`8.33 ms` frame budget).
- **Metal 4 Instanced Render Engine**:
  - Uses `MTL4CommandQueue`, `MTL4CommandBuffer`, `MTL4CommandAllocator`, `MTL4RenderCommandEncoder`, `MTL4ArgumentTable`, and `MTLResidencySet` with instanced draw calls across four dedicated pipelines (`quad`, monochrome/subpixel-LCD/BGRA-color `glyph`, analytical SDF `undercurl`, and `image` blit).
  - Precompiled offline `.metallib` shaders shipped inside the `.app` bundle resources.
- **CoreText -> Metal Glyph Atlas**:
  - Shapes runs via `CTFont` / `CTLine` / `CTTypesetter`, caches 4x horizontal subpixel phase bins in shelf-allocated `MTLTexture` atlases with LRU eviction, performs gamma-correct linear-light alpha/LCD blending on GPU, and renders color emoji/vector glyphs in a dedicated `BGRA8Unorm_sRGB` atlas—completely eliminating per-frame `CGContext` CPU rasterization.
- **Packaging & Legacy Retirement**:
  - Layered app icon (`Fe.icon`) compiled via `actool` into `Assets.car`.
  - Removes the legacy 39,348-line `ns*.swift` / `macfont.swift` stack, removes `Carbon` framework linkage, and retires legacy C-header export scanning once acceptance passes.

### 3.2 Linux (Pure-Rust Native Wayland + Vulkan 1.3+)

- **Wayland Protocol Integration**: Direct pure-Rust Wayland client (`wayland-client`) implementing `xdg-shell`, `xdg-decoration`, `text-input-v3` (CJK IME), `fractional-scale-v1`, `wp-presentation-time` (frame timing feedback), `wp-color-management-v1`, clipboard/primary selection, and `xdg-activation`.
- **Vulkan 1.3+ Pipeline**: `ash` with dynamic rendering (`VK_KHR_dynamic_rendering`), timeline semaphores, `MAILBOX` / `FIFO_RELAXED` low-latency swapchain selection, wide-gamut / HDR swapchain formats when supported, and instanced glyph/quad/SDF pipelines mirroring the Metal shader semantics.
- **Text Shaping & Rasterization**: HarfBuzz + FreeType subpixel/grayscale rasterization uploaded to Vulkan device-local glyph atlas images.

### 3.3 Windows (WinUI 3 + Direct3D 12 + DirectComposition + DirectWrite)

- **Chrome**: Native WinUI 3 shell providing Windows 11 Mica / Acrylic backdrops, tabs, command surfaces, and system title-bar integration.
- **Thin Win32 + TSF Bridge**: Hosted swapchain panel handling raw keyboard events (`WM_INPUT` / scan codes), high-precision pointer/wheel messages, and Text Services Framework (TSF) IME composition.
- **Direct3D 12 + DirectComposition**: Waitable low-latency swapchain (`DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT`), VRR/tearing support when available, scRGB 16-bit float HDR composition, and HLSL Shader Model 6.x instanced pipelines.
- **Typography**: DirectWrite ClearType subpixel rendering, font fallback, and COLRv1 color glyph rasterization cached in D3D12 glyph atlas textures.

### 3.4 Android (Kotlin + Jetpack Compose + Vulkan 1.3)

- **UI Chrome & Input**: Kotlin + Jetpack Compose (Material 3) chrome (`ModalBottomSheet`, adaptive toolbars, external keyboard shortcut bar) paired with a thin `SurfaceView` / `InputConnection` bridge supporting soft keyboards, Gboard/CJK IME, hardware keyboards, and stylus input.
- **Vulkan 1.3 Rendering**: `ASurfaceControl` / `ANativeWindow` Vulkan swapchain synchronized to `Choreographer` vsync callbacks (120Hz LTPO displays) calling into the shared `ash` Vulkan renderer compiled via Android NDK, with HarfBuzz + FreeType glyph atlases.

### 3.5 Modern Terminal (`crates/femacs-tty`)

- Replaces `-lncurses` dependency with a pure-Rust terminfo parser and high-throughput buffered ANSI/OSC writer:
  - **DEC Mode 2026** (`?2026h` / `?2026l`) synchronized output frames to eliminate screen tearing.
  - **CSI u** progressive keyboard protocol (`push`/`pop` enhancement flags) for unambiguous modifier and release events.
  - **24-bit TrueColor** (`SGR 38;2` / `48;2`), styled & colored **undercurls** (`SGR 4:3`, `SGR 58;2`).
  - **APC & Sixel** inline graphics protocol support for image previews inside capable terminals.
  - **OSC 52** bidirectional clipboard and **OSC 8** hyperlinks.

---

## 4. Zero-C-Dylib Editor Runtime Stack

Standalone Lisp crates already run 100% C-free. The editor host eliminates external C dynamic libraries packaged inside bundles or dynamically linked via `pkg-config`:

| Capability | Retired C Library | Pure-Rust Replacement | Notes |
| --- | --- | --- | --- |
| TLS / Crypto | `gnutls` | `rustls` + OS trust store + pure-Rust cipher suites | Preserves `gnutls-*` Lisp API & certificate verification semantics |
| Raster & Vector Images | `libpng`, `libjpeg`, `libwebp`, `librsvg`, `libgif` | `png`, `zune-jpeg`, `image-webp`, `resvg`, `gif` | Zero staged `.dylib` image libraries in `Frameworks/` |
| Color Management | `lcms2` | `moxcms` (SIMD ICC / color transform) | Preserves CIE Delta-E / ICC profile Lisp primitives |
| XML / HTML DOM | `libxml2` | `roxmltree` + `html5ever` | Preserves `libxml-parse-xml-region` & `libxml-parse-html-region` DOM |
| Compression | System `-lz` | `zlib-rs` / `flate2` (Rust backend) | Preserves zlib inflate/deflate primitives & `.pdmp` integrity |
| Terminal Capabilities | `-lncurses` | Pure-Rust terminfo + ANSI state machine | Implemented inside `crates/femacs-tty` |

**Compatibility-Gated Exceptions**:

- **SQLite**: Any change away from the standard SQLite ABI is gated on 100% SQLite 3 binary file-format parity, transactional locking parity, and full ERT suite pass; until proven equivalent, database behavior remains strictly guarded.
- **Tree-sitter**: Migrates from staged dynamic `libtree-sitter` to the native Rust `tree-sitter` runtime supporting grammar ABI 15+, executing incremental parses off the UI thread.

---

## 5. Shared Rust Core Extreme-Performance Architecture (`crates/lisp-vm`)

### 5.1 Rope / SumTree + SIMD Buffer & Search Engine

- Replaces the contiguous gap buffer with a persistent **B-tree Rope / SumTree** whose internal nodes aggregate `(byte_len, char_len, line_breaks, utf16_len)` summaries:
  - **`O(log N)`** insertion, deletion, byte/char conversion, line-number seek, and UTF-16 offset mapping (LSP & native IME alignment) even on 100MB+ files.
  - **`O(1)` immutable snapshot cloning** (persistent structural sharing) so background Tree-sitter parsers, LSP indexers, and regex searches read live buffers lock-free without copying text.
- **NEON / AVX2 SIMD Scanners**: Vectorized byte search, newline counting, UTF-8 boundary validation, and indentation scanning operating directly on Rope leaf chunks.
- **100% Semantic Fidelity**: Preserves all buffer markers (`Lisp_Marker`), overlays, text properties (`INTERVAL`), undo lists, narrowing bounds, and unibyte/multibyte buffer representations.

### 5.2 Bytecode VM Acceleration & Pure-Rust Cranelift Tiered JIT/AOT

- **Interpreter & Bytecode Tier**:
  - Direct-threaded or jump-table VM dispatch, polymorphic inline symbol/function caches, unboxed fixnum fast paths, and fused superinstructions for common Lisp idioms.
- **Pure-Rust Cranelift Tier (`cranelift-jit` + `cranelift-object`)**:
  - **Tier 1 (Hot JIT)**: Compiles hot bytecode functions on-demand in memory with zero external C compiler (`libgccjit` retired completely).
  - **Tier 2 (Background AOT)**: Compiles `.el` / `.elc` units cleanly in worker isolates into portable cached native code modules while respecting strict `.eln` / Lisp ABI unwind & stack-rooting contracts.

### 5.3 Generational Nursery + Incremental/Concurrent Low-Latency GC

- **Generational Bump-Allocated Nursery**: Fast thread-local / VM-local nursery collection targets `< 0.3 ms` P99 minor pauses for ephemeral cons/string/vector churn during scrolling and completion.
- **Tri-Color Write-Barrier Incremental & Concurrent Major GC**:
  - Major collection runs concurrently or in VSync-budgeted micro-slices (`< 1 ms` P99 UI pause) using explicit generational/SATB write barriers across Lisp mutation points.
- **Multi-Axis Verification**: Benchmarks report interactive latency (frame-time P50/P95/P99/max, GC pause P50/P95/P99/max), batch throughput (compile/load duration), and memory footprint (live heap & RSS) independently without hiding regressions behind single averages.

### 5.4 No-GIL Multi-Core Editor Workers (`isolate_vm`)

- Extends `ConcurrencyMode::NoGil` from the standalone runtime into the editor host (`crates/femacs-host` + `crates/lisp-vm/src/host_runtime.rs`):
  - Isolated worker threads execute Tree-sitter incremental parsing, LSP diagnostics/tokenization, Cranelift background AOT compilation, and multi-file search concurrently over immutable Rope snapshots and MPMC channels.
  - Only lightweight committed results (syntax highlight intervals, diagnostic overlays, pre-indexed search matches) apply atomically back on the UI/editor thread with generation checks against stale edits.

---

## 6. Performance Targets & Verification Boundaries

### 6.1 Quantitative Engineering Targets

| Axis | Target | Scope |
| --- | --- | --- |
| Frame Pacing | `<= 8.33 ms` P99 (120Hz ProMotion / LTPO), `<= 4.16 ms` target on 240Hz desktop panels | Typing, smooth scroll, window resize, theme switches |
| Key-to-Photon Latency | `< 1` display frame from OS key event to presented swapchain buffer | Direct input channel + immediate damage frame submit |
| Major / Minor GC UI Stall | `< 0.3 ms` minor P99, `< 1.0 ms` major UI-thread P99 | Interactive editing + completion + Tree-sitter active |
| Large-File Editing & Jump | `0` dropped frames on `>= 100 MiB` buffer scroll/edit/goto-line | Rope SumTree + partial GPU damage + viewport-only shaping |
| Cold / Warm Startup | Sub-`50 ms` headless/terminal warm `.pdmp`; sub-`120 ms` GUI first frame | Zero external C dylib dlopen overhead + offline `.metallib`/`.spv` |

### 6.2 Build Pipeline & Multi-Tier Truthfulness

- `femacs-build` and `cargo x` coordinate shader compilation (`.metal` -> `.metallib`, `.hlsl`/`.slang`/`.spv`), icon asset packaging (`Fe.icon` -> `Assets.car`), Swift/Rust/Kotlin linkage, and `.app` bundle validation.
- **Strict Verification Boundaries**:
  - **Static Gates**: `check-own-voice.el`, `check-crate-boundaries.el`, `check-unsafe-boundary.el`, `cargo check`/`clippy`, zero unintended path leakage.
  - **Local Headless & CLI Acceptance**: Full ERT suite, `.pdmp` round-trips, Cranelift JIT/AOT parity, GC stress tests, Rope/SIMD fuzz & parity, pure-Rust TLS/image/XML/color parity, modern PTY terminal tests.
  - **macOS Real GUI Verification**: Executed directly on Apple Silicon hardware (`120Hz` frame pacing capture, live resize, CJK IME composition/candidate anchoring, Display P3/EDR, ProMotion scroll, `.app` `codesign` & launch verification).
  - **Cross-Platform Non-macOS Verification**: Cross-compilation and shared Rust shader/ABI unit suites run on the primary build host; runtime frame pacing, IME, and swapchain acceptance for Linux Wayland+Vulkan, Windows WinUI 3+D3D12, and Android Vulkan are valid **only** when executed on their respective physical OS/GPU environments and are never inferred from macOS results alone.
