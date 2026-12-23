// The swell of the sea, as world/worldlib/src/waves.rs has it: change the two together. Heights and places here are renderer units
// (100 game units), the depth is game units. `at` is a place in the frame of the noise (look_block.glsl's origin added).
const vec2 WV_ALONG[4] = vec2[4](vec2(371.0, 173.0), vec2(-402.0, 507.0), vec2(942.0, -281.0), vec2(160.0, 155.0));
const float WV_RISE[4] = float[4](0.060, 0.034, 0.020, 0.050);
const float WV_DEEP = 90.0;

// The height of the surface above the still level (x) and its slope (yz). `phase` is waves::phases of the time.
vec3 wv_swell(vec2 at, vec4 phase, float depth, float open) {
    float d = clamp(depth / WV_DEEP, 0.0, 1.0);
    float k = d * d * (3.0 - 2.0 * d) * open;
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 4; i++) {
        float turn = fract(dot(WV_ALONG[i], at) / 4096.0 - phase[i]) * 6.2831853;
        sum.x += WV_RISE[i] * sin(turn);
        sum.yz += WV_ALONG[i] * (WV_RISE[i] * cos(turn) * (6.2831853 / 4096.0));
    }
    return sum * k;
}
