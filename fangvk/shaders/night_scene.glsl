// night_scene.glsl - what the time of day does to a surface of the scenery beyond the sun and the sky: the shadows fade before their
// light changes from sun to moon, moonlight loses its colours, the lamps near the camera light the ground, the driven car's headlamps
// light the road, and what is marked MAT_LIT shines. Included by look.frag when it is compiled with LK_TIME.

// Emitted light is given for the night's exposure and looks the same at dusk, where the exposure is lower.
vec3 nt_emit(vec3 c) {
    return c * (0.95 / day.zenith.w);
}

// `seen` is how much of the light the shadow map and the clouds let through. Indoors the walls have only the shadow map to keep the
// sun out, so there the light itself fades with the shadows.
float nt_sun(float seen, float cshade, bool indoor) {
    return indoor ? seen * day.key.w : mix(cshade, seen, day.key.w);
}

// The light of the street lamps and porch lamps near the camera (no shadows: a lamp hangs high and its pool is small).
vec3 nt_lamps(vec3 pos, vec3 n) {
    vec3 sum = vec3(0.0);
    int count = int(day.amb_below.w + 0.5);
    for (int i = 0; i < count; i++) {
        vec3 to = day.lamp[i].xyz - pos;
        bool porch = day.lamp[i].w < 0.0;
        float reach = porch ? 2.8 : 8.5;
        float d2 = dot(to, to);
        if (d2 >= reach * reach) {
            continue;
        }
        vec3 dir = to * inversesqrt(max(d2, 1.0e-6));
        float fade = 1.0 - d2 / (reach * reach);
        float facing = clamp((dot(n, dir) + 0.35) / 1.35, 0.0, 1.0);
        float strength = abs(day.lamp[i].w) * facing * fade * fade;
        if (porch) {
            sum += vec3(1.0, 0.54, 0.20) * (strength * 0.9 / (1.0 + 1.6 * d2));
        } else {
            // a hooded head: most of its light goes down
            float down = 0.10 + 0.90 * smoothstep(0.18, 0.75, dir.y);
            sum += vec3(1.0, 0.70, 0.42) * (strength * down * 3.0 / (1.0 + 0.30 * d2));
        }
    }
    return sum * (0.95 / day.zenith.w);
}

// Two beams from the front of the car, a little downwards.
vec3 nt_headlamps(vec3 pos, vec3 n) {
    if (day.car.w <= 0.0) {
        return vec3(0.0);
    }
    vec3 f = day.car_dir.xyz;
    vec3 right = normalize(cross(f, vec3(0.0, 1.0, 0.0)));
    vec3 front = day.car.xyz + f * day.car_dir.w + vec3(0.0, 0.26, 0.0);
    vec3 aim = normalize(f + vec3(0.0, -0.055, 0.0));
    float sum = 0.0;
    for (int i = 0; i < 2; i++) {
        vec3 v = pos - (front + right * (i == 0 ? -0.30 : 0.30));
        float d = length(v);
        if (d >= 18.0 || d <= 1.0e-3) {
            continue;
        }
        vec3 u = v / d;
        float c = dot(u, aim);
        float beam = 0.65 * smoothstep(0.955, 0.995, c) + 0.35 * smoothstep(0.80, 0.97, c);
        // the light grazes the road: not the cosine of a flat surface, or nothing would be seen of it
        float facing = clamp(dot(n, -u) + 0.45, 0.0, 1.0);
        float far = 1.0 - d / 18.0;
        sum += beam * facing * far * 4.6 / (1.0 + 0.14 * d);
    }
    return nt_emit(vec3(1.0, 0.92, 0.76) * (sum * day.car.w));
}

// Combined diffuse + wet-reflection street lamp pass sharing distance and direction math.
void nt_lamps_wet(vec3 pos, vec3 n, vec3 view, float wet, float gloss, out vec3 diff_sum, out vec3 spec_sum) {
    diff_sum = vec3(0.0);
    spec_sum = vec3(0.0);
    int count = int(day.amb_below.w + 0.5);
    vec3 r = reflect(view, n);
    for (int i = 0; i < count; i++) {
        vec3 to = day.lamp[i].xyz - pos;
        float d2 = dot(to, to);
        bool porch = day.lamp[i].w < 0.0;
        float reach = porch ? 2.8 : 8.5;
        float r2 = reach * reach;
        if (d2 >= r2 && d2 > 900.0) {
            continue;
        }
        vec3 dir = to * inversesqrt(max(d2, 1.0e-6));
        if (d2 < r2) {
            float fade = 1.0 - d2 / r2;
            float facing = clamp((dot(n, dir) + 0.35) / 1.35, 0.0, 1.0);
            float strength = abs(day.lamp[i].w) * facing * fade * fade;
            if (porch) {
                diff_sum += vec3(1.0, 0.54, 0.20) * (strength * 0.9 / (1.0 + 1.6 * d2));
            } else {
                float down = 0.10 + 0.90 * smoothstep(0.18, 0.75, dir.y);
                diff_sum += vec3(1.0, 0.70, 0.42) * (strength * down * 3.0 / (1.0 + 0.30 * d2));
            }
        }
        if (d2 <= 900.0) {
            vec3 off = dir - r;
            off.y *= 0.30;
            float hit = exp(-dot(off, off) * gloss);
            spec_sum += (porch ? vec3(0.30, 0.16, 0.06) : vec3(1.0, 0.70, 0.42)) * (hit * abs(day.lamp[i].w) * (1.0 - d2 / 900.0));
        }
    }
    diff_sum *= (0.95 / day.zenith.w);
    spec_sum *= (0.5 / day.zenith.w) * wet;
}

