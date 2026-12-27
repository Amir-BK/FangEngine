// night_sky.glsl - the sky of the time of day with the sun or the moon, the stars and the clouds (see night.glsl, whose block it reads).
// look.glsl includes it after the clouds' own noise.

// Noise in space, 0 to 1.
float lk_noise3(vec3 q) {
    vec3 i = floor(q);
    vec3 f = q - i;
    f = f * f * (3.0 - 2.0 * f);
    ivec3 c = ivec3(i);
    ivec2 k = ivec2(c.x + c.z * 157, c.y + c.z * 113);
    ivec2 up = k + ivec2(157, 113);
    float a = mix(mix(lk_hash(k), lk_hash(k + ivec2(1, 0)), f.x), mix(lk_hash(k + ivec2(0, 1)), lk_hash(k + ivec2(1, 1)), f.x), f.y);
    float b = mix(mix(lk_hash(up), lk_hash(up + ivec2(1, 0)), f.x), mix(lk_hash(up + ivec2(0, 1)), lk_hash(up + ivec2(1, 1)), f.x), f.y);
    return mix(a, b, f.z);
}

// A direction among the stars: x to the spring point, z to the pole, turned with the hour. The pole stands 45 degrees up in the north.
vec3 lk_among_stars(vec3 ray) {
    const float R = 0.70710678;
    float south = (ray.y + ray.z) * R;
    float west = -ray.x;
    return vec3(day.heaven.z * south + day.heaven.w * west, day.heaven.w * south - day.heaven.z * west, (ray.y - ray.z) * R);
}

// Stars twinkle, low ones more.
float lk_twinkle(float key, float height) {
    float t = lk.origin.z;
    float beat = sin(t * (5.0 + 6.0 * key) + 60.0 * key) * sin(t * (3.1 + 4.0 * key) + 23.0 * key);
    return 1.0 + beat * mix(0.45, 0.12, smoothstep(0.1, 0.6, height));
}

// One star in a few of the cells of a grid among the stars, a point of a pixel or two. `more` 0 to 1: how crowded it is there.
vec3 lk_faint_stars(vec3 s, float grid, float more, float height) {
    vec3 q = s * grid;
    ivec3 c = ivec3(floor(q));
    ivec2 key = ivec2(c.x + c.z * 413, c.y * 57 + c.z * 71);
    float h = lk_hash(key);
    float from = mix(0.968, 0.915, more);
    if (h < from) {
        return vec3(0.0);
    }
    vec3 at = vec3(c) + 0.2 + 0.6 * vec3(lk_hash(key + 1), lk_hash(key + 7), lk_hash(key + 13));
    float r = length(s - normalize(at)) * grid;
    float b = (h - from) / (1.0 - from);
    float hue = lk_hash(key + 29);
    vec3 tint = mix(vec3(1.0, 0.80, 0.62), vec3(0.72, 0.84, 1.10), smoothstep(0.1, 0.7, hue));
    float low_red = 1.0 - smoothstep(0.02, 0.30, height);
    tint = mix(tint, tint * vec3(1.18, 0.84, 0.58), low_red * 0.70);
    float cbeat = sin(lk.origin.z * 7.3 + 41.0 * hue) * low_red * 0.24;
    tint *= vec3(1.0 + cbeat, 1.0, 1.0 - cbeat);
    return tint * (smoothstep(0.30, 0.05, r) * (0.05 + 0.62 * b * b * b * b) * lk_twinkle(hue, height));
}

