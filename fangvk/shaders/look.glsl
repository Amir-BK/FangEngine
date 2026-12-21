// look.glsl - what the shaders of the richer look share (FANG_VK_LOOK=1): the light of the sun and the sky, the sky itself with its clouds,
// the haze, the tone curve, and noise that is a function of the place in the world. Included by look.frag, and by sky.frag and far.frag
// when they are compiled with LOOK, so that the scenery, the distant ground and the sky agree at every seam.
//
// Colours: the vertex colours are sRGB; the light is worked out in linear light and lk_finish brings it back.
// Places: renderer units (3 m each) in a frame that repeats every 4096 units. The noise repeats with it, so nothing jumps when the
// renderer's origin moves.

float lk_hash(ivec2 i) {
    uvec2 p = uvec2(i) * uvec2(0x27d4eb2du, 0x165667b1u);
    uint h = p.x ^ (p.y * 0x9e3779b1u);
    h ^= h >> 15;
    h *= 0x85ebca6bu;
    h ^= h >> 13;
    h *= 0xc2b2ae35u;
    h ^= h >> 16;
    return float(h & 0xffffffu) / 16777216.0;
}

// Value noise with `freq` cells to a unit; freq has to be a power of two (1/1024 to 128), so that the cells fit the frame's period.
float lk_noise(vec2 p, float freq) {
    vec2 q = p * freq;
    vec2 i = floor(q);
    vec2 f = q - i;
    f = f * f * (3.0 - 2.0 * f);
    ivec2 m = ivec2(int(4096.0 * freq) - 1);
    ivec2 c = ivec2(i) & m;
    ivec2 d = (c + ivec2(1)) & m;
    float a = mix(lk_hash(c), lk_hash(ivec2(d.x, c.y)), f.x);
    float b = mix(lk_hash(ivec2(c.x, d.y)), lk_hash(d), f.x);
    return mix(a, b, f.y);
}

vec3 lk_linear(vec3 c) {
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
}

// The sun's light by its height: white high up, golden near the horizon.
vec3 lk_sun(vec3 l) {
    float h = smoothstep(0.02, 0.75, l.y);
    return mix(vec3(1.0, 0.62, 0.34), vec3(1.0, 0.93, 0.82), h) * mix(1.9, 3.3, h);
}

// The light of the sky and of the ground around, from the direction the surface faces.
vec3 lk_ambient(vec3 n) {
    vec3 sky = vec3(0.50, 0.68, 1.00) * 0.82;
    vec3 side = vec3(0.60, 0.64, 0.70) * 0.55;
    vec3 below = vec3(0.34, 0.30, 0.22) * 0.55;
    return n.y > 0.0 ? mix(side, sky, n.y) : mix(side, below, -n.y);
}

// The light in a room by day: what comes in at the windows and goes round between the walls, a little warm, brightest on the ceiling
// (which the floor lights) and different on walls that meet, so that corners show.
vec3 lk_room(vec3 n) {
    float side = 0.74 + 0.16 * abs(n.x) + 0.05 * n.z;
    float k = n.y > 0.0 ? mix(side, 0.92, n.y) : mix(side, 1.02, -n.y);
    return vec3(1.00, 0.94, 0.85) * k;
}

// The sky without clouds, in linear light.
vec3 lk_sky(vec3 ray, vec3 l) {
    float y = max(ray.y, 0.0);
    float d = max(dot(ray, l), 0.0);
    vec3 top = vec3(0.105, 0.265, 0.70);
    vec3 low = vec3(0.56, 0.71, 0.90);
    vec3 col = mix(low, top, 1.0 - exp(-3.2 * y));
    // the haze round the sun, wide and warm near the horizon
    vec3 warm = lk_sun(l);
    float hz = exp(-5.0 * y);
    col += warm * (0.10 * pow(d, 6.0) * hz + 0.07 * pow(d, 32.0));
    return col;
}

float lk_cloud_field(vec2 p) {
    float n = 0.50 * lk_noise(p, 1.0 / 512.0) + 0.27 * lk_noise(p + 37.0, 1.0 / 256.0) + 0.14 * lk_noise(p + 91.0, 1.0 / 128.0) + 0.09 * lk_noise(p + 13.0, 1.0 / 32.0);
    return n;
}

