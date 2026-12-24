// night_sky.glsl - the sky of the time of day with the sun or the moon, the stars and the clouds (see night.glsl, whose block it reads).
// look.glsl includes it after the clouds' own noise.

// One star in a few of the cells of a grid on the sphere, a point of a pixel or two.
float lk_stars(vec3 ray) {
    vec3 q = ray * 170.0;
    ivec3 c = ivec3(floor(q));
    ivec2 key = ivec2(c.x + c.z * 413, c.y * 57 + c.z * 71);
    float h = lk_hash(key);
    if (h < 0.955) {
        return 0.0;
    }
    vec3 at = vec3(c) + 0.2 + 0.6 * vec3(lk_hash(key + 1), lk_hash(key + 7), lk_hash(key + 13));
    float r = length(ray - normalize(at)) * 170.0;
    float b = (h - 0.955) / 0.045;
    return smoothstep(0.30, 0.05, r) * (0.06 + 0.9 * b * b * b);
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
    if (day.moon.w > 0.0 && ray.y > 0.0) {
        col += vec3(0.85, 0.90, 1.0) * (lk_stars(ray) * day.moon.w * smoothstep(0.02, 0.22, ray.y));
    }
    float mm = dot(ray, day.moon.xyz);
    if (day.amb_side.w > 0.0 && mm > 0.999) {
        // the moon, larger than the real one so that it reads as one, with its darker seas
        vec3 r = (ray - day.moon.xyz * mm) / 0.019;
        float disc = smoothstep(1.0, 0.86, length(r));
        float sea = lk_noise(vec2(r.x + r.z * 0.6, r.y) * 1.6 + 17.0, 1.0);
        col = mix(col, vec3(2.6, 2.7, 3.0) * (0.55 + 0.45 * smoothstep(0.35, 0.65, sea)), disc * day.amb_side.w);
    }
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
