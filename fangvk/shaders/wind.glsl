// wind.glsl - the wind of the weather in what grows (plant.vert, grove.vert). Without weather `code` is 0 and the plants keep the small sway they
// have always had. With it one number carries the wind (Gpu::look_wind packs it): its direction times its strength, a storm's gusts being about 1.
// The gusts are a pattern that the wind carries over the land: `at` is a place in the world less the way the wind has come, so a gust is seen to
// run through grass and trees alike, and nothing jumps when the wind turns or grows. All waves are whole in 4096 units, where places repeat.
const float WD_MOST = 1.5;

vec2 wd_blow(float code) {
    float c = code - 1.0;
    float a = floor(c / 4096.0);
    return (vec2(a, c - a * 4096.0) / 2047.0 - 1.0) * WD_MOST;
}

// How hard it blows at a place, 0 to 1: gusts some 80, 35 and 16 m across.
float wd_gust(vec2 at) {
    float k = 6.2831853 / 4096.0;
    float a = sin(k * (131.0 * at.x + 83.0 * at.y));
    float b = sin(k * (-173.0 * at.x + 307.0 * at.y) + 0.9 * a);
    float c = sin(k * (691.0 * at.x + 353.0 * at.y) + 1.3 * b);
    return clamp(0.5 + 0.26 * a + 0.17 * b + 0.09 * c, 0.0, 1.0);
}

// A wave of light and bending that runs over a meadow, 0 to 1. `turn` is the way it runs in eighths of a circle, `waves` how many of it go into 4096
// units, `gone` how far it has run by itself, in radians. It is never one wave turned to the wind: `at` is up to 4096 units long, so the
// least turn would swing the wave about a far corner of the world, and all the grass would change its shade at once. The eight ways are fixed and whole
// in 4096 units, and a turn of the wind only fades from one to the next.
float wd_way(vec2 at, float way, float waves, float gone) {
    vec2 whole = floor(vec2(cos(way * 0.78539816), sin(way * 0.78539816)) * waves + 0.5);
    return 0.5 + 0.5 * sin((6.2831853 / 4096.0) * dot(whole, at) - gone);
}

float wd_wave(vec2 at, float turn, float waves, float gone) {
    float way = floor(turn);
    return mix(wd_way(at, way, waves, gone), wd_way(at, way + 1.0, waves, gone), smoothstep(0.0, 1.0, turn - way));
}
