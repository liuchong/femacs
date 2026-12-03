#version 450

layout(std140, set = 0, binding = 0) uniform ViewportUniforms {
    vec2 viewport_pt;
    vec2 viewport_px;
    float scale_factor;
    float edr_headroom;
    float _pad0;
    float _pad1;
} uni;

struct QuadPrimitiveGPU {
    vec4 rgba;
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
    uint resource_id_lo;
    uint resource_id_hi;
    uint kind;
    uint flags;
};

layout(std430, set = 0, binding = 1) readonly buffer QuadBuffer {
    QuadPrimitiveGPU quads[];
};

layout(location = 0) out vec2 v_local_px;
layout(location = 1) out vec2 v_size_px;
layout(location = 2) out vec2 v_uv;
layout(location = 3) out vec4 v_rgba;
layout(location = 4) out vec4 v_clip_px;
layout(location = 5) out float v_corner_radius;
layout(location = 6) flat out uint v_kind;
layout(location = 7) out vec4 v_params;

vec2 unit_quad_corner(uint vid) {
    if (vid == 0u) return vec2(0.0, 0.0);
    if (vid == 1u) return vec2(1.0, 0.0);
    if (vid == 2u) return vec2(0.0, 1.0);
    if (vid == 3u) return vec2(1.0, 0.0);
    if (vid == 4u) return vec2(1.0, 1.0);
    return vec2(0.0, 1.0);
}

void main() {
    QuadPrimitiveGPU q = quads[gl_InstanceIndex];
    vec2 c = unit_quad_corner(uint(gl_VertexIndex));
    float s = max(uni.scale_factor, 1.0);
    vec2 origin_px = vec2(q.x, q.y) * s;
    vec2 size_px = max(vec2(q.w, q.h) * s, vec2(0.0));
    vec2 pos_px = origin_px + c * size_px;
    vec2 ndc = vec2((pos_px.x / max(uni.viewport_px.x, 1.0)) * 2.0 - 1.0,
                    (pos_px.y / max(uni.viewport_px.y, 1.0)) * 2.0 - 1.0);

    gl_Position = vec4(ndc, 0.0, 1.0);
    v_local_px = c * size_px;
    v_size_px = size_px;
    v_uv = c;
    v_rgba = q.rgba;
    if (q.clip_w > 0.0 && q.clip_h > 0.0) {
        v_clip_px = vec4(q.clip_x, q.clip_y, q.clip_x + q.clip_w, q.clip_y + q.clip_h) * s;
    } else {
        v_clip_px = vec4(-1e6, -1e6, 1e6, 1e6);
    }
    v_corner_radius = q.corner_radius * s;
    v_kind = q.kind;
    v_params = vec4(q.p0 * s, q.p1 * s, q.p2, 0.0);
}
