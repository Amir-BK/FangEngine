// weather_scene.glsl - a surface of the scenery in the rain and under the snow (weather.glsl has the air and the ground far away). Included by
// look.frag when it is compiled with LK_TIME, after the materials' names and seen().

// A streak of rain and a flake: only worldvk's weather.rs makes them. All numbers below LIT are taken, so these are two that no surface can have, the
// branching trees' crowns (30 and 31) inside a house (64 more).
const int RAINDROP = 94;
const int SNOWFLAKE = 95;

// The rain and the snow in the air are not a surface: they have the light of the sky round them and of the lamps.
vec3 wx_falling(int mat, vec3 pos) {
    vec3 around = 0.5 * (day.amb_up.rgb + day.amb_side.rgb) + 0.25 * day.key.rgb;
    vec3 lamps = day.horizon.w > 0.0 ? nt_lamps(pos, vec3(0.0, 1.0, 0.0)) : vec3(0.0);
    lamps += nt_headlamps(pos, normalize(day.car.xyz - pos + vec3(0.0, 1.0e-3, 0.0)));
    return mat == SNOWFLAKE ? (around * 1.6 + lamps) * vec3(0.92, 0.95, 1.0) : around * 1.35 + 0.8 * lamps;
}

bool wx_driven(vec3 pos) {
    vec3 rel = pos - day.car.xyz;
    return day.car_dir.w > 0.0 && dot(rel, rel) < (day.car_dir.w + 0.4) * (day.car_dir.w + 0.4);
}

