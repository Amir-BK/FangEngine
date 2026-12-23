// weather.glsl - what the weather does to the air and to what stands in it (docs/design/weather.md), for the shaders compiled with LK_TIME.
// How much of everything there is comes with the light of the hour in the day block (night.glsl: air and haze; worldvk's weather.rs);
// with all of it at zero, as without weather, nothing here changes a pixel. look.glsl includes it.

// The share of what lies `dist` away along the ray that the rain or snow in between hides: a haze that is thickest at the ground and thins
// with the height, so that from an aeroplane above it the ground is veiled and the sky is not.
float wx_haze(vec3 ray, float dist) {
    if (day.haze.x <= 0.0) {
        return 0.0;
    }
    float k = day.haze.y * ray.y;
    float x = clamp(k * dist, -80.0, 80.0);
    float path = abs(x) < 1.0e-3 ? dist : (1.0 - exp(-x)) / k;
    return 1.0 - exp(-day.haze.x * exp(-max(day.haze.z, 0.0) * day.haze.y) * path);
}

// The sky with that haze in front of it.
vec3 wx_sky(vec3 col, vec3 ray, vec3 l) {
    if (day.haze.x <= 0.0) {
        return col;
    }
    return mix(col, lk_sky(normalize(vec3(ray.x, 0.0, ray.z) + vec3(1.0e-5, 0.0, 0.0)), l), wx_haze(ray, 1.0e5));
}

const vec3 WX_SNOW = vec3(0.80, 0.85, 0.92); // lying snow, linear

// How much snow lies on soft ground at a place, 0 to 1: patches first, then all of it. A patch too small to see is its average, so that
// the chunks and the distant ground agree.
float wx_lying(vec2 p, float pixel, float cover) {
    float a = mix(0.5, lk_noise(p + 51.0, 0.125), clamp(1.6 - 0.4 * pixel, 0.0, 1.0));
    float b = mix(0.5, lk_noise(p + 77.0, 1.0), clamp(1.6 - 3.2 * pixel, 0.0, 1.0));
    float edge = 0.65 * a + 0.35 * b;
    return smoothstep(0.0, 0.22, cover * 1.25 - edge);
}

// The ground (linear) far away, with the rain or the snow on it; `up` is the height of its normal.
vec3 wx_ground(vec3 c, vec2 p, float pixel, float up) {
    if (day.air.x > 0.0) {
        c *= 1.0 - 0.30 * day.air.x;
    }
    if (day.air.y > 0.0) {
        c = mix(c, WX_SNOW, wx_lying(p, pixel, day.air.y) * smoothstep(0.45, 0.75, up) * 0.96);
    }
    return c;
}

// The rings of the drops that fall on water at p: the slope they give it. Each cell of the lattice has one drop at a time.
vec2 wx_rings(vec2 p, float t, float rain, float pixel) {
    float shown = clamp(1.6 - 3.2 * pixel * 14.0, 0.0, 1.0);
    if (rain <= 0.0 || shown <= 0.0) {
        return vec2(0.0);
    }
    vec2 g = vec2(0.0);
    for (int i = 0; i < 2; i++) {
        vec2 q = (p + float(i) * vec2(0.3125, 0.4375)) * 14.0;
        ivec2 c = ivec2(floor(q)) & 32767;
        float beat = t * (1.5 + 0.25 * float(i)) + lk_hash(c + 19 * i);
        float age = fract(beat);
        ivec2 k = c + ivec2(int(floor(beat)) & 1023, 101 * i);
        if (lk_hash(k + 5) > rain) {
            continue;
        }
        vec2 d = fract(q) - (0.30 + 0.40 * vec2(lk_hash(k + 11), lk_hash(k + 23)));
        float r = max(length(d), 1.0e-4);
        float off = (r - 0.30 * age) / 0.07;
        g += d / r * (off * exp(-off * off) * (1.0 - age) * smoothstep(0.30, 0.24, r) * smoothstep(0.02, 0.10, r));
    }
    return g * (0.30 * shown);
}
