#include <metal_stdlib>
using namespace metal;

struct ViewportUniforms {
    float2 viewport_pt;
    float2 viewport_px;
    float scale_factor;
    float edr_headroom;
    float _pad0;
    float _pad1;
};

struct QuadPrimitiveGPU {
    float4 rgba;
    float x;
    float y;
    float w;
    float h;
    float clip_x;
    float clip_y;
    float clip_w;
    float clip_h;
    float corner_radius;
    float p0;
    float p1;
    float p2;
    ulong resource_id;
    uint kind;
    uint flags;
};

struct GlyphDrawInstanceGPU {
    float4 dst_rect_px;
    float4 uv_rect;
    float4 rgba;
    uint atlas_kind;
    uint flags;
    float2 _pad;
};

struct QuadOut {
    float4 position [[position]];
    float2 local_px;
    float2 size_px;
    float2 uv;
    float4 rgba;
    float4 clip_px;
    float corner_radius;
    uint kind;
    float4 params;
};

static inline float4 px_to_ndc(float2 pos_px, float2 viewport_px) {
    float2 ndc = float2((pos_px.x / max(viewport_px.x, 1.0f)) * 2.0f - 1.0f,
                        1.0f - (pos_px.y / max(viewport_px.y, 1.0f)) * 2.0f);
    return float4(ndc, 0.0f, 1.0f);
}

static inline float2 unit_quad_corner(uint vid) {
    switch (vid) {
        case 0: return float2(0.0f, 0.0f);
        case 1: return float2(1.0f, 0.0f);
        case 2: return float2(0.0f, 1.0f);
        case 3: return float2(1.0f, 0.0f);
        case 4: return float2(1.0f, 1.0f);
        default: return float2(0.0f, 1.0f);
    }
}

vertex QuadOut quad_vertex(
    uint vid [[vertex_id]],
    uint iid [[instance_id]],
    constant ViewportUniforms &uni [[buffer(0)]],
    const device QuadPrimitiveGPU *quads [[buffer(1)]]
) {
    const device QuadPrimitiveGPU &q = quads[iid];
    float2 c = unit_quad_corner(vid);
    float s = max(uni.scale_factor, 1.0f);
    float2 origin_px = float2(q.x, q.y) * s;
    float2 size_px = max(float2(q.w, q.h) * s, float2(0.0f));
    float2 pos_px = origin_px + c * size_px;

    QuadOut out;
    out.position = px_to_ndc(pos_px, uni.viewport_px);
    out.local_px = c * size_px;
    out.size_px = size_px;
    out.uv = c;
    out.rgba = q.rgba;
    if (q.clip_w > 0.0f && q.clip_h > 0.0f) {
        out.clip_px = float4(q.clip_x, q.clip_y, q.clip_x + q.clip_w, q.clip_y + q.clip_h) * s;
    } else {
        out.clip_px = float4(-1e6f, -1e6f, 1e6f, 1e6f);
    }
    out.corner_radius = q.corner_radius * s;
    out.kind = q.kind;
    out.params = float4(q.p0 * s, q.p1 * s, q.p2, 0.0f);
    return out;
}

fragment float4 quad_fragment(
    QuadOut in [[stage_in]],
    texture2d<float, access::sample> aux_tex [[texture(0)]]
) {
    float2 frag_px = in.position.xy;
    if (frag_px.x < in.clip_px.x || frag_px.x >= in.clip_px.z ||
        frag_px.y < in.clip_px.y || frag_px.y >= in.clip_px.w) {
        discard_fragment();
    }

    // Hollow box border (kind == 2, flags/p0 > 0 triggers hollow stroke)
    if (in.kind == 2 && in.params.x > 0.0f) {
        float stroke = in.params.x;
        bool on_edge = (in.local_px.x < stroke) || (in.local_px.x >= in.size_px.x - stroke) ||
                       (in.local_px.y < stroke) || (in.local_px.y >= in.size_px.y - stroke);
        if (!on_edge) {
            discard_fragment();
        }
        return in.rgba;
    }

    // Inline raster/vector image blit (kind == 7)
    if (in.kind == 7) {
        constexpr sampler linear_sampler(address::clamp_to_edge, filter::linear);
        return aux_tex.sample(linear_sampler, in.uv);
    }

    // Fringe alpha mask (kind == 8)
    if (in.kind == 8) {
        constexpr sampler nearest_sampler(address::clamp_to_edge, filter::nearest);
        float mask = aux_tex.sample(nearest_sampler, in.uv).r;
        return float4(in.rgba.rgb, in.rgba.a * mask);
    }

    // Rounded-corner SDF quad support
    if (in.corner_radius > 0.0f) {
        float2 half_size = in.size_px * 0.5f;
        float2 p = in.local_px - half_size;
        float r = min(in.corner_radius, min(half_size.x, half_size.y));
        float2 d = abs(p) - (half_size - r);
        float dist = length(max(d, 0.0f)) + min(max(d.x, d.y), 0.0f) - r;
        float aa = saturate(0.5f - dist);
        if (aa <= 0.0f) {
            discard_fragment();
        }
        return float4(in.rgba.rgb, in.rgba.a * aa);
    }

    return in.rgba;
}

