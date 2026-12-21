#version 450
// The richer look's overlay. A letter's texel says how far it is from the letter's strokes; inside the stroke's radius it is ink, with a
// pixel's worth of soft edge. The colour goes out multiplied by its cover (blended as ONE, ONE_MINUS_SRC_ALPHA).
layout(set = 0, binding = 0) uniform sampler2D u_glyphs;

layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec4 v_color;
layout(location = 2) flat in vec3 v_shape;

layout(location = 0) out vec4 out_color;

const float SPREAD = 3.0; // glyphs.rs

void main() {
    float cover = 1.0; // a flat rectangle (u below 0)
    if (v_uv.x >= 0.0) {
        float d = textureLod(u_glyphs, v_uv, 0.0).r * SPREAD;
        if (v_shape.z > 0.5) {
            float rim = 1.0 - smoothstep(v_shape.x - 0.4, min(v_shape.x + 1.9, SPREAD - 0.05), d);
            cover = 0.75 * rim;
        } else {
            cover = clamp((v_shape.x - d) * v_shape.y + 0.5, 0.0, 1.0);
        }
    }
    float a = cover * v_color.a;
    out_color = vec4(v_color.rgb * a, a);
}
