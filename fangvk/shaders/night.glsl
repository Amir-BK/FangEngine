// night.glsl - the light of the time of day, for the shaders compiled with LK_TIME (the look with FANG_TIME set): it takes the place of
// look.glsl's fixed sun and sky, under the same names, so that the scenery, the sky and the distant ground stay one picture. Nothing is
// decided here about when: every colour and direction comes from one function of the time on the CPU (worldvk's daylight.rs), in a
// uniform block of its own. look.glsl includes it.

// The block is in the look's set (look.glsl).

const int LK_LAMPS = 48;
const int LK_STARS = 64;
const int RL_RECTS = 2 * 5; // where the rooms and the openings are in day.room (worldlib's roomlight.rs)
const int RL_LIGHTS = RL_RECTS + 2 * 128;

layout(set = LK_SET, binding = 2) uniform LkDay {
    vec4 sun;       // xyz: towards the sun (below the horizon at night), w: how much it is night (0 to 1)
    vec4 moon;      // xyz: towards the moon, w: how much the stars show
    vec4 key;       // rgb: the light that casts the shadows now (sun or moon), w: how strong the shadows are
    vec4 zenith;    // rgb: the sky overhead, w: exposure
    vec4 horizon;   // rgb: the sky at the horizon, w: street and porch lamps on
    vec4 glow;      // rgb: the sky round the sun, w: windows lit
    vec4 amb_up;    // rgb: light from the sky, w: the sun's disc
    vec4 amb_side;  // rgb, w: the moon
    vec4 amb_below; // rgb, w: number of lamps below
    vec4 car;       // xyz: the middle of the car being driven (renderer units), w: its headlamps on
    vec4 car_dir;   // xyz: the way it faces, w: half its length; 0: not a car but a
                    // torch in somebody's hand, at `car` and shining along this
    vec4 air;       // the weather (weather.glsl): how wet things are, how much snow lies, how much rain falls, clouds beyond a fair day's
    vec4 haze;      // of rain and snow: x its density at the ground, y one over its height, z the eye's height (always set); w: see mist
    vec4 who;       // xyz: the player (renderer units), w: so wide round there the scenery before the player is thinned out; 0: not
    vec4 lamp[LK_LAMPS]; // xyz: place (renderer units), w: strength, below zero for a porch lamp
    vec4 heaven;    // x: how much the moon's lit side faces us (-1 new, 1 full), y: its light (0 to 1), zw: cosine and sine of the stars' turn
    vec4 star[LK_STARS]; // the brightest stars. xyz: towards one, w: its brightness (0 to 1), plus 2 for a red one, 4 for a blue one
    vec4 mist;      // the layer of mist on the low ground (weather.glsl): x its density by unit of way (0: none), y its depth, z the height it lies at,
                    // w and haze.w the eye's place among its banks, which drift (east and south, in the noise's period)
    vec4 snow_fx;   // xy: wind vector for sastrugi/drifts, z: snow pile depth (0..1), w: snow remaining on driven car (0..1)
    vec4 room[RL_LIGHTS + 2 * 320]; // the houses nearest the eye, for roomlight.glsl. Of each of two: the corner of its footprint on the ground
                    // floor (renderer units), how much of this light counts (0: no house); the way of its front, its width and depth; the
                    // height of a storey, the lowest listed, how many, how high they reach; the first rectangle of each storey; how far the top
                    // one stands out over the others.
                    // Of a rectangle of a room: a0, a1, f0, f1; its first opening, how many, what it throws back of the sky's light, of the
                    // sun's. Of an opening: a, f, h, the way its light goes; half its size, and how open it is (then -1), or the light of the
                    // room behind it, of the sky's and of the sun's
} day;

vec3 lk_sun(vec3 l) {
    return day.key.rgb;
}

vec3 lk_ambient(vec3 n) {
    return n.y > 0.0 ? mix(day.amb_side.rgb, day.amb_up.rgb, n.y) : mix(day.amb_side.rgb, day.amb_below.rgb, -n.y);
}

// A room with nobody in it: by day what comes in at the windows, by night only a little of the blue outside, enough to walk by.
vec3 lk_room(vec3 n) {
    float side = 0.74 + 0.16 * abs(n.x) + 0.05 * n.z;
    float k = n.y > 0.0 ? mix(side, 0.92, n.y) : mix(side, 1.02, -n.y);
    // the power is out (windows below zero): what gets in at the windows does not get far
    bool dead = day.glow.w < 0.0;
    vec3 bright = dead ? vec3(0.135, 0.142, 0.165) : vec3(1.00, 0.94, 0.85);
    vec3 dark = dead ? vec3(0.015, 0.016, 0.027) : vec3(0.165, 0.165, 0.22) * min(day.amb_side.b / 0.215, 1.0);
    return mix(bright, dark, day.sun.w) * k;
}

// The length of a way through the air as the air at the ground would have it: `y` is how steeply it goes up from the eye.
float lk_air_path(float y, float dist) {
    float k = clamp(y * dist / 430.0, -60.0, 60.0);
    float mean = abs(k) < 1.0e-3 ? 1.0 : (1.0 - exp(-k)) / k;
    return dist * min(exp(-max(day.haze.z, 0.0) / 430.0) * mean, 1.0);
}

// The way to look for the colour of the far air in front of something in direction `dir`: by day along the horizon. With the sun low or gone the
// horizon glows far beyond, and a mountain in its colour stood as a red cut-out before a blue sky: then it takes the colour of the sky it stands against.
vec3 lk_air_way(vec3 dir) {
    return normalize(vec3(dir.x, max(dir.y, 0.0) * (1.0 - smoothstep(0.04, 0.36, day.sun.y)), dir.z));
}