// The street lamps in a wet road: the long bright streak under each of them.
vec3 wx_lamps(vec3 pos, vec3 n, vec3 view, float gloss) {
    vec3 sum = vec3(0.0);
    int count = int(day.amb_below.w + 0.5);
    vec3 r = reflect(view, n);
    for (int i = 0; i < count; i++) {
        if (day.lamp[i].w < -1.5) {
            continue; // below ground
        }
        vec3 to = day.lamp[i].xyz - pos;
        float d2 = dot(to, to);
        if (d2 > 900.0) {
            continue;
        }
        vec3 dir = to * inversesqrt(max(d2, 1.0e-6));
        // rough water stretches a light up and down far more than sideways
        vec3 off = dir - r;
        off.y *= 0.30;
        float hit = exp(-dot(off, off) * gloss);
        // flares, light bars and fires: their strength is what is over 2, 4 and 6 (night_scene.glsl)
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
    return sum * (0.5 / day.zenith.w);
}

// Where puddles lie: how far a place is under (over 0) or above the water, in the noise's own measure. They stay where they are, come up small, grow
// and run together as it gets wetter. The shares are those of ZombieGame's puddle-mask.js: about a fifth of level ground when all is soaked.
float wx_puddle(vec2 p, float pixel, float wet, float soaked) {
    float a = 0.62 * lk_noise(p + 131.0, 1.0) + 0.28 * lk_noise(p + 17.0, 2.0) + 0.10 * mix(0.5, lk_noise(p + 71.0, 8.0), seen(0.125, pixel));
    return a - mix(0.80, soaked, smoothstep(0.05, 1.0, wet));
}

// `gn` is the surface's own normal, without its pattern. Changes its colour, normal and shine; returns how wet it is to the eye (0 to 1).
float wx_surface(int mat, vec3 w, vec3 pos, vec3 gn, vec3 view, float pixel, inout vec3 col, inout vec3 n, inout float spec, inout float gloss, inout float mirror, inout float through) {
    float wet = day.air.x;
    float cover = day.air.y;
    bool leafy = mat == FOLIAGE || mat == LEAF || mat == CROWN || mat == FARCROWN;
    bool hard = mat == STREET || mat == ASPHALT || mat == PAINT || mat == KERB || mat == CONCRETE;
    bool soft = mat == GROUND || mat == VERGE || mat == DIRT || mat == GRASS;
    bool roof = mat == SHINGLE || mat == TILE;
    bool car = mat == CARPAINT || mat == CARGLASS || mat == TAILLAMP || mat == ENAMEL;
    bool wall = mat == SIDING || mat == BRICK || mat == PLASTER;
    bool other = mat == WOOD || mat == BARK || mat == ROCK;
    if (!(leafy || hard || soft || roof || car || wall || other)) {
        return 0.0; // glass is wet and dry alike; people, and what has no material
    }
    float shine = 0.0;
    if (wet > 0.0) {
        float facing = smoothstep(-0.2, 0.6, gn.y);
        float dark = hard ? 0.42 : mat == DIRT || mat == VERGE || roof ? 0.38 : wall || other ? 0.28 : car ? 0.0 : mat == GROUND || mat == GRASS ? 0.30 : 0.22; // (0.30: as wx_ground has it far away)
        col *= 1.0 - dark * wet * mix(0.45, 1.0, facing);
        float film = hard ? 1.0 : roof ? 0.6 : car ? 0.5 : leafy ? 0.25 : other ? 0.3 : 0.0;
        float puddle = 0.0;
        float rim = 0.0;
        if ((hard || mat == DIRT || mat == VERGE || mat == GROUND) && gn.y > 0.99 && pos.y > 0.0) {
            float level = clamp(1.6 - 1.2 * pixel, 0.0, 1.0) * smoothstep(0.0, 0.15, wet);
            // on a slope they are smaller, not fainter
            float under = wx_puddle(w.xz, pixel, wet, hard ? 0.63 : mat == GROUND ? 0.65 : 0.62) - 0.22 * (1.0 - smoothstep(0.99, 0.997, gn.y));
            puddle = smoothstep(0.0, 0.015, under) * level;
            rim = smoothstep(0.0, 0.008, under) * (1.0 - smoothstep(0.012, 0.035, under)) * level;
            // the ground round a puddle is soaked through
            col *= 1.0 - (hard ? 0.15 : 0.30) * smoothstep(-0.07, 0.0, under) * level;
            if (soft) {
                film = max(film, 0.5 * smoothstep(-0.05, 0.0, under) * level);
            }
        }
        float c = max(dot(-view, gn), 0.0);
        float grazing = pow(1.0 - c, 5.0);
        if (film > 0.0) {
            mirror = max(mirror, wet * film * facing * (0.03 + 0.47 * grazing));
            spec = max(spec, 0.28 * wet * film * facing);
            gloss = mix(gloss, max(gloss, 60.0), wet * film);
            shine = wet * film * facing * 0.6;
        }
        if (puddle > 0.0) {
            // the small rings of every drop, and the wide ones of the big drops, which one sees from standing height
            vec2 g = wx_rings(w.xz, lk.origin.z, day.air.z, pixel) + wx_rings(0.5 * w.xz + 7.0, 0.8 * lk.origin.z, day.air.z, 0.5 * pixel);
            n = normalize(mix(n, vec3(-g.x, 1.0, -g.y), puddle));
            col *= 1.0 - 0.45 * puddle;
            // more of the sky than still water gives back, or from above a puddle is a dark stain; a bright line where the water ends
            float cp = max(dot(-view, n), 0.0);
            float back = 0.20 + 0.66 * pow(1.0 - cp, 4.0) + 0.08 * rim + 0.30 * min(length(g), 1.0);
            mirror = mix(mirror, min(back, 0.90), puddle);
            gloss = mix(gloss, 300.0, puddle);
            shine = mix(shine, 1.0, puddle);
        } else if (hard) {
            n = normalize(mix(n, gn, 0.5 * wet)); // the film of water levels the grain
        }
    }
    if (cover > 0.0 && !(car && wx_driven(pos))) {
        // ZombieGame's classes (snow-look.js SNOW_CLASSES): where on the way to full cover it begins, how steep it may be, the most there is
        float start = hard ? 0.35 : leafy || car || other ? 0.15 : 0.0;
        float most = mat == KERB ? 0.40 : hard ? 0.80 : mat == GRASS ? 0.35 : wall ? 0.0 : 1.0;
        float steep = leafy ? 0.10 : car || other ? 0.35 : 0.50;
        float a = clamp((cover - start) / (1.0 - start), 0.0, 1.0);
        float up = leafy ? 0.65 * gn.y + 0.35 * n.y : gn.y;
#ifdef PLANTS
        float lies = v_shade.y * most * smoothstep(steep - 0.05, steep + 0.30, up); // (plant.vert has worked out the noises)
#else
        float lies = wx_lying(w.xz, pixel, a) * most * smoothstep(steep - 0.05, steep + 0.30, up);
#endif
        if (mat == STREET || mat == PAINT) {
            // wheels keep two tracks a little clearer than the rest: broken up along the road by noise, not drawn as lines
            lies *= 0.75 + 0.25 * lk_noise(w.xz + 9.0, 0.5);
        }
        if (lies > 0.0) {
            if (mat == PAINT) {
                col = mix(col, vec3(0.055, 0.058, 0.065), smoothstep(0.1, 0.7, lies)); // the lines go under with the road
            }
#ifdef PLANTS
            float bump = v_shade.z;
            const float grain = 0.0;
#else
            float bump = lk_noise(w.xz, 2.0) - 0.5;
            float grain = seen(0.03, pixel) * (lk_noise(w.xz + 3.0, 64.0) - 0.5);
#endif
            col = mix(col, WX_SNOW * (1.0 + 0.10 * bump + 0.10 * grain), lies);
            n = normalize(mix(n, normalize(gn + vec3(0.10 * bump, 0.0, 0.08 * bump)), 0.85 * lies));
            mirror *= 1.0 - lies;
            spec *= 1.0 - lies;
            through *= 1.0 - lies;
            shine *= 1.0 - lies;
        }
    }
    return shine;
}