// The stars and the Milky Way, linear light.
vec3 lk_night(vec3 ray) {
    vec3 s = lk_among_stars(ray);
    float off = dot(s, vec3(-0.8677, -0.1981, 0.4560));     // from the plane of the galaxy
    float heart = dot(s, vec3(-0.0550, -0.8734, -0.4839));  // towards its middle
    float wide = mix(0.07, 0.15, smoothstep(0.0, 1.0, heart));
    float way = exp(-off * off / (wide * wide)) * (0.30 + 0.70 * smoothstep(-0.4, 1.0, heart));
    vec3 col = vec3(0.0);
    if (way > 0.02) {
        float cloud = 0.55 * lk_noise3(s * 6.0 + 40.0) + 0.30 * lk_noise3(s * 15.0 + 80.0) + 0.15 * lk_noise3(s * 38.0 + 160.0);
        // dark dust along the middle
        float lane = (off + 0.05 * (cloud - 0.5)) / (0.35 * wide);
        float dust = exp(-lane * lane) * smoothstep(0.30, 0.60, lk_noise3(s * 9.0 + 120.0)) * smoothstep(-0.2, 0.7, heart);
        vec3 mw_col = mix(vec3(0.075, 0.095, 0.155), vec3(0.170, 0.150, 0.155), smoothstep(0.2, 1.0, heart));
        mw_col = mix(mw_col, vec3(0.22, 0.17, 0.155), smoothstep(0.35, 1.0, heart) * 0.55);
        col += mw_col * ((way - 0.02) * (0.10 + 1.7 * cloud * cloud) * (1.0 - 0.75 * dust));
    }
    col += lk_faint_stars(s, 170.0, 0.6 * way, ray.y);
    if (way > 0.08) {
        col += lk_faint_stars(normalize(s + vec3(0.17, 0.43, 0.09)), 340.0, way, ray.y) * (0.45 + 0.65 * way);
    }
    // the ones that make the constellations
    for (int i = 0; i < LK_STARS; i++) {
        vec3 to = ray - day.star[i].xyz;
        float d2 = dot(to, to);
        if (d2 < 1.6e-5) {
            float w = day.star[i].w;
            vec3 tint = w >= 4.0 ? vec3(0.70, 0.84, 1.15) : w >= 2.0 ? vec3(1.15, 0.72, 0.48) : vec3(1.0, 0.96, 0.90);
            float low_red = 1.0 - smoothstep(0.02, 0.30, ray.y);
            tint = mix(tint, tint * vec3(1.18, 0.84, 0.58), low_red * 0.65);
            float cbeat = sin(lk.origin.z * 6.8 + float(i) * 19.3) * low_red * 0.22;
            tint *= vec3(1.0 + cbeat, 1.0, 1.0 - cbeat);
            float b = w >= 4.0 ? w - 4.0 : w >= 2.0 ? w - 2.0 : w;
            float r = sqrt(d2) / (0.00105 + 0.00110 * b);
            col += tint * ((smoothstep(1.0, 0.35, r) * (0.35 + 2.0 * b) + 0.05 * b * b / (0.3 + r * r)) * lk_twinkle(fract(float(i) * 0.618), ray.y));
        }
    }
    // a shooting star now and then
    float turn = floor(lk.origin.z / 9.0);
    int n = int(turn);
    if (lk_hash(ivec2(n, 77)) > 0.55) {
        float age = (lk.origin.z - turn * 9.0) / 0.7 - 10.0 * lk_hash(ivec2(n, 5));
        if (age > 0.0 && age < 1.0) {
            float a = 6.2831853 * lk_hash(ivec2(n, 11));
            float b = 6.2831853 * lk_hash(ivec2(n, 19));
            float high = 0.35 + 0.5 * lk_hash(ivec2(n, 23));
            vec3 from = vec3(cos(a) * sqrt(1.0 - high * high), high, sin(a) * sqrt(1.0 - high * high));
            vec3 way_on = normalize(cross(from, vec3(cos(b), 0.3, sin(b))));
            float along = dot(ray - from, way_on) - 0.26 * age;
            float aside = length((ray - from) - way_on * dot(ray - from, way_on));
            if (dot(ray, from) > 0.5 && along < 0.0) {
                col += vec3(0.85, 0.95, 1.0) * (smoothstep(0.0016, 0.0003, aside) * exp(along * 26.0) * sin(3.14159 * age) * 1.4);
            }
        }
    }
    return col;
}

