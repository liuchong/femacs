#version 450

layout(set = 0, binding = 2) uniform sampler2D aux_tex;

layout(location = 0) in vec2 v_local_px;
layout(location = 1) in vec2 v_size_px;
layout(location = 2) in vec2 v_uv;
layout(location = 3) in vec4 v_rgba;
layout(location = 4) in vec4 v_clip_px;
layout(location = 5) in float v_corner_radius;
layout(location = 6) flat in uint v_kind;
layout(location = 7) in vec4 v_params;

layout(location = 0) out vec4 o_color;

void main() {
    vec2 frag_px = gl_FragCoord.xy;
    if (frag_px.x < v_clip_px.x || frag_px.x >= v_clip_px.z ||
        frag_px.y < v_clip_px.y || frag_px.y >= v_clip_px.w) {
        discard;
    }

    if (v_kind == 2u && v_params.x > 0.0) {
        float stroke = v_params.x;
        bool on_edge = (v_local_px.x < stroke) || (v_local_px.x >= v_size_px.x - stroke) ||
                       (v_local_px.y < stroke) || (v_local_px.y >= v_size_px.y - stroke);
        if (!on_edge) {
            discard;
        }
        o_color = v_rgba;
        return;
    }

    if (v_kind == 7u) {
        o_color = texture(aux_tex, v_uv);
        return;
    }

    if (v_kind == 8u) {
        float mask = texture(aux_tex, v_uv).r;
        o_color = vec4(v_rgba.rgb, v_rgba.a * mask);
        return;
    }

    if (v_corner_radius > 0.0) {
        vec2 half_size = v_size_px * 0.5;
        vec2 p = v_local_px - half_size;
        float r = min(v_corner_radius, min(half_size.x, half_size.y));
        vec2 d = abs(p) - (half_size - r);
        float dist = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
        float aa = clamp(0.5 - dist, 0.0, 1.0);
        if (aa <= 0.0) {
            discard;
        }
        o_color = vec4(v_rgba.rgb, v_rgba.a * aa);
        return;
    }

    o_color = v_rgba;
}
