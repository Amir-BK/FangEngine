// glass.glsl - shared procedural glass helpers for look.frag (opaque/far glass, indoor mirrors/TVs/ovens)
// and glass.frag (dedicated premultiplied see-through glass pass).
// Uses lk_noise/lk_noised (repeating every 4096 renderer units) and band-limits every detail with gls_seen.
// All identifiers use prefix `gls_` (never `gl_`, which is reserved by GLSL).

float gls_seen(float size, float pixel) {
    return clamp(1.6 - 3.2 * pixel / size, 0.0, 1.0);
}

// Stable world-aligned tangent basis on a glass pane from geometric normal `gn`.
void gls_tangent(vec3 gn, out vec3 tu, out vec3 tv) {
    vec2 flat_n = length(gn.xz) > 0.02 ? normalize(gn.xz) : vec2(1.0, 0.0);
    tu = vec3(-flat_n.y, 0.0, flat_n.x);
    tv = normalize(cross(gn, tu));
}

// World-locked 2D coordinates on a pane surface.
vec2 gls_pane_uv(vec3 w, vec3 gn, vec3 tu, vec3 tv) {
    return vec2(dot(w, tu), dot(w, tv));
}

// Procedural dust, dried rain streaks, and fine surface grime in [0, 1], scaled by upkeep (`kept`: 0 LEFT .. 1 KEPT).
float gls_grime(vec2 uv, float pixel, float kept) {
    float wear = 1.0 - 0.72 * clamp(kept, 0.0, 1.0);
    float broad = lk_noise(uv + 17.0, 2.0);
    float streaks = lk_noise(vec2(uv.x * 12.0, uv.y * 2.0) + 41.0, 1.0);
    float fine = mix(0.5, lk_noise(uv + 73.0, 16.0), gls_seen(0.06, pixel));
    return clamp((0.45 * broad + 0.35 * streaks + 0.20 * fine - 0.22) * 1.4, 0.0, 1.0) * wear;
}

// Gently warps the glass normal with old-pane waviness plus optional rain rivulets and moisture beads.
vec3 gls_perturb_normal(vec3 n, vec3 gn, vec3 tu, vec3 tv, vec2 uv, float pixel, float waviness, float wet, float rain, float time) {
    vec2 d = vec2(0.0);
    float w_s = gls_seen(0.35, pixel);
    if (w_s > 0.0 && waviness > 0.0) {
        d += lk_noised(uv + 9.0, 2.0).yz * (w_s * waviness);
    }
    if (rain > 0.0 && abs(gn.y) < 0.92) {
        float r_s = gls_seen(0.035, pixel);
        if (r_s > 0.0) {
            float st = mod(time, 1024.0) * 0.42;
            vec2 rv_uv = vec2(uv.x * 24.0, uv.y * 4.0 + st);
            vec3 rv = lk_noised(rv_uv, 1.0);
            float mask = smoothstep(0.58, 0.84, rv.x);
            d += rv.yz * vec2(0.24, 0.05) * (mask * r_s * rain);
        }
    }
    if (wet > 0.0) {
        float b_s = gls_seen(0.018, pixel);
        if (b_s > 0.0) {
            d += lk_noised(uv + 53.0, 32.0).yz * (b_s * wet * 0.045);
        }
    }
    return normalize(n + tu * d.x + tv * d.y);
}

// Rich outdoor environment reflection: clouds/stars above the horizon, muted ground/street below, dulled by dirt.
vec3 gls_env_outdoor(vec3 view, vec3 n, vec3 l, vec3 w, float dirt) {
    vec3 r = reflect(view, n);
    vec3 sky = lk_water_sky(vec3(r.x, max(r.y, 0.01), r.z), l, w);
    vec3 horizon = lk_sky(normalize(vec3(r.x, 0.02, r.z)), l) * 0.72;
    vec3 ground = vec3(0.09, 0.095, 0.085) * (lk_sun(l) * (max(l.y, 0.0) * 0.40) + lk_ambient(vec3(0.0, 1.0, 0.0)));
    vec3 below = mix(ground, horizon, smoothstep(-0.35, 0.02, r.y));
    vec3 env = mix(below, sky, smoothstep(-0.26, 0.06, r.y));
    float lum = dot(env, vec3(0.30, 0.59, 0.11));
    return mix(env, vec3(lum) * 0.85, 0.45 * clamp(dirt, 0.0, 1.0));
}

// Indoor reflection for mirrors, TVs, oven glass, and the room-facing side of open-house windows (never outdoor sky).
vec3 gls_env_indoor(vec3 view, vec3 n, vec3 around) {
    vec3 r = reflect(view, n);
    return around * (0.45 + 0.35 * smoothstep(-0.5, 0.35, r.y) + 0.15 * abs(r.x));
}

// Subtle 1-step interior parallax behind closed-house outdoor windows so panes read with depth instead of flat cards.
vec3 gls_room_parallax(vec3 view, vec3 gn, vec3 tu, vec3 tv, vec2 uv, vec3 l, float pixel) {
    float ray_in = max(dot(view, -gn), 0.25);
    vec2 back_uv = uv + vec2(dot(view, tu), dot(view, tv)) * (0.45 / ray_in);
    float s_big = gls_seen(0.25, pixel);
    float s_mid = gls_seen(0.08, pixel);
    float wall = mix(0.5, lk_noise(back_uv, 2.0), s_big);
    float drape = mix(0.5, lk_noise(vec2(back_uv.x * 2.5, back_uv.y * 0.5) + 11.0, 4.0), s_mid);
    float tone = mix(0.45, 1.35, clamp(0.60 * wall + 0.40 * drape, 0.0, 1.0));
    vec3 amb = lk_ambient(vec3(0.0, 1.0, 0.0)) + lk_sun(l) * (max(l.y, 0.0) * 0.06);
    return amb * vec3(0.06, 0.065, 0.06) * tone;
}

#ifdef LK_TIME
// Specular reflections of nearby street lamps, porch lamps, flares, police light bars, and fires on outdoor glass.
vec3 gls_lamp_glints(vec3 pos, vec3 n, vec3 view, float gloss, float wet) {
    if (day.amb_below.w <= 0.5) {
        return vec3(0.0);
    }
    vec3 sum = vec3(0.0);
    int count = int(day.amb_below.w + 0.5);
    vec3 r = reflect(view, n);
    float stretch = mix(0.85, 0.45, clamp(wet, 0.0, 1.0));
    for (int i = 0; i < count; i++) {
        if (day.lamp[i].w < -1.5) {
            continue;
        }
        vec3 to = day.lamp[i].xyz - pos;
        float d2 = dot(to, to);
        if (d2 > 900.0) {
            continue;
        }
        vec3 dir = to * inversesqrt(max(d2, 1.0e-6));
        vec3 off = dir - r;
        off.y *= stretch;
        float hit = exp(-dot(off, off) * gloss);
        float much = abs(day.lamp[i].w);
        vec3 tint = day.lamp[i].w < 0.0 ? vec3(0.30, 0.16, 0.06) : vec3(1.0, 0.70, 0.42);
        if (day.lamp[i].w > 5.5) {
            much -= 6.0;
            tint = vec3(1.0, 0.40, 0.11);
        } else if (day.lamp[i].w > 3.5) {
            much -= 4.0;
            tint = vec3(0.10, 0.22, 1.0);
        } else if (day.lamp[i].w > 1.5) {
            much -= 2.0;
            tint = vec3(1.0, 0.16, 0.07);
        }
        sum += tint * (hit * much * (1.0 - d2 / 900.0));
    }
    return sum * (0.55 / day.zenith.w);
}
#endif
