// The surf of the sea: lines of swell parallel to the coast that come in, stand up, break and run up the sand. No simulation: a wave is
// a function of the distance to the shore (`s`, game units, above 0 in the water) and the time, the same in water.vert and water.frag.
const float SF_LENGTH = 340.0; // game units from a wave to the next
const float SF_PERIOD = 8.0;   // seconds: 65536 s hold 8192 waves

float sf_hash(ivec2 i) {
    uvec2 p = uvec2(i) * uvec2(0x27d4eb2du, 0x165667b1u);
    uint h = p.x ^ (p.y * 0x9e3779b1u);
    h ^= h >> 15;
    h *= 0x85ebca6bu;
    h ^= h >> 13;
    h *= 0xc2b2ae35u;
    h ^= h >> 16;
    return float(h & 0xffffffu) / 16777216.0;
}

// value noise as lk_noise: freq a power of two
float sf_noise(vec2 p, float freq) {
    vec2 q = p * freq;
    vec2 i = floor(q);
    vec2 f = q - i;
    f = f * f * (3.0 - 2.0 * f);
    ivec2 m = ivec2(int(4096.0 * freq) - 1);
    ivec2 c = ivec2(i) & m;
    ivec2 d = (c + ivec2(1)) & m;
    float a = mix(sf_hash(c), sf_hash(ivec2(d.x, c.y)), f.x);
    float b = mix(sf_hash(ivec2(c.x, d.y)), sf_hash(d), f.x);
    return mix(a, b, f.y);
}

// Where (x, y) is between two waves: whole numbers are crests. Waves come in bent, not as parallel rings.
float sf_phase(vec2 p, float s, float t) {
    return s / SF_LENGTH + t / SF_PERIOD + 0.55 * sf_noise(p + 17.0, 0.0625) + 0.20 * sf_noise(p + 41.0, 0.25);
}

// How big wave number `k` is at p, 0 to 1: waves come in sets, and a crest is broken along the coast.
float sf_size(vec2 p, int k) {
    int id = k & 8191;
    float set = 0.55 + 0.45 * sin(float(id & 7) * (6.2831853 / 8.0));
    float along = sf_noise(p + vec2(float(id & 255) * 13.0, float(id & 127) * 29.0), 0.125);
    return smoothstep(0.22, 0.62, along) * (0.45 + 0.55 * set);
}
