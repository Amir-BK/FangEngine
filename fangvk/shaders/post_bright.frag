#version 450
// The richer look: linear HDR bloom extraction at quarter resolution using a soft-knee threshold on exposed radiance.
layout(set = 0, binding = 0) uniform sampler2D u_scene;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size;
    vec4 v;        // zw: one over the size of the target
    vec4 tone;     // x: exposure, y: night, z: shadow_strength, w: ssgi_strength
    vec4 sun_view;
} pc;

layout(location = 0) out vec4 out_color;

const float THRESH = 1.85;
const float KNEE = 0.45;
const float PEAK = 10.0;

vec3 extract(vec3 hdr) {
    float exp_k = max(pc.tone.x, 0.05);
    vec3 c = max(hdr, vec3(0.0)) * exp_k;
    float lum = max(c.r, max(c.g, c.b));
    if (lum <= THRESH - KNEE) {
        return vec3(0.0);
    }
    float soft = clamp((lum - THRESH + KNEE) / (2.0 * KNEE), 0.0, 1.0);
    float contrib = max(lum - THRESH, 0.0) + soft * soft * KNEE;
    vec3 out_e = c * (contrib / max(lum, 1.0e-5));
    float peak = max(out_e.r, max(out_e.g, out_e.b));
    if (peak > PEAK) {
        out_e *= PEAK / peak;
    }
    return out_e / exp_k;
}

void main() {
    vec2 uv = gl_FragCoord.xy * pc.v.zw;
    vec2 step = pc.v.zw * 0.25; // one full-size pixel
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 4; i++) {
        vec3 c = textureLod(u_scene, uv + step * vec2((i & 1) * 2 - 1, (i >> 1) * 2 - 1), 0.0).rgb;
        sum += extract(c);
    }
    out_color = vec4(sum * 0.25, 1.0);
}
