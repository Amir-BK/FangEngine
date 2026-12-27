// meadow.glsl - for look.frag, and for plant.vert, which works it out once a corner for the grass that a scope shows. After look.glsl and seen().

// What the ground and the blades of grass on it have alike, so that a tuft grows out of the colour under it: wide patches, and
// darker and dried ones. `c` is the noise of the patches a step across.
vec3 meadow(vec3 col, vec2 p, float pixel, float c) {
    float green = clamp((col.g - max(col.r, col.b)) * 14.0, 0.0, 1.0);
    col = lk_ground(col, p, pixel);
    float s3 = seen(0.25, pixel);
    col *= 1.0 + 0.45 * s3 * (c - 0.5);
    col = mix(col, col * vec3(0.72, 0.88, 0.70), green * 0.5 * smoothstep(0.55, 0.9, c) * s3);
    float straw = smoothstep(0.62, 0.86, lk_noise(p + 29.0, 1.0)) * seen(1.0, pixel);
    return mix(col, col * vec3(1.24, 1.08, 0.72), green * 0.5 * straw);
}
