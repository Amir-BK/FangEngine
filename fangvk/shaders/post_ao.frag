#version 450
// The richer look: half-size 2-scale Horizon-Based GTAO (.r) and screen-space sun contact shadows (.g) from the depth buffer.
// Tight radius grounds feet, curbs, tires, and furniture legs; macro radius grounds buildings, porches, rooms, and tree canopies.
layout(set = 0, binding = 0) uniform sampler2D u_dist;

layout(push_constant) uniform Post {
    vec4 cam;      // near, far, tan(fov_x / 2), tan(fov_y / 2)
    vec4 size;     // of the full picture: width, height; samples, focus
    vec4 v;
    vec4 tone;     // exposure, night, shadow_strength, ssgi_strength
    vec4 sun_view; // unit light dir in eye space (x right, y up, z ahead), w = contact shadow active
} pc;

layout(location = 0) out vec4 out_color;

const float R_NEAR = 0.40;    // tight contact radius (1.2 m)
const float R_FAR = 2.40;     // macro architectural/canopy radius (7.2 m)
const float FADE_FROM = 28.0; // no AO is left beyond FADE_TO
const float FADE_TO = 64.0;
const float CS_FADE_FROM = 24.0;
const float CS_FADE_TO = 48.0;
const float THIN = 0.017;     // thin upright blades (5 cm) stay unoccluded

float dist_at(ivec2 p) {
    return texelFetch(u_dist, clamp(p, ivec2(0), ivec2(pc.size.xy) - 1), 0).r;
}

// eye space: x right, y up, z ahead
vec3 place(ivec2 p, float d) {
    vec2 ndc = (vec2(p) + 0.5) / pc.size.xy * 2.0 - 1.0;
    return vec3(ndc.x * pc.cam.z, -ndc.y * pc.cam.w, 1.0) * d;
}

float horizon_ao(ivec2 p, vec3 at, vec3 n, float d, float radius, float bias, float turn, float shift) {
    float reach = min(radius / (d * pc.cam.w) * 0.5 * pc.size.y, pc.size.y * 0.14);
    if (reach < 2.0) {
        return 1.0;
    }
    float inv_r2 = 1.0 / (radius * radius);
    float occ = 0.0;
    for (int di = 0; di < 4; di++) {
        float a = turn + float(di) * 0.78539816;
        vec2 dir = vec2(cos(a), sin(a));
        for (int side = -1; side <= 1; side += 2) {
            float sdir = float(side);
            float max_h = 0.0;
            for (int s = 1; s <= 3; s++) {
                float t = (float(s) - 0.5 + 0.65 * shift) / 3.0;
                float r_px = 1.0 + t * t * reach;
                ivec2 q = p + ivec2(floor(dir * (sdir * r_px) + 0.5));
                vec3 to = place(q, dist_at(q)) - at;
                float far2 = dot(to, to);
                float over = (dot(to, n) - bias) * inversesqrt(far2 + 1.0e-6);
                float fall = clamp(1.0 - far2 * inv_r2, 0.0, 1.0);
                max_h = max(max_h, over * fall);
            }
            occ += max_h;
        }
    }
    float open = 1.0 - clamp(occ * (1.25 / 8.0), 0.0, 0.88);
    return mix(1.0, open, clamp(reach / 4.0 - 0.5, 0.0, 1.0));
}

float contact_shadow(vec3 at, float d, vec3 n, float shift) {
    if (pc.sun_view.w < 0.5 || d > CS_FADE_TO) {
        return 1.0;
    }
    vec3 sv = pc.sun_view.xyz;
    if (dot(n, sv) <= 0.04) {
        return 1.0;
    }
    float len = clamp(0.35 + 0.012 * d, 0.35, 1.15);
    float bias = 0.014 + 0.0020 * d;
    float thick = 0.08 + 0.025 * d;
    vec2 sz = pc.size.xy;
    float hit = 0.0;
    for (int i = 1; i <= 8; i++) {
        float t = ((float(i) - 0.5 + 0.7 * shift) / 8.0) * len;
        vec3 sp = at + sv * t;
        if (sp.z <= 0.02) {
            break;
        }
        vec2 ndc = vec2(sp.x / (sp.z * pc.cam.z), -sp.y / (sp.z * pc.cam.w));
        if (abs(ndc.x) > 0.99 || abs(ndc.y) > 0.99) {
            break;
        }
        ivec2 q = ivec2(clamp((ndc * 0.5 + 0.5) * sz, vec2(0.0), sz - 1.0));
        float dh = dist_at(q);
        float diff = sp.z - dh;
        if (diff > bias && diff < thick) {
            float edge = min(1.0 - abs(ndc.x), 1.0 - abs(ndc.y));
            hit = clamp(edge * 12.0, 0.0, 1.0) * (1.0 - float(i - 1) / 10.0);
            break;
        }
    }
    return 1.0 - hit * (1.0 - smoothstep(CS_FADE_FROM, CS_FADE_TO, d));
}

void main() {
    ivec2 h = ivec2(gl_FragCoord.xy);
    ivec2 p = h * 2;
    float d = dist_at(p);
    if (d > FADE_TO) {
        out_color = vec4(1.0, 1.0, 1.0, 1.0);
        return;
    }
    vec3 at = place(p, d);
    float dl = dist_at(p - ivec2(1, 0));
    float dr = dist_at(p + ivec2(1, 0));
    float du = dist_at(p - ivec2(0, 1));
    float dd = dist_at(p + ivec2(0, 1));
    vec3 ax = abs(dr - d) < abs(dl - d) ? place(p + ivec2(1, 0), dr) - at : at - place(p - ivec2(1, 0), dl);
    vec3 ay = abs(dd - d) < abs(du - d) ? place(p + ivec2(0, 1), dd) - at : at - place(p - ivec2(0, 1), du);
    vec3 n = normalize(cross(ax, ay));
    if (dot(n, at) > 0.0) {
        n = -n;
    }
    int k = (h.x & 3) * 4 + (h.y & 3);
    float turn = float((k * 7) & 15) * (0.78539816 / 16.0);
    float shift = float((k * 5) & 15) / 16.0;
    float bias = 0.008 + 0.0018 * d;
    float ao_near = horizon_ao(p, at, n, d, R_NEAR, bias, turn, shift);
    float ao_far = horizon_ao(p, at, n, d, R_FAR, bias * 2.2, turn + 0.392699, fract(shift + 0.37));
    float open = min(ao_near, mix(1.0, ao_far, 0.50));
    open = mix(open, 1.0, smoothstep(FADE_FROM, FADE_TO, d));
    float cs = contact_shadow(at, d, n, shift);
    // Thin upright blades (grass, wires, leaves) stay unoccluded by both AO and contact shadows.
    int w = int(clamp(THIN / (d * pc.cam.z) * 0.5 * pc.size.x + 0.5, 1.0, 40.0));
    float beside = min(dist_at(p - ivec2(w, 0)), dist_at(p + ivec2(w, 0))) - d;
    float thin_fade = 0.85 * smoothstep(bias, 3.0 * bias, beside);
    open = mix(open, 1.0, thin_fade);
    cs = mix(cs, 1.0, thin_fade);
    out_color = vec4(open, cs, 1.0, 1.0);
}
