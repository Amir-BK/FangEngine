#version 450
// Short-range screen-space indirect bounce (SSGI-lite) at quarter resolution from linear HDR scene color and depth.
// Captures local color bleed (grass onto car undersides, brick onto pavements, fires/flares onto walls) with zero world state.
layout(set = 0, binding = 0) uniform sampler2D u_scene;
layout(set = 0, binding = 1) uniform sampler2D u_dist;
layout(set = 0, binding = 2) uniform sampler2D u_ao;

layout(push_constant) uniform Post {
    vec4 cam;
    vec4 size;
    vec4 v;
    vec4 tone;
    vec4 sun_view;
} pc;

layout(location = 0) out vec4 out_color;

const float RADIUS_GI = 2.0; // renderer units (6 m)
const float FADE_FROM = 28.0;
const float FADE_TO = 48.0;
const int TAPS = 12;

float dist_at(ivec2 p) {
    return texelFetch(u_dist, clamp(p, ivec2(0), ivec2(pc.size.xy) - 1), 0).r;
}

vec3 place(ivec2 p, float d) {
    vec2 ndc = (vec2(p) + 0.5) / pc.size.xy * 2.0 - 1.0;
    return vec3(ndc.x * pc.cam.z, -ndc.y * pc.cam.w, 1.0) * d;
}

void main() {
    ivec2 qh = ivec2(gl_FragCoord.xy);
    ivec2 p = clamp(qh * 4 + ivec2(2), ivec2(0), ivec2(pc.size.xy) - 1);
    float d = dist_at(p);
    if (d > FADE_TO || texelFetch(u_scene, p, 0).a < 0.01) {
        out_color = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    vec3 at = place(p, d);
    float dl = dist_at(p - ivec2(2, 0));
    float dr = dist_at(p + ivec2(2, 0));
    float du = dist_at(p - ivec2(0, 2));
    float dd = dist_at(p + ivec2(0, 2));
    vec3 ax = abs(dr - d) < abs(dl - d) ? place(p + ivec2(2, 0), dr) - at : at - place(p - ivec2(2, 0), dl);
    vec3 ay = abs(dd - d) < abs(du - d) ? place(p + ivec2(0, 2), dd) - at : at - place(p - ivec2(0, 2), du);
    vec3 n = normalize(cross(ax, ay));
    if (dot(n, at) > 0.0) {
        n = -n;
    }
    float reach = min(RADIUS_GI / (d * pc.cam.w) * 0.5 * pc.size.y, pc.size.y * 0.18);
    if (reach < 3.0) {
        out_color = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    int k = (qh.x & 3) * 4 + (qh.y & 3);
    float turn = float((k * 7) & 15) * (6.2831853 / 16.0);
    float shift = float((k * 5) & 15) / 16.0;
    ivec2 top = ivec2(pc.size.xy) - 1;
    vec3 bounce = vec3(0.0);
    float r2_max = RADIUS_GI * RADIUS_GI;
    for (int i = 0; i < TAPS; i++) {
        float t = (float(i) + 0.35 + 0.65 * shift) / float(TAPS);
        float a = turn + float(i) * 2.3999632;
        ivec2 q = clamp(p + ivec2(floor(vec2(cos(a), sin(a)) * (2.0 + t * reach) + 0.5)), ivec2(0), top);
        float dq = dist_at(q);
        if (dq > 1.0e5) {
            continue;
        }
        vec3 atq = place(q, dq);
        vec3 to = atq - at;
        float far2 = dot(to, to);
        if (far2 < 0.02 || far2 > r2_max) {
            continue;
        }
        vec3 dir = to * inversesqrt(far2);
        float cos_in = dot(dir, n);
        if (cos_in <= 0.06) {
            continue;
        }
        // Rough sample normal from 2 neighboring depth taps to suppress backface bleeding.
        vec3 qx = place(q + ivec2(2, 0), dist_at(q + ivec2(2, 0))) - atq;
        vec3 qy = place(q + ivec2(0, 2), dist_at(q + ivec2(0, 2))) - atq;
        vec3 nq = cross(qx, qy);
        float nql = length(nq);
        if (nql > 1.0e-6) {
            nq /= nql;
            if (dot(nq, atq) > 0.0) {
                nq = -nq;
            }
        } else {
            nq = -dir;
        }
        float facing = clamp(dot(nq, -dir), 0.15, 1.0);
        float fall = clamp(1.0 - far2 / r2_max, 0.0, 1.0);
        vec3 rad = max(texelFetch(u_scene, q, 0).rgb, vec3(0.0));
        float lum = dot(rad, vec3(0.30, 0.59, 0.11));
        rad *= 1.0 / (1.0 + 0.18 * lum);
        bounce += rad * (cos_in * facing * fall * fall);
    }
    bounce *= (1.0 - smoothstep(FADE_FROM, FADE_TO, d)) * (2.6 / float(TAPS));
    out_color = vec4(bounce, 1.0);
}