// The moon with its phase: its light in rgb, a where it hides the stars.
vec4 lk_moon(vec3 ray) {
    vec3 to = day.moon.xyz;
    vec3 r = (ray - to * dot(ray, to)) / 0.018; // larger than the real one, so that it reads as one
    float r2 = dot(r, r);
    if (r2 > 1.3) {
        return vec4(0.0);
    }
    float edge = sqrt(r2);
    float disc = smoothstep(1.03, 0.95, edge);
    // the lit side is the one towards the sun
    vec3 a = day.sun.xyz - to * dot(day.sun.xyz, to);
    a = a / max(length(a), 1.0e-4);
    float full = day.heaven.x;
    float z = sqrt(max(1.0 - r2, 0.0));
    float lit = smoothstep(-0.03, 0.16, dot(r, a) * sqrt(max(1.0 - full * full, 0.0)) + z * full);
    // its seas and a few bright craters, which stand still on it
    vec3 e = normalize(cross(vec3(0.0, 1.0, 0.0), to));
    vec2 f = vec2(dot(r, e), dot(r, cross(to, e)));
    float sea = 0.65 * lk_noise(f * 1.35 + 17.4, 1.0) + 0.35 * lk_noise(f * 3.1 + 5.2, 1.0);
    vec2 a2 = vec2(dot(a, e), dot(a, cross(to, e)));
    float sea_sun = 0.65 * lk_noise((f + a2 * 0.055) * 1.35 + 17.4, 1.0) + 0.35 * lk_noise((f + a2 * 0.055) * 3.1 + 5.2, 1.0);
    float term = 1.0 - abs(full);
    lit = clamp(lit + (sea - sea_sun) * 3.8 * (0.25 + 0.55 * term) * smoothstep(0.02, 0.25, lit), 0.0, 1.25);
    vec2 crater = f - vec2(0.18, -0.62);
    float face = (0.52 + 0.48 * smoothstep(0.36, 0.62, sea)) * (0.90 + 0.16 * lk_noise(f * 7.0 + 31.0, 1.0)) + 0.22 * exp(-26.0 * dot(crater, crater));
    vec3 col = mix(vec3(0.50, 0.52, 0.55), vec3(1.25, 1.22, 1.15), day.sun.w) * (face * lit);
    col += vec3(0.020, 0.028, 0.045) * (day.sun.w * face); // the Earth's light on the dark side
    // low down it is yellow, as the sun is
    col *= mix(vec3(1.05, 0.72, 0.42), vec3(1.0), smoothstep(0.02, 0.35, to.y));
    return vec4(col * (disc * day.amb_side.w), disc * day.amb_side.w);
}

// The clouds' colour: the light of the hour from above, the sky's from below.
vec3 lk_cloud_colour(float bright) {
    // at night dark shapes against the sky, barely lit from the moon's side
    vec3 shade = mix(day.amb_up.rgb * 0.55 + day.horizon.rgb * 0.45, day.horizon.rgb * 0.75, day.sun.w);
    vec3 lit = day.key.rgb * 0.34 + day.amb_up.rgb * mix(0.40, 0.12, day.sun.w) + day.glow.rgb * 0.10;
    return mix(shade, lit, bright);
}

vec3 lk_sky_full(vec3 ray, vec3 l, vec3 at) {
    vec3 col = lk_sky(ray, l);
    float d = dot(ray, day.sun.xyz);
    col += day.glow.rgb * (day.amb_up.w * (6.0 * smoothstep(0.99985, 0.99995, d) + 0.25 * pow(max(d, 0.0), 400.0)));
    vec4 moon = vec4(0.0);
    if (day.amb_side.w > 0.0) {
        moon = lk_moon(ray);
    }
    if (day.moon.w > 0.0 && ray.y > 0.0) {
        // the moon's light drowns the faint ones
        col += lk_night(ray) * (day.moon.w * smoothstep(0.0, 0.20, ray.y) * (1.0 - moon.a) * (1.0 - 0.35 * day.heaven.y * day.amb_side.w));
    }
    col += moon.rgb;
    float rise = LK_CLOUD_H - at.y;
    if (lk.vol.w <= 0.0 && ray.y > 0.015 && rise > 1.0) {
        vec2 p = at.xz + ray.xz * (rise / ray.y);
        float n = lk_cloud_field(p);
        float a = smoothstep(0.52, 0.70, lk_thick(n));
        float m = lk_cloud_field(p + l.xz * 60.0);
        float bright = clamp(0.80 + 2.2 * (n - m), 0.45, 1.15);
        vec3 c = lk_cloud_colour(bright) + day.key.rgb * 0.12 * pow(max(dot(ray, l), 0.0), 8.0);
        a *= smoothstep(0.015, 0.16, ray.y) * mix(0.92, 0.55, day.sun.w);
        col = mix(col, c, a);
    }
    return wx_sky(col, ray, l);
}
