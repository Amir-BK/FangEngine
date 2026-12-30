#version 450
// The richer look: finishes the linear HDR scene into sRGB display space.
// Applies DoF (linear HDR), ambient-only GTAO, direct-only contact shadow, quarter-res SSGI bounce,
// linear HDR bloom, unified scotopic/ACES tonemap, and the gentle sRGB colour grade.
layout(set = 0, binding = 0) uniform sampler2D u_scene;
layout(set = 0, binding = 1) uniform sampler2D u_ao;
layout(set = 0, binding = 2) uniform sampler2D u_dist;
layout(set = 0, binding = 3) uniform sampler2D u_glow;
layout(set = 0, binding = 4) uniform sampler2D u_gi;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size;     // of the full picture: width, height; samples; focus distance (with v.x > 1)
    vec4 v;        // x: AO on (+ lens blur past 1); y: bloom on; z: grade on; w: SSGI strength (0: off)
    vec4 tone;     // x: exposure, y: night (0..1), z: shadow strength (0..1), w: unused
    vec4 sun_view;
} pc;

layout(location = 0) out vec4 out_color;

vec2 shade_pair(ivec2 p, float d) {
    ivec2 last = textureSize(u_ao, 0) - 1;
    ivec2 top = ivec2(pc.size.xy) - 1;
    ivec2 h = p / 2;
    vec2 f = vec2(p & 1) * 0.5;
    vec2 sum = vec2(0.0);
    float weights = 0.0;
    for (int i = 0; i < 4; i++) {
        ivec2 o = ivec2(i & 1, i >> 1);
        ivec2 q = min(h + o, last);
        float off = abs(texelFetch(u_dist, min(q * 2, top), 0).r - d);
        float w = mix(1.0 - f.x, f.x, float(o.x)) * mix(1.0 - f.y, f.y, float(o.y));
        w = (w + 0.02) * max(1.0 - off / (0.03 * d + 0.05), 0.001);
        sum += w * texelFetch(u_ao, q, 0).rg;
        weights += w;
    }
    return sum / weights;
}

vec3 bounce_gi(ivec2 p, float d) {
    ivec2 last = textureSize(u_gi, 0) - 1;
    ivec2 top = ivec2(pc.size.xy) - 1;
    ivec2 h = p / 4;
    vec2 f = vec2(p & 3) * 0.25;
    vec3 sum = vec3(0.0);
    float weights = 0.0;
    for (int i = 0; i < 4; i++) {
        ivec2 o = ivec2(i & 1, i >> 1);
        ivec2 q = min(h + o, last);
        float off = abs(texelFetch(u_dist, min(q * 4 + ivec2(2), top), 0).r - d);
        float w = mix(1.0 - f.x, f.x, float(o.x)) * mix(1.0 - f.y, f.y, float(o.y));
        w = (w + 0.02) * max(1.0 - off / (0.06 * d + 0.08), 0.001);
        sum += w * texelFetch(u_gi, q, 0).rgb;
        weights += w;
    }
    return sum / weights;
}

// Half the width of the circle a point so far off becomes, pixels: the thin lens's.
float circle(float d) {
    return min(0.5 * (pc.v.x - 1.0) * pc.size.x * abs(d - pc.size.w) / max(d, 0.001), pc.size.x * 0.02);
}

// The scene through the lens, in two layers (linear HDR).
vec3 lens(ivec2 p, float here, vec3 sharp) {
    ivec2 last = ivec2(pc.size.xy) - 1;
    float own = circle(here);
    float most = pc.size.x * 0.02;
    float turn = 6.2832 * fract(52.9829189 * fract(dot(vec2(p), vec2(0.06711056, 0.00583715))));
    const int TAPS = 72;
    float reach = own;
    for (int i = 0; i < 24; i++) {
        float r = sqrt((float(i) + 0.5) / 24.0) * most;
        float a = float(i) * 2.39996323 + turn;
        ivec2 q = clamp(p + ivec2(round(r * vec2(cos(a), sin(a)))), ivec2(0), last);
        float d = texelFetch(u_dist, q, 0).r;
        float c = circle(d);
        if (d < here && c + 1.0 > r) {
            reach = max(reach, c);
        }
    }
    if (reach < 0.6) {
        return sharp;
    }
    most = min(most, reach + 1.0);
    float self_w = float(TAPS) / max(own * own, 1.0);
    vec3 back = sharp * self_w;
    float back_w = self_w;
    vec3 front = vec3(0.0);
    float front_w = 0.0;
    for (int i = 0; i < TAPS; i++) {
        float r = sqrt((float(i) + 0.5) / float(TAPS)) * most;
        float a = float(i) * 2.39996323 + turn;
        ivec2 q = clamp(p + ivec2(round(r * vec2(cos(a), sin(a)))), ivec2(0), last);
        float d = texelFetch(u_dist, q, 0).r;
        float nearer = smoothstep(0.05, 0.2, (here - d) / max(here, 0.001));
        float c = circle(d);
        vec3 light = texelFetch(u_scene, q, 0).rgb;
        float over = nearer * smoothstep(r - 1.0, r + 1.0, c) * most * most / max(c * c, 1.0);
        front += over * light;
        front_w += over;
        c = min(c, own);
        float under = (1.0 - nearer) * smoothstep(r - 1.0, r + 1.0, c) * most * most / max(c * c, 1.0);
        back += under * light;
        back_w += under;
    }
    vec3 behind = back / back_w;
    return front_w > 0.0 ? mix(behind, front / front_w, min(front_w / float(TAPS), 1.0)) : behind;
}

vec3 tonemap(vec3 c) {
    c = max(c, vec3(0.0));
    float night = pc.tone.y;
    if (night > 0.0) {
        float lum = dot(c, vec3(0.30, 0.59, 0.11));
        c = mix(c, lum * vec3(0.72, 0.98, 1.50), 0.62 * night * (1.0 - smoothstep(0.05, 0.45, lum)));
    }
    c *= pc.tone.x;
    c = clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), 0.0, 1.0);
    return max(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, vec3(0.0));
}

void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    vec4 scene = texelFetch(u_scene, p, 0);
    vec3 c = scene.rgb;
    float amb = clamp(scene.a, 0.0, 1.0);
    float d = texelFetch(u_dist, p, 0).r;
    if (pc.v.x > 1.0) {
        c = lens(p, d, c);
    }
    if (pc.v.x > 0.5 && amb > 0.001) {
        vec2 ao_cs = shade_pair(p, d);
        // Ambient-only GTAO: direct sunlight is never muddied by corner occlusion.
        c *= mix(1.0, ao_cs.x, amb);
        // Direct-only screen-space contact shadow.
        if (d < 56.0 && amb > 0.02) {
            c *= mix(1.0, ao_cs.y, (1.0 - amb) * 0.72 * pc.tone.z);
        }
        // Short-range linear HDR SSGI color-bleed.
        if (pc.v.w > 0.0 && d < 48.0 && amb > 0.02) {
            vec3 gi = bounce_gi(p, d);
            c += gi * (pc.v.w * mix(0.35, 1.0, amb) * ao_cs.x);
        }
    }
    if (pc.v.y > 0.5) {
        vec3 glow = textureLod(u_glow, gl_FragCoord.xy / pc.size.xy, 0.0).rgb;
        c += glow * 0.16;
    }
    c = tonemap(c);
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
    out_color = vec4(clamp(c, 0.0, 1.0), 1.0);
}