fragment float4 undercurl_fragment(QuadOut in [[stage_in]]) {
    float2 frag_px = in.position.xy;
    if (frag_px.x < in.clip_px.x || frag_px.x >= in.clip_px.z ||
        frag_px.y < in.clip_px.y || frag_px.y >= in.clip_px.w) {
        discard_fragment();
    }

    float wave_h = max(in.size_px.y, 2.0f);
    float mid_y = wave_h * 0.5f;
    float amp = max(wave_h * 0.34f, 0.75f);
    float period = max(in.params.x, wave_h * 1.8f);
    float thickness = max(in.params.y, 1.0f);

    float phase = (in.local_px.x / period) * 6.283185307f;
    float curve_y = mid_y + amp * sin(phase);
    float slope = amp * (6.283185307f / period) * cos(phase);
    float dist = abs(in.local_px.y - curve_y) * rsqrt(1.0f + slope * slope);
    float alpha = saturate((thickness * 0.5f + 0.65f) - dist);
    if (alpha <= 0.001f) {
        discard_fragment();
    }
    return float4(in.rgba.rgb, in.rgba.a * alpha);
}

struct GlyphOut {
    float4 position [[position]];
    float2 uv;
    float4 rgba;
    float4 clip_px;
    uint atlas_kind;
};

vertex GlyphOut glyph_vertex(
    uint vid [[vertex_id]],
    uint iid [[instance_id]],
    constant ViewportUniforms &uni [[buffer(0)]],
    const device GlyphDrawInstanceGPU *glyphs [[buffer(1)]],
    constant float4 &clip_pt [[buffer(2)]]
) {
    const device GlyphDrawInstanceGPU &g = glyphs[iid];
    float2 c = unit_quad_corner(vid);
    float2 pos_px = g.dst_rect_px.xy + c * g.dst_rect_px.zw;
    float2 uv = mix(g.uv_rect.xy, g.uv_rect.zw, c);

    GlyphOut out;
    out.position = px_to_ndc(pos_px, uni.viewport_px);
    out.uv = uv;
    out.rgba = g.rgba;
    float s = max(uni.scale_factor, 1.0f);
    if (clip_pt.z > 0.0f && clip_pt.w > 0.0f) {
        out.clip_px = float4(clip_pt.x, clip_pt.y, clip_pt.x + clip_pt.z, clip_pt.y + clip_pt.w) * s;
    } else {
        out.clip_px = float4(-1e6f, -1e6f, 1e6f, 1e6f);
    }
    out.atlas_kind = g.atlas_kind;
    return out;
}

fragment float4 glyph_mono_fragment(
    GlyphOut in [[stage_in]],
    texture2d<float, access::sample> mono_atlas [[texture(0)]]
) {
    float2 frag_px = in.position.xy;
    if (frag_px.x < in.clip_px.x || frag_px.x >= in.clip_px.z ||
        frag_px.y < in.clip_px.y || frag_px.y >= in.clip_px.w) {
        discard_fragment();
    }
    constexpr sampler tex_sampler(address::clamp_to_edge, filter::nearest);
    float cov = mono_atlas.sample(tex_sampler, in.uv).r;
    if (cov <= 0.001f) {
        discard_fragment();
    }
    // Linear-light gamma compensation for crisp monochrome text edges on Retina panels.
    float corrected = pow(cov, 0.88f);
    return float4(in.rgba.rgb, in.rgba.a * corrected);
}

fragment float4 glyph_color_fragment(
    GlyphOut in [[stage_in]],
    texture2d<float, access::sample> color_atlas [[texture(0)]]
) {
    float2 frag_px = in.position.xy;
    if (frag_px.x < in.clip_px.x || frag_px.x >= in.clip_px.z ||
        frag_px.y < in.clip_px.y || frag_px.y >= in.clip_px.w) {
        discard_fragment();
    }
    constexpr sampler linear_sampler(address::clamp_to_edge, filter::linear);
    float4 texel = color_atlas.sample(linear_sampler, in.uv);
    return float4(texel.rgb, texel.a * in.rgba.a);
}

struct CompositeOut {
    float4 position [[position]];
    float2 uv;
};

vertex CompositeOut composite_vertex(uint vid [[vertex_id]]) {
    CompositeOut out;
    float2 pos[3] = { float2(-1.0f, -1.0f), float2(3.0f, -1.0f), float2(-1.0f, 3.0f) };
    float2 uv[3]  = { float2(0.0f, 1.0f),   float2(2.0f, 1.0f),  float2(0.0f, -1.0f) };
    out.position = float4(pos[vid], 0.0f, 1.0f);
    out.uv = uv[vid];
    return out;
}

fragment float4 composite_fragment(
    CompositeOut in [[stage_in]],
    texture2d<float, access::sample> backing [[texture(0)]]
) {
    constexpr sampler s(address::clamp_to_edge, filter::nearest);
    return backing.sample(s, in.uv);
}
