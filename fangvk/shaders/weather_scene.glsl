// weather_scene.glsl - a surface of the scenery in the rain and under the snow (weather.glsl has the air and the ground far away). Included by
// look.frag when it is compiled with LK_TIME, after the materials' names and seen().
// Adapted in part from dxu/wobble-fx (d5b1d66, MIT), modified: sastrugi ledges, prismatic sparkles, multi-bounce blue shadows, spindrift veil.

// A streak of rain, a flake, and the close 3D displaced snow blanket. All numbers below LIT are taken, so these use free slots inside INDOOR.
const int SNOWPACK = 92;
const int RAINDROP = 94;
const int SNOWFLAKE = 95;

// The rain and the snow in the air are not a surface: they have the light of the sky round them and of the lamps.
vec3 wx_falling(int mat, vec3 pos, vec3 tint) {
    vec3 around = 0.5 * (day.amb_up.rgb + day.amb_side.rgb) + 0.25 * day.key.rgb;
    vec3 lamps = day.horizon.w > 0.0 ? nt_lamps(pos, vec3(0.0, 1.0, 0.0)) : vec3(0.0);
    lamps += nt_headlamps(pos, normalize(day.car.xyz - pos + vec3(0.0, 1.0e-3, 0.0)));
    return mat == SNOWFLAKE ? (around * 1.6 + lamps) * vec3(0.92, 0.95, 1.0) * tint : around * 1.35 + 0.8 * lamps;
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

// Asymmetric wind-leaned drift wave: gentle windward ramp, steeper leeward face.
float wx_leaning(vec2 p, vec2 wind_dir, float size, float lean, float seed) {
    vec2 perp = vec2(-wind_dir.y, wind_dir.x);
    vec2 q = vec2(dot(p, wind_dir), dot(p, perp)) / size * vec2(0.72, 1.0) + seed;
    float h = lk_noise(q, 1.0) - 0.5;
    return lk_noise(q - vec2(lean * h, 0.0), 1.0) - 0.5;
}

// Shallow wind-eroded snow steps (sastrugi ledges) curving around wind-swept rises.
float wx_ledges(vec2 p, vec2 wind_dir, float h) {
    vec2 perp = vec2(-wind_dir.y, wind_dir.x);
    vec2 q = vec2(dot(p, wind_dir), dot(p, perp));
    vec2 bend = vec2(lk_noise(q * 0.6 + 9.0, 1.0) - 0.5, lk_noise(q * 0.6 + 31.0, 1.0) - 0.5);
    float level = h * 5.0 + 1.8 * (lk_noise(q * vec2(0.26, 0.95) + 0.85 * bend, 1.0) - 0.5) + 0.30 * (lk_noise(q * vec2(0.9, 2.6) + 5.0, 2.0) - 0.5);
    float f = fract(level);
    float sheet = floor(level);
    float here = smoothstep(-0.1, 0.5, lk_noise(q * vec2(0.4, 0.7) + sheet * 3.3, 1.0) - 0.5);
    float down = smoothstep(0.0, 0.68, f);
    float up = smoothstep(0.62, 1.0, f);
    return (up - down) * here;
}

// The way the winds that carved the snow blew. It is not the wind of the moment: `p` is up to 4096 units long, so a pattern laid along that would
// slide over the ground, many units a second, whenever the wind turns.
const vec2 WX_CARVED = vec2(0.8486, 0.5291);

// Anisotropic wind-sculpted snow ripples and eroded ledges stretched along the prevailing wind direction.
float wx_sastrugi(vec2 p, float pixel) {
    float show = seen(0.35, pixel);
    if (show <= 0.0) {
        return 0.0;
    }
    float lean_a = wx_leaning(p, WX_CARVED, 2.6, 0.60, 19.0);
    float lean_b = wx_leaning(p, WX_CARVED, 0.85, 0.50, 57.0);
    float h = lean_a * 0.68 + lean_b * 0.32;
    float ledge = wx_ledges(p, WX_CARVED, h) * 0.35;
    return (h + ledge) * show;
}

// Chromatic rainbow tint for prismatic ice-crystal glints.
vec3 wx_rainbow(float x) {
    return clamp(1.5 - abs(4.0 * vec3(x) - vec3(1.0, 2.0, 3.0)), 0.0, 1.0);
}

// Procedural anti-aliased prismatic power-law ice-crystal glints (never shimmers at distance).
vec3 wx_snow_sparkle(vec2 p, vec3 n, vec3 view, vec3 l, float pixel, float fresh) {
    float show = seen(0.03, pixel) * fresh * (1.0 - 0.85 * day.air.w);
    if (show <= 0.0 || l.y <= 0.02) {
        return vec3(0.0);
    }
    vec3 h = normalize(l - view);
    vec3 glint = vec3(0.0);
    // Two staggered micro-crystal grids; test 4 facets per crystal for crisp view-dependent flashes.
    for (int i = 0; i < 2; i++) {
        float freq = i == 0 ? 32.0 : 64.0;
        ivec2 m = ivec2(int(4096.0 * freq) - 1);
        ivec2 cell = ivec2(floor(p * freq)) & m;
        float r0 = lk_hash(cell + ivec2(17 * i, 53 * i));
        if (r0 < 0.68) {
            continue;
        }
        float lined = 0.0;
        for (int k = 0; k < 4; k++) {
            float ra = lk_hash(cell + ivec2(97 + 23 * k, 29 + 41 * i));
            float rb = lk_hash(cell + ivec2(193 + 11 * k, 71 + 13 * i + 7 * k));
            vec3 micro_n = normalize(n * 1.25 + vec3(ra - 0.5, 0.25, rb - 0.5) * 0.72);
            lined = max(lined, dot(micro_n, h));
        }
        float flash = smoothstep(0.988, 1.0, lined);
        if (flash <= 0.0) {
            continue;
        }
        float luck = lk_hash(cell + ivec2(131, 47 * i + 19));
        float l2 = luck * luck;
        float l6 = l2 * l2 * l2;
        float l18 = l6 * l6 * l6;
        // Power-law sparkle brightness: most crystals stay subtle while rare ones blaze like diamonds.
        float strength = (0.06 + 0.16 * luck + 0.90 * l6 + 4.0 * l18) * (i == 0 ? 1.0 : 0.78);
        vec3 col = vec3(flash * strength);
        if (lk_hash(cell + ivec2(211, 37 * i + 5)) < 0.28) {
            float hue = fract(r0 + (1.0 - lined) / 0.012);
            col *= mix(vec3(1.0), 2.1 * wx_rainbow(hue), 0.58);
        }
        glint = max(glint, col);
    }
    return glint * show;
}

// Low wind-driven ground spindrift ribbon pattern scrolling downwind, one of eight ways (`way`, in eighths of a circle).
float wx_spindrift_way(vec2 p, float way, float t) {
    vec2 wind_dir = vec2(cos(way * 0.78539816), sin(way * 0.78539816));
    vec2 perp = vec2(-wind_dir.y, wind_dir.x);
    vec2 q = vec2(dot(p, wind_dir), dot(p, perp));
    float gone = t * 2.4;
    float bend = 0.55 * (lk_noise(vec2((q.x - gone) * 0.22, q.y * 0.30), 1.0) - 0.5)
               + 0.30 * (lk_noise(vec2((q.x - gone * 0.9) * 0.55, q.y * 0.50 + 30.0), 1.0) - 0.5);
    float lanes = lk_noise(vec2((q.x - gone) * 0.15, (q.y + bend) * 2.1), 1.0)
                + 0.55 * lk_noise(vec2((q.x - gone * 1.15) * 0.42, (q.y + bend) * 5.6 + 20.0), 1.0);
    return smoothstep(0.55, 1.35, lanes);
}

// The ways are fixed and a turn of the wind fades from one to the next, or the ribbons would swing about a far corner of the world (as wd_wave in
// wind.glsl). `wind` is not 0.
float wx_spindrift_ribbon(vec2 p, vec2 wind, float t) {
    float turn = atan(wind.y, wind.x) * 1.27323954;
    float way = floor(turn);
    return mix(wx_spindrift_way(p, way, t), wx_spindrift_way(p, way + 1.0, t), smoothstep(0.0, 1.0, turn - way));
}

// Toroidal 512x512 u_snow deformation map bounds (16 ru x 16 ru = 48 m x 48 m around the camera).
const float SNOW_SPAN = 16.0;
const float SNOW_HALF = 8.0;
const float SNOW_INV_SPAN = 1.0 / 16.0;
const float SNOW_SIDE = 512.0;

// Chebyshev window mask: 1.0 inside +/-6.2 ru, smoothly fades to 0.0 by +/-7.6 ru (12.8-texel safety margin inside +/-8.0 ru).
float wx_snow_window(vec2 rel_xz) {
    float box_d = max(abs(rel_xz.x), abs(rel_xz.y));
    return 1.0 - smoothstep(SNOW_HALF - 1.8, SNOW_HALF - 0.40, box_d);
}

// 4-tap hardware-accelerated C2-continuous cubic B-spline reconstruction of u_snow.
vec4 wx_snow_bicubic(vec2 p) {
    vec2 tc = fract(p * SNOW_INV_SPAN) * SNOW_SIDE - 0.5;
    vec2 i = floor(tc);
    vec2 f = tc - i;
    vec2 f2 = f * f;
    vec2 f3 = f2 * f;
    vec2 w0 = (1.0 / 6.0) * (-f3 + 3.0 * f2 - 3.0 * f + 1.0);
    vec2 w1 = (1.0 / 6.0) * (3.0 * f3 - 6.0 * f2 + 4.0);
    vec2 w2 = (1.0 / 6.0) * (-3.0 * f3 + 3.0 * f2 + 3.0 * f + 1.0);
    vec2 w3 = (1.0 / 6.0) * f3;
    vec2 g0 = w0 + w1;
    vec2 g1 = w2 + w3;
    vec2 h0 = (i - 0.5 + w1 / g0) * (1.0 / SNOW_SIDE);
    vec2 h1 = (i + 1.5 + w3 / g1) * (1.0 / SNOW_SIDE);
    vec4 s00 = textureLod(u_snow, fract(vec2(h0.x, h0.y)), 0.0);
    vec4 s10 = textureLod(u_snow, fract(vec2(h1.x, h0.y)), 0.0);
    vec4 s01 = textureLod(u_snow, fract(vec2(h0.x, h1.y)), 0.0);
    vec4 s11 = textureLod(u_snow, fract(vec2(h1.x, h1.y)), 0.0);
    return mix(mix(s00, s10, g1.x), mix(s01, s11, g1.x), g1.y);
}

// Bounded cubic B-spline sample of u_snow; returns neutral snow immediately outside the toroidal window.
vec4 wx_snow_sample(vec2 p, vec2 rel_xz) {
    float mask = wx_snow_window(rel_xz);
    if (mask <= 0.0) {
        return vec4(0.0, 0.0, 0.0, 0.5);
    }
    vec4 s = wx_snow_bicubic(p);
    return vec4(s.rgb * mask, mix(0.5, s.a, mask));
}

// 8-tap exact analytical C1-continuous cubic B-spline height gradient of u_snow.
vec2 wx_snow_grad(vec2 p, float mask) {
    if (mask <= 0.0) {
        return vec2(0.0);
    }
    vec2 tc = fract(p * SNOW_INV_SPAN) * SNOW_SIDE - 0.5;
    vec2 i = floor(tc);
    vec2 f = tc - i;
    vec2 f2 = f * f;
    vec2 f3 = f2 * f;
    vec2 w0 = (1.0 / 6.0) * (-f3 + 3.0 * f2 - 3.0 * f + 1.0);
    vec2 w1 = (1.0 / 6.0) * (3.0 * f3 - 6.0 * f2 + 4.0);
    vec2 w2 = (1.0 / 6.0) * (-3.0 * f3 + 3.0 * f2 + 3.0 * f + 1.0);
    vec2 w3 = (1.0 / 6.0) * f3;
    vec2 g0 = w0 + w1;
    vec2 g1 = w2 + w3;
    vec2 h0 = (i - 0.5 + w1 / g0) * (1.0 / SNOW_SIDE);
    vec2 h1 = (i + 1.5 + w3 / g1) * (1.0 / SNOW_SIDE);
    vec2 nw1p = 2.0 * f - 1.5 * f2;
    vec2 w3p = 0.5 * f2;
    vec2 d = 0.5 + f - f2;
    vec2 u0 = (i - 0.5 + nw1p / d) * (1.0 / SNOW_SIDE);
    vec2 u1 = (i + 1.5 + w3p / d) * (1.0 / SNOW_SIDE);
    const vec3 HW = vec3(-1.15, 0.72, -0.10);
    float gx0 = dot(textureLod(u_snow, fract(vec2(u1.x, h0.y)), 0.0).rgb - textureLod(u_snow, fract(vec2(u0.x, h0.y)), 0.0).rgb, HW);
    float gx1 = dot(textureLod(u_snow, fract(vec2(u1.x, h1.y)), 0.0).rgb - textureLod(u_snow, fract(vec2(u0.x, h1.y)), 0.0).rgb, HW);
    float gy0 = dot(textureLod(u_snow, fract(vec2(h0.x, u1.y)), 0.0).rgb - textureLod(u_snow, fract(vec2(h0.x, u0.y)), 0.0).rgb, HW);
    float gy1 = dot(textureLod(u_snow, fract(vec2(h1.x, u1.y)), 0.0).rgb - textureLod(u_snow, fract(vec2(h1.x, u0.y)), 0.0).rgb, HW);
    return vec2(d.x * mix(gx0, gx1, g1.y), d.y * mix(gy0, gy1, g1.x)) * mask;
}

// View-adaptive Parallax Occlusion Mapping over the toroidal 512x512 u_snow deformation map.
// Returns shifted world XZ and fills `out_tr` with (carved, berm, tread, drift).
vec2 wx_snow_pom(vec2 wxz, vec2 rel_xz, vec3 view, float dist, float depth, float pixel, out vec4 out_tr) {
    float mask = wx_snow_window(rel_xz);
    if (mask <= 0.0) {
        out_tr = vec4(0.0, 0.0, 0.0, 0.5);
        return wxz;
    }
    vec4 raw = wx_snow_sample(wxz, rel_xz);
    out_tr = raw;
    float fade = mask * (1.0 - smoothstep(4.5, 6.8, dist));
    bool has_track = (raw.r + raw.g) >= 0.004;
    if (fade <= 0.01 || (!has_track && depth < 0.35)) {
        return wxz;
    }
    float pom_depth = (0.044 + 0.028 * depth) * fade;
    vec2 ray = (view.xz / max(-view.y, 0.28)) * pom_depth;
    // Clamp extreme grazing offset so tracks stay coherent at low angles.
    float rlen = length(ray);
    if (rlen > 0.22) {
        ray *= 0.22 / rlen;
    }
    const int STEPS = 8;
    float layer_h = 1.0 / float(STEPS);
    vec2 step_xz = ray * layer_h;
    vec2 cur_xz = wxz;
    float cur_layer = 0.0;
    float prev_diff = 0.0;
    float h = 0.0;
    vec4 samp = raw;
    for (int i = 0; i < STEPS; i++) {
        if (has_track) {
            vec2 cur_rel = rel_xz + (cur_xz - wxz);
            samp = wx_snow_sample(cur_xz, cur_rel);
        } else {
            samp = vec4(0.0, 0.0, 0.0, 0.5);
        }
        float sastr = wx_sastrugi(cur_xz, pixel) * 0.14 * depth;
        // Surface height in 0..1 space (1 = highest berm crest, 0 = deep rut floor)
        h = clamp(0.60 + 0.38 * samp.g - 0.88 * samp.r + sastr, 0.0, 1.0);
        float surface_depth = 1.0 - h;
        float diff = surface_depth - cur_layer;
        if (diff <= 0.0) {
            if (i > 0) {
                float w = prev_diff / max(prev_diff - diff, 1.0e-4);
                cur_xz -= step_xz * (1.0 - clamp(w, 0.0, 1.0));
                if (has_track) {
                    vec2 hit_rel = rel_xz + (cur_xz - wxz);
                    samp = wx_snow_sample(cur_xz, hit_rel);
                }
            }
            break;
        }
        prev_diff = diff;
        cur_xz += step_xz;
        cur_layer += layer_h;
    }
    out_tr = samp;
    return cur_xz;
}

// Reconstructs smooth C1-continuous height-gradient normal from u_snow + sastrugi ripples.
vec3 wx_snow_normal(vec2 p, vec2 rel_xz, float has_track, vec3 base_n, float depth, float pixel, float bump) {
    float mask = wx_snow_window(rel_xz);
    vec2 tr_grad = vec2(0.0);
    if (mask > 0.0 && has_track > 0.0005) {
        tr_grad = wx_snow_grad(p, mask) * (4.4 * (0.45 + 0.55 * depth));
    }
    float s_c = wx_sastrugi(p, pixel);
    float s_x = wx_sastrugi(p + vec2(0.25, 0.0), pixel);
    float s_z = wx_sastrugi(p + vec2(0.0, 0.25), pixel);
    vec2 sa_grad = vec2(s_x - s_c, s_z - s_c) * (1.05 * depth);
    vec2 grad = tr_grad + sa_grad;
    return normalize(base_n + vec3(-grad.x + 0.10 * bump, 0.0, -grad.y + 0.08 * bump));
}

// SOTA optical snow shading shared by both the 3D displaced snowpack and terrain/road snow cover.
// Outputs updated col, n, spec, gloss, mirror, through, shine, and fills out_wrap / out_sss_tint / out_sparkle.
void wx_snow_optical(
    vec2 wxz,
    vec2 rel_xz,
    vec3 gn,
    vec3 view,
    vec3 l,
    float dist,
    float pixel,
    float lies,
    float is_road,
    bool allow_pom,
    inout vec3 col,
    inout vec3 n,
    inout float spec,
    inout float gloss,
    inout float mirror,
    inout float through,
    inout float shine,
    out float out_wrap,
    out vec3 out_shadow_tint,
    out vec3 out_sparkle
) {
    out_wrap = 0.0;
    out_shadow_tint = vec3(1.0);
    out_sparkle = vec3(0.0);
    if (lies <= 0.0) {
        return;
    }
    float depth = day.snow_fx.z;
    float wlen = length(day.snow_fx.xy);

    vec4 tr = vec4(0.0, 0.0, 0.0, 0.5);
    vec2 p = wxz;
    float mask = wx_snow_window(rel_xz);
    if (mask > 0.0) {
        if (allow_pom && dist < 7.2) {
            p = wx_snow_pom(wxz, rel_xz, view, dist, depth, pixel, tr);
        } else {
            tr = wx_snow_sample(wxz, rel_xz);
        }
    }
    float carved = clamp(tr.r, 0.0, 1.0);
    float berm = clamp(tr.g, 0.0, 1.0);
    float tread = clamp(tr.b, 0.0, 1.0);

    // Reveal underlying wet road/soil at bottom of very deep carved tracks.
    float reveal = smoothstep(0.68, 0.96, carved) * mix(0.62, 0.90, is_road);
    float snow_amt = lies * (1.0 - reveal);

    float bump = lk_noise(p, 2.0) - 0.5;
    float grain = seen(0.03, pixel) * (lk_noise(p + 3.0, 64.0) - 0.5);
    float sastr = wx_sastrugi(p, pixel) * depth;

    // Bright cool-white fresh powder vs darker blue-grey compacted snow inside tracks.
    vec3 fresh_col = vec3(0.86, 0.90, 0.96) * (1.0 + 0.08 * bump + 0.09 * grain + 0.18 * sastr);
    vec3 packed_col = vec3(0.56, 0.65, 0.78) * (1.0 + 0.06 * grain - 0.16 * tread);
    vec3 snow_col = mix(fresh_col, packed_col, clamp(carved * 0.85 + tread * 0.25, 0.0, 1.0));

    // Multi-bounce glacial blue-shift in track cavities (ice absorbs red first on every bounce).
    float cav_ao = 1.0 - 0.50 * carved * (1.0 - 0.42 * berm);
    vec3 keeps = vec3(0.68, 0.80, 0.91);
    vec3 bounce_blue = vec3(cav_ao) / (vec3(1.0) - keeps * (1.0 - cav_ao));
    snow_col *= bounce_blue;
    // Slight bright highlight lift and thin-rim cyan translucency on pushed-up berm crests.
    float rim_thin = berm * (1.0 - carved);
    snow_col *= mix(vec3(1.0), vec3(1.04, 1.08, 1.12), rim_thin);

    // Shader-driven ground spindrift veil skimming across snow in high wind.
    if (wlen > 0.45 && day.air.y > 0.30 && dist < 40.0) {
        float ribbon = wx_spindrift_ribbon(wxz, day.snow_fx.xy, lk.origin.z);
        float veil = ribbon * smoothstep(0.45, 0.95, wlen) * min(1.0, 0.11 / (max(-view.y, 0.0) + 0.06)) * 0.28 * snow_amt;
        float toward = pow(max(dot(-view, l), 0.0), 5.0);
        vec3 blown = mix(vec3(0.82, 0.88, 0.96), vec3(1.0, 0.96, 0.90), toward * 0.55) * (0.95 + 0.30 * toward);
        snow_col = mix(snow_col, blown, clamp(veil, 0.0, 0.55));
    }

    col = mix(col, snow_col, snow_amt);

    vec2 p_rel = rel_xz + (p - wxz);
    vec3 sn = wx_snow_normal(p, p_rel, tr.r + tr.g, gn, depth, pixel, bump);
    n = normalize(mix(n, sn, clamp(0.88 * snow_amt + 0.45 * carved * lies, 0.0, 1.0)));

    // Cold compacted sheen inside tire treads; matte powder everywhere else.
    float rut_spec = (0.14 * tread + 0.06 * carved) * (0.4 + 0.6 * is_road);
    mirror = mix(mirror * (1.0 - snow_amt), 0.14 * reveal * is_road, reveal);
    spec = mix(spec * (1.0 - snow_amt), max(rut_spec, 0.22 * reveal * is_road), max(snow_amt, reveal));
    gloss = mix(gloss, mix(26.0, 48.0, tread), snow_amt);
    through *= 1.0 - snow_amt;
    shine *= 1.0 - snow_amt;

    // Subsurface scattering wrap + multi-bounce blue shadow scatter + prismatic crystal sparkles.
    out_wrap = 0.38 * snow_amt;
    out_shadow_tint = mix(vec3(1.0), bounce_blue * vec3(0.90, 0.96, 1.10), snow_amt * (0.60 + 0.40 * carved));
    float fresh = clamp(1.0 - 0.78 * carved, 0.0, 1.0) * snow_amt;
    out_sparkle = wx_snow_sparkle(p, n, view, l, pixel, fresh) * (1.0 + 0.6 * berm);
}

// `gn` is the surface's own normal, without its pattern. Changes its colour, normal and shine; returns how wet it is to the eye (0 to 1).
float wx_surface(int mat, vec3 w, vec3 pos, vec3 gn, vec3 view, vec3 l, float dist, vec2 rel_xz, float pixel, inout vec3 col, inout vec3 n, inout float spec, inout float gloss, inout float mirror, inout float through, inout float out_wrap, inout vec3 out_shadow_tint, inout vec3 out_sparkle) {
    out_wrap = 0.0;
    out_shadow_tint = vec3(1.0);
    out_sparkle = vec3(0.0);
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
    if (cover > 0.0) {
        // Driven car sheds snow as speed builds (day.snow_fx.w).
        float eff_cover = (car && wx_driven(pos)) ? day.snow_fx.w : cover;
        if (eff_cover > 0.005) {
            // ZombieGame's classes (snow-look.js SNOW_CLASSES): where on the way to full cover it begins, how steep it may be, the most there is
            float start = hard ? 0.35 : leafy || car || other ? 0.15 : 0.0;
            float most = mat == KERB ? 0.45 : hard ? 0.86 : mat == GRASS ? 0.35 : wall ? 0.0 : 1.0;
            float steep = leafy ? 0.10 : car || other ? 0.35 : 0.50;
            float a = clamp((eff_cover - start) / (1.0 - start), 0.0, 1.0);
            float up = leafy ? 0.65 * gn.y + 0.35 * n.y : gn.y;
#ifdef PLANTS
            float lies = v_shade.y * most * smoothstep(steep - 0.05, steep + 0.30, up); // (plant.vert has worked out the noises)
#else
            float lies = wx_lying(w.xz, pixel, a) * most * smoothstep(steep - 0.05, steep + 0.30, up);
#endif
            if (mat == STREET || mat == PAINT) {
                // wheels keep two tracks a little clearer than the rest: broken up along the road by noise, not drawn as lines
                lies *= 0.78 + 0.22 * lk_noise(w.xz + 9.0, 0.5);
            }
            if (lies > 0.0) {
                if (mat == PAINT) {
                    col = mix(col, vec3(0.055, 0.058, 0.065), smoothstep(0.1, 0.7, lies)); // the lines go under with the road
                }
#ifdef PLANTS
                float bump = v_shade.z;
                const float grain = 0.0;
                col = mix(col, WX_SNOW * (1.0 + 0.10 * bump + 0.10 * grain), lies);
                n = normalize(mix(n, normalize(gn + vec3(0.10 * bump, 0.0, 0.08 * bump)), 0.85 * lies));
                mirror *= 1.0 - lies;
                spec *= 1.0 - lies;
                through *= 1.0 - lies;
                shine *= 1.0 - lies;
                out_wrap = 0.32 * lies;
                out_shadow_tint = mix(vec3(1.0), vec3(0.80, 0.89, 1.10), lies * 0.55);
#else
                bool is_ground_like = (soft || hard) && gn.y > 0.75 && pos.y > -0.05;
                if (is_ground_like) {
                    float is_rd = hard ? 1.0 : 0.0;
                    wx_snow_optical(w.xz, rel_xz, gn, view, l, dist, pixel, lies, is_rd, true, col, n, spec, gloss, mirror, through, shine, out_wrap, out_shadow_tint, out_sparkle);
                } else {
                    float bump = lk_noise(w.xz, 2.0) - 0.5;
                    float grain = seen(0.03, pixel) * (lk_noise(w.xz + 3.0, 64.0) - 0.5);
                    col = mix(col, vec3(0.86, 0.90, 0.96) * (1.0 + 0.10 * bump + 0.10 * grain), lies);
                    n = normalize(mix(n, normalize(gn + vec3(0.10 * bump, 0.0, 0.08 * bump)), 0.85 * lies));
                    mirror *= 1.0 - lies;
                    spec *= 1.0 - lies;
                    through *= 1.0 - lies;
                    shine *= 1.0 - lies;
                    out_wrap = 0.34 * lies;
                    out_shadow_tint = mix(vec3(1.0), vec3(0.78, 0.88, 1.10), lies * 0.5);
                    out_sparkle = wx_snow_sparkle(w.xz, n, view, l, pixel, lies * 0.85);
                }
#endif
            }
        }
    }
    return shine;
}