// The surface with the night on it. `lit` is it under the sun or moon and the sky, `col` its own colour (linear), `tint` the vertex
// colour. Returns the colour; `glow` is how much of it glows.
vec3 nt_surface(vec3 lit, vec3 col, vec3 tint, vec3 n, vec3 pos, vec3 w, vec3 view, float wet, float wet_gloss, int mat, bool indoor, bool shines, out float glow) {
    glow = 0.0;
    if (indoor) {
        if (shines) {
            // a room with somebody at home
            float side = 0.74 + 0.16 * abs(n.x) + 0.05 * n.z;
            float k = n.y > 0.0 ? mix(side, 0.92, n.y) : mix(side, 1.05, -n.y);
            lit += col * nt_emit(vec3(0.72, 0.43, 0.19) * (k * day.glow.w));
            glow = 0.05 * day.glow.w;
        }
        return lit;
    }
    if (day.horizon.w > 0.0) {
        // in such light colours are weak: a lawn under a lamp is a warm grey-green, not a yellow one
        float grey = dot(col, vec3(0.3, 0.55, 0.15));
        if (wet > 0.0) {
            vec3 ldiff;
            vec3 lspec;
            nt_lamps_wet(pos, n, view, wet, wet_gloss, ldiff, lspec);
            lit += mix(col, vec3(grey), 0.45) * ldiff + lspec;
        } else {
            lit += mix(col, vec3(grey), 0.45) * nt_lamps(pos, n);
        }
    }
    lit += col * nt_headlamps(pos, n);
    if (!shines) {
        return lit;
    }
    float red = step(tint.g * 1.7, tint.r);
    // a window pane is the palette's blue glass; a lamp of glass is white, yellow or red
    bool window = mat == GLASS && tint.b > tint.r;
    if (mat == LAMPGLASS) {
        // the glass of a street lamp or a porch lamp
        float on = day.horizon.w;
        glow = 0.95 * on;
        return mix(lit, nt_emit(vec3(2.3, 1.12, 0.34)), on);
    }
    if (window) {
        // somebody at home: a warm room behind the pane, one in eight the blue of a television, not the same all over
        float on = day.glow.w;
        float kind = lk_hash(ivec2(floor(w.xz * 0.5)) + 31);
        vec3 room = kind < 0.12 ? vec3(0.17, 0.28, 0.62) : mix(vec3(0.95, 0.36, 0.08), vec3(0.92, 0.56, 0.24), lk_hash(ivec2(floor(w.xz * 0.5)) + 77));
        vec2 flat_n = length(n.xz) > 0.02 ? normalize(n.xz) : vec2(1.0, 0.0);
        float along = dot(w.xz, vec2(-flat_n.y, flat_n.x));
        // shapes of the things inside and of a curtain, so that a pane is not a flat card
        room *= 0.40 + 0.75 * lk_noise(vec2(along, w.y), 4.0) + 0.35 * lk_noise(vec2(along, w.y) + 11.0, 16.0);
        glow = 0.40 * on;
        return mix(lit, nt_emit(room), on);
    }
    // any other lamp: a car's. Only the car being driven has its lamps on.
    vec3 rel = pos - day.car.xyz;
    vec3 f = day.car_dir.xyz;
    float along = dot(rel, f);
    float across = dot(rel, cross(f, vec3(0.0, 1.0, 0.0)));
    if (day.car.w > 0.0 && abs(along) < day.car_dir.w + 0.2 && abs(across) < 0.66 && rel.y > -0.2 && rel.y < 1.6) {
        glow = 0.90 * day.car.w;
        vec3 out_light = red > 0.5 ? vec3(2.6 * col.r, 0.18 * col.g, 0.18 * col.b) : col * 3.5;
        return mix(lit, nt_emit(out_light), day.car.w);
    }
    return lit;
}
