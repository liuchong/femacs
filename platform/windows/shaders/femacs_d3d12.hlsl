// HLSL Shader Model 6.x instanced pipelines for Direct3D 12 + DirectComposition (`C20`).

cbuffer ViewportUniforms : register(b0) {
    float2 viewport_pt;
    float2 viewport_px;
    float scale_factor;
    float edr_headroom;
    float4 clip_pt;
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
    uint2 resource_id;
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

StructuredBuffer<QuadPrimitiveGPU> Quads : register(t0);
StructuredBuffer<GlyphDrawInstanceGPU> Glyphs : register(t1);
Texture2D<float4> AuxTex : register(t2);
SamplerState LinearSampler : register(s0);

struct QuadVSOut {
    float4 position : SV_Position;
    float2 local_px : TEXCOORD0;
    float2 size_px : TEXCOORD1;
    float2 uv : TEXCOORD2;
    float4 rgba : COLOR0;
    float4 clip_px : TEXCOORD3;
    float corner_radius : TEXCOORD4;
    nointerpolation uint kind : TEXCOORD5;
    float4 params : TEXCOORD6;
};

float2 UnitQuadCorner(uint vid) {
    switch (vid) {
        case 0: return float2(0.0, 0.0);
        case 1: return float2(1.0, 0.0);
        case 2: return float2(0.0, 1.0);
        case 3: return float2(1.0, 0.0);
        case 4: return float2(1.0, 1.0);
        default: return float2(0.0, 1.0);
    }
}

float4 PxToNdc(float2 pos_px) {
    float2 ndc = float2((pos_px.x / max(viewport_px.x, 1.0)) * 2.0 - 1.0,
                        1.0 - (pos_px.y / max(viewport_px.y, 1.0)) * 2.0);
    return float4(ndc, 0.0, 1.0);
}

QuadVSOut QuadVS(uint vid : SV_VertexID, uint iid : SV_InstanceID) {
    QuadPrimitiveGPU q = Quads[iid];
    float2 c = UnitQuadCorner(vid);
    float s = max(scale_factor, 1.0);
    float2 origin_px = float2(q.x, q.y) * s;
    float2 size_px = max(float2(q.w, q.h) * s, float2(0.0, 0.0));
    float2 pos_px = origin_px + c * size_px;

    QuadVSOut o;
    o.position = PxToNdc(pos_px);
    o.local_px = c * size_px;
    o.size_px = size_px;
    o.uv = c;
    o.rgba = q.rgba;
    o.clip_px = (q.clip_w > 0.0 && q.clip_h > 0.0)
        ? float4(q.clip_x, q.clip_y, q.clip_x + q.clip_w, q.clip_y + q.clip_h) * s
        : float4(-1e6, -1e6, 1e6, 1e6);
    o.corner_radius = q.corner_radius * s;
    o.kind = q.kind;
    o.params = float4(q.p0 * s, q.p1 * s, q.p2, 0.0);
    return o;
}

float4 QuadPS(QuadVSOut i) : SV_Target {
    if (i.position.x < i.clip_px.x || i.position.x >= i.clip_px.z ||
        i.position.y < i.clip_px.y || i.position.y >= i.clip_px.w) {
        discard;
    }
    if (i.kind == 2 && i.params.x > 0.0) {
        float stroke = i.params.x;
        bool on_edge = (i.local_px.x < stroke) || (i.local_px.x >= i.size_px.x - stroke) ||
                       (i.local_px.y < stroke) || (i.local_px.y >= i.size_px.y - stroke);
        if (!on_edge) discard;
        return i.rgba;
    }
    if (i.kind == 7) {
        return AuxTex.Sample(LinearSampler, i.uv);
    }
    if (i.kind == 8) {
        return float4(i.rgba.rgb, i.rgba.a * AuxTex.Sample(LinearSampler, i.uv).r);
    }
    if (i.corner_radius > 0.0) {
        float2 half_size = i.size_px * 0.5;
        float2 p = i.local_px - half_size;
        float r = min(i.corner_radius, min(half_size.x, half_size.y));
        float2 d = abs(p) - (half_size - r);
        float dist = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
        float aa = saturate(0.5 - dist);
        if (aa <= 0.0) discard;
        return float4(i.rgba.rgb, i.rgba.a * aa);
    }
    return i.rgba;
}

float4 UndercurlPS(QuadVSOut i) : SV_Target {
    if (i.position.x < i.clip_px.x || i.position.x >= i.clip_px.z ||
        i.position.y < i.clip_px.y || i.position.y >= i.clip_px.w) {
        discard;
    }
    float wave_h = max(i.size_px.y, 2.0);
    float mid_y = wave_h * 0.5;
    float amp = max(wave_h * 0.34, 0.75);
    float period = max(i.params.x, wave_h * 1.8);
    float thickness = max(i.params.y, 1.0);
    float phase = (i.local_px.x / period) * 6.283185307;
    float curve_y = mid_y + amp * sin(phase);
    float slope = amp * (6.283185307 / period) * cos(phase);
    float dist = abs(i.local_px.y - curve_y) * rsqrt(1.0 + slope * slope);
    float alpha = saturate((thickness * 0.5 + 0.65) - dist);
    if (alpha <= 0.001) discard;
    return float4(i.rgba.rgb, i.rgba.a * alpha);
}

struct GlyphVSOut {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
    float4 rgba : COLOR0;
    float4 clip_px : TEXCOORD1;
    nointerpolation uint atlas_kind : TEXCOORD2;
};

GlyphVSOut GlyphVS(uint vid : SV_VertexID, uint iid : SV_InstanceID) {
    GlyphDrawInstanceGPU g = Glyphs[iid];
    float2 c = UnitQuadCorner(vid);
    float2 pos_px = g.dst_rect_px.xy + c * g.dst_rect_px.zw;

    GlyphVSOut o;
    o.position = PxToNdc(pos_px);
    o.uv = lerp(g.uv_rect.xy, g.uv_rect.zw, c);
    o.rgba = g.rgba;
    float s = max(scale_factor, 1.0);
    o.clip_px = (clip_pt.z > 0.0 && clip_pt.w > 0.0)
        ? float4(clip_pt.x, clip_pt.y, clip_pt.x + clip_pt.z, clip_pt.y + clip_pt.w) * s
        : float4(-1e6, -1e6, 1e6, 1e6);
    o.atlas_kind = g.atlas_kind;
    return o;
}

float4 GlyphMonoPS(GlyphVSOut i) : SV_Target {
    if (i.position.x < i.clip_px.x || i.position.x >= i.clip_px.z ||
        i.position.y < i.clip_px.y || i.position.y >= i.clip_px.w) {
        discard;
    }
    float cov = AuxTex.Sample(LinearSampler, i.uv).r;
    if (cov <= 0.001) discard;
    return float4(i.rgba.rgb, i.rgba.a * pow(cov, 0.88));
}

float4 GlyphColorPS(GlyphVSOut i) : SV_Target {
    if (i.position.x < i.clip_px.x || i.position.x >= i.clip_px.z ||
        i.position.y < i.clip_px.y || i.position.y >= i.clip_px.w) {
        discard;
    }
    float4 texel = AuxTex.Sample(LinearSampler, i.uv);
    return float4(texel.rgb, texel.a * i.rgba.a);
}
