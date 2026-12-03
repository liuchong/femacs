#version 450

layout(set = 0, binding = 2) uniform sampler2D mono_atlas;

layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec4 v_rgba;
layout(location = 2) in vec4 v_clip_px;
layout(location = 3) flat in uint v_atlas_kind;

layout(location = 0) out vec4 o_color;

void main() {
    vec2 frag_px = gl_FragCoord.xy;
    if (frag_px.x < v_clip_px.x || frag_px.x >= v_clip_px.z ||
        frag_px.y < v_clip_px.y || frag_px.y >= v_clip_px.w) {
        discard;
    }
    float cov = texture(mono_atlas, v_uv).r;
    if (cov <= 0.001) {
        discard;
    }
    float corrected = pow(cov, 0.88);
    o_color = vec4(v_rgba.rgb, v_rgba.a * corrected);
}
