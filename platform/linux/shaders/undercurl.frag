#version 450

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

    float wave_h = max(v_size_px.y, 2.0);
    float mid_y = wave_h * 0.5;
    float amp = max(wave_h * 0.34, 0.75);
    float period = max(v_params.x, wave_h * 1.8);
    float thickness = max(v_params.y, 1.0);

    float phase = (v_local_px.x / period) * 6.283185307;
    float curve_y = mid_y + amp * sin(phase);
    float slope = amp * (6.283185307 / period) * cos(phase);
    float dist = abs(v_local_px.y - curve_y) * inversesqrt(1.0 + slope * slope);
    float alpha = clamp((thickness * 0.5 + 0.65) - dist, 0.0, 1.0);
    if (alpha <= 0.001) {
        discard;
    }
    o_color = vec4(v_rgba.rgb, v_rgba.a * alpha);
}