const float LK_CLOUD_H = 500.0; // units: 1,500 m

// The sky with the sun's disc and a layer of fair-weather clouds. `at` is the eye's place in the world.
vec3 lk_sky_full(vec3 ray, vec3 l, vec3 at) {
    vec3 col = lk_sky(ray, l);
    float d = dot(ray, l);
    col += lk_sun(l) * (6.0 * smoothstep(0.99985, 0.99995, d) + 0.25 * pow(max(d, 0.0), 400.0));
    float rise = LK_CLOUD_H - at.y;
    if (ray.y > 0.015 && rise > 1.0) {
        vec2 p = at.xz + ray.xz * (rise / ray.y);
        float n = lk_cloud_field(p);
        float a = smoothstep(0.52, 0.70, n);
        // lit from the sun's side: the field a little way towards the sun tells how much cloud is in between
        float m = lk_cloud_field(p + l.xz * 60.0);
        float bright = clamp(0.80 + 2.2 * (n - m), 0.45, 1.15);
        vec3 c = mix(vec3(0.62, 0.68, 0.78), vec3(1.0, 0.97, 0.92) * 1.25, bright) + lk_sun(l) * 0.12 * pow(max(d, 0.0), 8.0);
        a *= smoothstep(0.015, 0.16, ray.y) * 0.92;
        col = mix(col, c, a);
    }
    return col;
}

// How much of the sun the clouds let through to a point of the ground.
float lk_cloud_shade(vec3 at, vec3 l) {
    vec2 p = at.xz + l.xz * ((LK_CLOUD_H - at.y) / max(l.y, 0.15));
    return 1.0 - 0.55 * smoothstep(0.54, 0.72, lk_cloud_field(p));
}

// The haze between the eye and a point `rel` away: a blue veil that grows slowly with distance, and the edge of the view
// (start to end, as the plain look has it), both in the colour of the sky at the horizon that way.
vec3 lk_haze(vec3 col, vec3 rel, vec3 l, float start, float end) {
    float dist = length(rel);
    vec3 dir = rel / max(dist, 1.0e-4);
    float edge = clamp((dist - start) / max(end - start, 1.0e-4), 0.0, 1.0);
    float veil = 0.55 * (1.0 - exp(-dist / 5200.0));
    float f = max(edge * edge * (3.0 - 2.0 * edge), veil);
    return mix(col, lk_sky(normalize(vec3(dir.x, 0.0, dir.z)), l), f);
}

// The world's own greens are the plain look's, bright and a little blue; in real light grass and leaves are darker and yellower.
vec3 lk_green(vec3 c) {
    float g = clamp((c.g - max(c.r, c.b)) / max(c.g, 1.0e-3) * 3.0, 0.0, 1.0);
    return mix(c, c * vec3(0.80, 0.60, 0.42), g);
}

// The ground's colour (linear) with its wide patches, for the chunks and for the distant ground alike, so that no ring shows where one
// takes over from the other. A patch smaller than a few pixels (`pixel` units each) becomes its average.
vec3 lk_ground(vec3 c, vec2 p, float pixel) {
    float green = clamp((c.g - max(c.r, c.b)) * 14.0, 0.0, 1.0);
    c = lk_green(c);
    float a = mix(0.5, lk_noise(p, 0.125), clamp(1.6 - 0.4 * pixel, 0.0, 1.0));
    float b = mix(0.5, lk_noise(p + 5.0, 0.5), clamp(1.6 - 1.6 * pixel, 0.0, 1.0));
    c *= 0.80 + 0.22 * a + 0.18 * b;
    return mix(c, c * vec3(1.14, 1.02, 0.66), green * 0.45 * (0.6 * b + 0.4 * a));
}

// Exposure, a filmic curve and back to sRGB.
vec3 lk_finish(vec3 c) {
    c *= 0.47;
    c = clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), 0.0, 1.0);
    return max(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, vec3(0.0));
}
