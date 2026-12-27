#version 450
// The richer look: the finished picture from the scene. The shade in corners and under things (ambient occlusion, brought up from half
// size along the depth), the glow round the sun and its glints, and a gentle colour grade.
layout(set = 0, binding = 0) uniform sampler2D u_scene;
layout(set = 0, binding = 1) uniform sampler2D u_ao;
layout(set = 0, binding = 2) uniform sampler2D u_dist;
layout(set = 0, binding = 3) uniform sampler2D u_glow;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size; // of the full picture: width, height; samples, unused
    vec4 v;    // x: ambient occlusion on, y: glow on, z: grade on, w: how far below 1 the alpha goes for dust in front (0: there is none)
} pc;

layout(location = 0) out vec4 out_color;

float shade(ivec2 p) {
    ivec2 last = textureSize(u_ao, 0) - 1;
    ivec2 top = ivec2(pc.size.xy) - 1;
    float d = texelFetch(u_dist, p, 0).r;
    ivec2 h = p / 2;
    vec2 f = vec2(p & 1) * 0.5;
    float sum = 0.0;
    float weights = 0.0;
    for (int i = 0; i < 4; i++) {
        ivec2 o = ivec2(i & 1, i >> 1);
        ivec2 q = min(h + o, last);
        float off = abs(texelFetch(u_dist, min(q * 2, top), 0).r - d);
        float w = mix(1.0 - f.x, f.x, float(o.x)) * mix(1.0 - f.y, f.y, float(o.y));
        w = (w + 0.02) * max(1.0 - off / (0.03 * d + 0.05), 0.001);
        sum += w * texelFetch(u_ao, q, 0).r;
        weights += w;
    }
    return sum / weights;
}

void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    vec4 scene = texelFetch(u_scene, p, 0);
    vec3 c = scene.rgb;
    if (pc.v.x > 0.5) {
        // Only the sky's light should be held back, and a finished picture does not say how much of a pixel that is. A dim pixel is taken
        // to be in shadow (nearly all sky light), a bright one to be in the sun (mostly not). What glows is left alone.
        float lum = dot(c, vec3(0.30, 0.59, 0.11));
        float share = mix(0.90, 0.55, smoothstep(0.30, 0.75, lum)) * scene.a;
        if (pc.v.w > 0.0) {
            share *= clamp(1.0 - (1.0 - scene.a) / pc.v.w, 0.0, 1.0); // (the corners behind the dust are not in it)
        }
        c *= 1.0 - (1.0 - shade(p)) * share;
    }
    if (pc.v.z > 0.5) {
        // the greens of grass and leaves come out yellow in the warm sun: take some red out where green leads, and give a little blue
        float yellow = max(min(c.r, c.g) - c.b, 0.0);
        float leafy = smoothstep(-0.05, 0.05, c.g - c.r);
        c.r -= 0.34 * yellow * leafy;
        c.b += 0.14 * yellow * leafy;
        // a touch more contrast, and the shadows a little cool
        c = mix(c, c * c * (3.0 - 2.0 * c), 0.14);
        c += vec3(-0.006, 0.0, 0.010) * (1.0 - smoothstep(0.0, 0.5, dot(c, vec3(0.30, 0.59, 0.11))));
    }
    if (pc.v.y > 0.5) {
        vec3 glow = textureLod(u_glow, gl_FragCoord.xy / pc.size.xy, 0.0).rgb * vec3(1.0, 0.92, 0.78);
        c = 1.0 - (1.0 - clamp(c, 0.0, 1.0)) * (1.0 - min(glow * 2.5, vec3(1.0))); // as light added on film: it never clips
    }
    out_color = vec4(c, 1.0);
}