vec3 lk_sky(vec3 ray, vec3 l) {
    float y = max(ray.y, 0.0);
    // from high up there is less air overhead: a deeper blue, and the pale band lies closer to the horizon
    float up = 1.0 - exp(-max(day.haze.z, 0.0) / 1800.0);
    vec3 col = mix(day.horizon.rgb, day.zenith.rgb * (1.0 - 0.45 * up), 1.0 - exp(-(3.2 + 3.0 * up) * y));
    float hz = exp(-5.0 * y);
    float d = max(dot(ray, day.sun.xyz), 0.0);
    // haze sends most light on nearly the way it came: a wide glow low down round the sun, and a narrow one
    col += day.glow.rgb * ((0.10 * pow(d, 6.0) + 0.05 * d * d * d) * hz + 0.07 * pow(d, 32.0) + 0.10 * pow(d, 160.0));
    // at dawn and dusk the colour lies along that whole side of the horizon
    float low = 1.0 - smoothstep(0.04, 0.36, abs(day.sun.y));
    if (low > 0.0) {
        float facing = dot(normalize(ray.xz + vec2(1.0e-5, 0.0)), normalize(day.sun.xz + vec2(1.0e-5, 0.0)));
        float side = max(facing, 0.0);
        col += day.glow.rgb * (low * 0.16 * side * side * side * exp(-11.0 * y));
        // and across from it the Earth's own shadow comes up, dull blue, under a band of rose
        float dusk = smoothstep(-0.20, -0.02, day.sun.y) * (1.0 - smoothstep(0.03, 0.15, day.sun.y)) * smoothstep(0.0, 0.8, -facing);
        if (dusk > 0.0) {
            float edge = 0.10 - 0.6 * min(day.sun.y, 0.05);
            float band = (y - edge - 0.05) / 0.09;
            col += day.glow.r * vec3(0.085, 0.035, 0.050) * (dusk * exp(-band * band));
            col *= 1.0 - dusk * vec3(0.42, 0.34, 0.20) * (1.0 - smoothstep(0.3 * edge, edge + 0.03, y));
        }
    }
    if (day.moon.w > 0.0 && y > 0.01) {
        float ag_band = exp(-pow((y - 0.13) / 0.085, 2.0));
        float ag_wave = 0.70 + 0.50 * lk_noise(ray.xz * 4.0 + vec2(0.015625 * lk.origin.z, 1.7), 1.0);
        float ag_dim = 1.0 - 0.60 * day.heaven.y * day.amb_side.w;
        col += vec3(0.008, 0.028, 0.025) * (day.moon.w * ag_band * ag_wave * ag_dim);
    }
    float shine = day.amb_side.w * day.heaven.y * day.sun.w;
    if (shine > 0.0) {
        float m = max(dot(ray, day.moon.xyz), 0.0);
        col += vec3(0.10, 0.14, 0.24) * (shine * (0.14 * pow(m, 24.0) + 0.45 * pow(m, 600.0)));
        float m_ang = acos(clamp(dot(ray, day.moon.xyz), -1.0, 1.0));
        float halo = exp(-pow((m_ang - 0.384) / 0.025, 2.0));
        col += vec3(0.075, 0.105, 0.165) * (shine * halo * (0.28 + 0.35 * day.air.w));
    }
    // 22-degree solar ice halo, sundogs (parhelia), and sun pillar in snowy air.
    // Adapted in part from dxu/wobble-fx (d5b1d66, MIT), modified.
    if (day.air.y > 0.05 && day.sun.y > 0.02 && day.air.w < 0.92 && y > 0.0) {
        float ice_halo = smoothstep(0.05, 0.55, day.air.y) * (1.0 - smoothstep(0.55, 0.92, day.air.w)) * smoothstep(0.02, 0.14, day.sun.y);
        if (ice_halo > 0.0) {
            float apart = degrees(acos(clamp(dot(ray, day.sun.xyz), -1.0, 1.0)));
            vec3 past = vec3(apart) - vec3(21.6, 21.85, 22.15);
            vec3 ring = smoothstep(-0.35, 0.30, past) * exp(-max(past, 0.0) * 0.85);
            ring = mix(vec3(dot(ring, vec3(0.34))), ring, 0.62);
            float h_deg = degrees(asin(clamp(ray.y, -1.0, 1.0)) - asin(clamp(day.sun.y, -1.0, 1.0)));
            vec2 r_xz = normalize(ray.xz + vec2(1.0e-5, 0.0));
            vec2 s_xz = normalize(day.sun.xz + vec2(1.0e-5, 0.0));
            float around = degrees(acos(clamp(dot(r_xz, s_xz), -1.0, 1.0)));
            float side = atan(h_deg, around * (r_xz.x * s_xz.y - r_xz.y * s_xz.x >= 0.0 ? 1.0 : -1.0));
            float patchy = 0.74 + 0.22 * sin(side * 2.3 + 1.0) + 0.16 * sin(side * 5.1);
            vec3 beyond = vec3(around) - vec3(21.5, 22.1, 22.9) / max(0.4, sqrt(max(1.0 - day.sun.y * day.sun.y, 0.0)));
            vec3 dogs = smoothstep(-0.45, 0.35, beyond) * exp(-max(beyond, 0.0) * vec3(0.80, 0.62, 0.55)) * exp(-(h_deg * h_deg) / (0.95 * 0.95));
            float pillar = exp(-(around * around) / (0.6 * 0.6)) * exp(-abs(h_deg) * 0.30) * smoothstep(-1.5, 1.0, h_deg);
            vec3 sum = ring * (0.48 * patchy) + dogs * 0.52 + vec3(pillar * 0.12 + 0.018 * exp(-apart * 0.035));
            col += sum * day.glow.rgb * (0.28 * ice_halo);
        }
    }
    return col;
}
