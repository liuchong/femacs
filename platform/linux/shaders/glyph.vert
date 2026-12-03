#version 450

layout(std140, set = 0, binding = 0) uniform ViewportUniforms {
    vec2 viewport_pt;
    vec2 viewport_px;
    float scale_factor;
    float edr_headroom;
    vec4 clip_pt;
} uni;

struct GlyphDrawInstanceGPU {
    vec4 dst_rect_px;
    vec4 uv_rect;
    vec4 rgba;
    uint atlas_kind;
    uint flags;
    vec2 _pad;
};

layout(std430, set = 0, binding = 1) readonly buffer GlyphBuffer {
    GlyphDrawInstanceGPU glyphs[];
};

layout(location = 0) out vec2 v_uv;
layout(location = 1) out vec4 v_rgba;
layout(location = 2) out vec4 v_clip_px;
layout(location = 3) flat out uint v_atlas_kind;

vec2 unit_quad_corner(uint vid) {
    if (vid == 0u) return vec2(0.0, 0.0);
    if (vid == 1u) return vec2(1.0, 0.0);
    if (vid == 2u) return vec2(0.0, 1.0);
    if (vid == 3u) return vec2(1.0, 0.0);
    if (vid == 4u) return vec2(1.0, 1.0);
    return vec2(0.0, 1.0);
}

void main() {
    GlyphDrawInstanceGPU g = glyphs[gl_InstanceIndex];
    vec2 c = unit_quad_corner(uint(gl_VertexIndex));
    vec2 pos_px = g.dst_rect_px.xy + c * g.dst_rect_px.zw;
    vec2 ndc = vec2((pos_px.x / max(uni.viewport_px.x, 1.0)) * 2.0 - 1.0,
                    (pos_px.y / max(uni.viewport_px.y, 1.0)) * 2.0 - 1.0);

    gl_Position = vec4(ndc, 0.0, 1.0);
    v_uv = mix(g.uv_rect.xy, g.uv_rect.zw, c);
    v_rgba = g.rgba;
    float s = max(uni.scale_factor, 1.0);
    if (uni.clip_pt.z > 0.0 && uni.clip_pt.w > 0.0) {
        v_clip_px = vec4(uni.clip_pt.x, uni.clip_pt.y,
                         uni.clip_pt.x + uni.clip_pt.z,
                         uni.clip_pt.y + uni.clip_pt.w) * s;
    } else {
        v_clip_px = vec4(-1e6, -1e6, 1e6, 1e6);
    }
    v_atlas_kind = g.atlas_kind;
}
