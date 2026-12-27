#version 450
// The richer look: the finished picture from the scene. The shade in corners and under things (ambient occlusion, brought up from half
// size along the depth), the glow round the sun and its glints, and a gentle colour grade.
layout(set = 0, binding = 0) uniform sampler2D u_scene;
layout(set = 0, binding = 1) uniform sampler2D u_ao;
layout(set = 0, binding = 2) uniform sampler2D u_dist;
layout(set = 0, binding = 3) uniform sampler2D u_glow;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size; // of the full picture: width, height; samples; how far off it is sharp (with v.x)
    vec4 v;    // x: ambient occlusion on, and what it is over 1 is the lens's blur, of the width (0: all is sharp); y: glow on, z: grade on, w: how far below 1 the alpha goes for dust in front (0: there is none)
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

// Half the width of the circle a point so far off becomes, pixels: the thin lens's.
float circle(float d) {
    return min(0.5 * (pc.v.x - 1.0) * pc.size.x * abs(d - pc.size.w) / max(d, 0.001), pc.size.x * 0.02);
}

// The scene through the lens, in two layers. What is as far off as the pixel or farther comes in as far as the pixel's own circle reaches; over it
// lies what is nearer, as much of it as its circles cover of the pixel: so something in front loses its outline over what is sharp behind it.
vec3 lens(ivec2 p, vec3 sharp) {
    ivec2 last = ivec2(pc.size.xy) - 1;
    float here = texelFetch(u_dist, p, 0).r;
    float own = circle(here);
    float most = pc.size.x * 0.02;
    // (a spiral of the golden angle, turned from pixel to pixel so that its arms do not show)
    float turn = 6.2832 * fract(52.9829189 * fract(dot(vec2(p), vec2(0.06711056, 0.00583715))));
    const int TAPS = 72;
    // how far round it is worth to look: a small circle needs taps close together, or the few that hit it make a grain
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
    // (the pixel itself: a sharp one is all there is of its layer)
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
        // the light of a point is spread over its circle: a wide one gives each pixel less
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

void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    vec4 scene = texelFetch(u_scene, p, 0);
    vec3 c = scene.rgb;
    if (pc.v.x > 1.0) {
        c = lens(p, c);
    }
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
