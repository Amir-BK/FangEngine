// street.glsl - the streets and the ground near the eye in the richer look (look.frag): asphalt with its repairs, cracks, wheel
// tracks, manholes and drains; kerbstones and pavement; the worn gravel beside them; paint; short grass, soil and small stones.
// Included by look.frag after look.glsl and seen().
//
// Lengths are game units (3 cm). Every edge is filtered over the size of a pixel on the ground in the direction across that edge
// (sk_wide), and every small pattern fades to its average before it is smaller than a pixel, so nothing shimmers in motion. The
// patterns are functions of the place; what follows a road's direction comes from the data in its corners (worldlib's street.rs).

const float SK_KERB_STONE = 7.0; // the width of the row of kerbstones
const int SK_RISER = 64;
const int SK_ROAD_RISER = 96;
const int SK_CORNER_MIN = 128;
const int SK_CORNER_MAX = 192;
const int SK_PLAIN = 224;

const vec3 SK_ASPHALT = vec3(0.145, 0.148, 0.156); // the average of the road, as it was before the look had detail
const vec3 SK_PAVE = vec3(0.355, 0.342, 0.314);
const vec3 SK_STONE = vec3(0.435, 0.425, 0.400);
const vec3 SK_GRAVEL = vec3(0.300, 0.260, 0.200);
const vec3 SK_SHOULDER = vec3(0.262, 0.236, 0.190); // the compacted gravel beside an asphalt road outside the towns
const vec3 SK_EARTH = vec3(0.228, 0.158, 0.090);    // the bare earth of a track

// What a road's data says it is (worldlib street.rs, CODE_): 0 a town's street or a lattice road, then organic::OPiece::road
const int SK_MAJOR = 1;
const int SK_PAVED = 2;
const int SK_GRAVEL_ROAD = 3;
const int SK_TRACK = 4;
const int SK_SPILL_GRAVEL = 5;
const int SK_SPILL_EARTH = 6;
const int SK_DISC_GRAVEL = 7;
const int SK_DISC_TRACK = 8;

// What a pixel covers on the ground: its two sides, units.
struct Foot {
    vec2 x, y;
    float major; // the longer of the two
    float round; // their average
};

Foot sk_foot(vec3 dx, vec3 dy) {
    Foot f;
    f.x = dx.xz * 100.0;
    f.y = dy.xz * 100.0;
    f.major = max(length(f.x), length(f.y));
    f.round = 0.5 * (length(f.x) + length(f.y));
    return f;
}

// How wide a pixel is across an edge whose normal is d (a unit vector along the ground).
float sk_wide(Foot f, vec2 d) {
    return abs(dot(f.x, d)) + abs(dot(f.y, d)) + 1.0e-4;
}

// How much of a pixel `wide` across lies within `half` of a line's middle, `d` away from it (exact for a straight line).
float sk_line(float d, float half_width, float wide) {
    return clamp((min(d + 0.5 * wide, half_width) - max(d - 0.5 * wide, -half_width)) / wide, 0.0, 1.0);
}

// How much of a pixel lies where the signed distance is below zero.
float sk_inside(float d, float wide) {
    return clamp(0.5 - d / wide, 0.0, 1.0);
}

// 1 while things `size` units across are a few pixels wide along the longer side of a pixel, 0 when they are smaller than one.
float sk_seen(float size, Foot f) {
    return clamp(1.7 - 1.4 * f.major / size, 0.0, 1.0);
}

float sk_hash(ivec2 c, int salt) {
    return lk_hash(c * 7 + ivec2(salt, salt * 31));
}

// One small round stone in some of the cells of a lattice with `freq` cells to a renderer unit (a power of two, so that it repeats
// with the frame): how much of the pixel it covers, and in `tone` a number of its own, 0 to 1. `share`: of the cells that have one.
float sk_stones(vec2 p, float freq, int salt, float share, Foot f, out float tone) {
    float cell = 100.0 / freq;
    float shown = sk_seen(0.55 * cell, f);
    tone = 0.5;
    if (shown <= 0.0) {
        return 0.0;
    }
    vec2 q = p * freq;
    ivec2 c = ivec2(floor(q));
    vec2 in_cell = q - vec2(c);
    c &= ivec2(int(4096.0 * freq) - 1);
    float h = sk_hash(c, salt);
    if (h >= share) {
        return 0.0;
    }
    tone = sk_hash(c, salt + 1);
    float k = sk_hash(c, salt + 2);
    float r = (0.11 + 0.16 * fract(k * 7.0)) * cell;
    vec2 off = (in_cell - (0.32 + 0.36 * vec2(fract(h / share * 5.0), k))) * cell;
    // (not quite round: longer one way)
    off.x *= 0.75 + 0.5 * fract(tone * 11.0);
    // chips have corners: between a square and a diamond, each its own way
    vec2 q_off = abs(off);
    float round_d = length(off);
    float d = mix(round_d, mix(max(q_off.x, q_off.y), 0.72 * (q_off.x + q_off.y), fract(tone * 23.0)), 0.65);
    float wide = sk_wide(f, off / max(round_d, 1.0e-3));
    return sk_inside(d - r, wide) * min(1.0, 2.0 * r / wide) * shown;
}

// A wandering line where a noise of the place passes its middle value: how much of the pixel it covers. `rough` breaks its edge.
float sk_wander(vec2 p, float freq, float rough, float half_width, Foot f) {
    vec3 n = lk_noised(p, freq);
    // (the small wiggles go before they are smaller than a pixel, or a thin line breaks into dots)
    float v = n.x - 0.5 + rough * sk_seen(12.0, f) * (lk_noise(p + 3.0, 8.0) - 0.5) + 0.4 * rough * sk_seen(4.0, f) * (lk_noise(p + 9.0, 32.0) - 0.5);
    float slope = max(length(n.yz), 0.6 * freq);
    float d = v / slope * 100.0;
    vec2 dir = length(n.yz) > 1.0e-4 ? normalize(n.yz) : vec2(1.0, 0.0);
    return sk_line(d, half_width, sk_wide(f, dir));
}

// The gravel of a shoulder, also where it reaches into a ragged edge of asphalt.
vec3 sk_shoulder(vec2 p, int kind, Foot f) {
    vec3 col = (kind == SK_PAVED ? SK_SHOULDER * vec3(1.05, 0.99, 0.91) : SK_SHOULDER) * (0.82 + 0.24 * lk_noise(p + 4.0, 1.0) + 0.12 * lk_noise(p + 8.0, 8.0));
    float tone;
    float s = sk_stones(p + 0.13, 32.0, 181, 0.8, f, tone);
    return mix(col, col * (0.45 + 1.15 * tone), 0.85 * s);
}

// The road. `p` renderer units; `across` units from the centre line; `dir` the road's direction; `half_width` of the asphalt;
// `wear` 1 in the middle of a block, 0 at a junction; `kind`: 0, SK_MAJOR or SK_PAVED; `rag`: how ragged a country road's edge is here,
// below zero: how far the road has gone over into a town's street.
// Returns the albedo.
vec3 sk_asphalt(vec2 p, float across, vec2 dir, float half_width, float wear, int kind, float rag, Foot f, inout float spec, inout float gloss) {
    vec2 nrm = vec2(-dir.y, dir.x);
    vec2 u = p * 100.0;
    float along = dot(p, dir); // renderer units
    float wide_along = sk_wide(f, dir);
    float wide_across = sk_wide(f, nrm);
    float a = lk_noise(p, 0.25);
    float b = mix(0.5, lk_noise(p + 5.0, 2.0), seen(0.5, f.major * 0.01));
    float m = 0.84 + 0.17 * (a - 0.5) + 0.12 * (b - 0.5);
    float c = lk_noise(p * mat2(0.8, 0.6, -0.6, 0.8), 8.0);
    m += 0.11 * (c - 0.5) * sk_seen(9.0, f);
    vec3 col = SK_ASPHALT * (m / 0.84);

    // the wheel tracks: two darker, smoother bands in each lane, and drips between them
    float track = 0.0;
    float a_across = abs(across);
    if (half_width > 75.0 && wear > 0.0) {
        float lane = 0.5 * half_width;
        float off = (abs(a_across - lane) - 0.27 * half_width) / 9.0;
        track = exp(-off * off) * wear * (0.75 + 0.5 * lk_noise(vec2(along, lane), 0.5));
        if (kind == SK_MAJOR) {
            track *= 0.45; // newer asphalt
        }
        col *= 1.0 - 0.23 * track;
        float mid = (a_across - lane) / 8.0;
        float drip = smoothstep(0.55, 0.85, lk_noise(p + 31.0, 4.0)) * (0.5 + lk_noise(vec2(along, 3.0), 0.5));
        col *= 1.0 - 0.22 * exp(-mid * mid) * drip * wear;
    }

    // aggregate: pale and dark chips at two sizes, worn down in the tracks
    float tone;
    float chips = 1.0 - 0.55 * track;
    float s = sk_stones(p, 32.0, 11, 0.62, f, tone);
    col *= 1.0 + chips * s * (tone > 0.45 ? 0.40 * tone : -0.24);
    s = sk_stones(p + 0.37, 64.0, 23, 0.6, f, tone);
    col *= 1.0 + chips * s * (tone > 0.5 ? 0.30 * tone : -0.20);
    col *= 1.0 + 0.11 * (lk_noise(p + 2.0, 32.0) - 0.5) * sk_seen(3.0, f) + 0.07 * (lk_noise(p + 6.0, 16.0) - 0.5) * sk_seen(6.0, f);

    // old repairs: soft-edged rectangles along the road, sealed round with tar
    float perp = dot(u, nrm) - across; // where this road's centre line runs, the same all along a lattice road
    int road = int(floor(perp / 960.0 + 0.5));
    if (half_width > 40.0 && kind != SK_MAJOR) {
        float cell = floor(along / 8.0);
        ivec2 id = ivec2(int(cell) & 511, road & 1023);
        if (sk_hash(id, 41) < (kind == SK_PAVED ? 0.70 : 0.38)) {
            float len = 35.0 + 120.0 * sk_hash(id, 42) * sk_hash(id, 43);
            float at = 170.0 + 460.0 * sk_hash(id, 44);
            float side = sk_hash(id, 45);
            float centre = side < 0.42 ? -0.5 * half_width : side < 0.84 ? 0.5 * half_width : 0.0;
            float wid = (side < 0.84 ? 0.30 + 0.16 * sk_hash(id, 46) : 0.88) * half_width;
            float wob = 5.0 * (lk_noise(p, 4.0) - 0.5) + 2.0 * (lk_noise(p + 7.0, 16.0) - 0.5);
            float dx = abs((along - cell * 8.0) * 100.0 - at) - len;
            float dy = abs(across - centre) - wid;
            float d = max(dx, dy) + wob;
            float wide = dx > dy ? wide_along : wide_across;
            float on = smoothstep(0.0, 0.4, wear);
            float fill = sk_inside(d, wide + 1.5) * on;
            float shade = sk_hash(id, 47) < 0.68 ? 0.82 + 0.08 * sk_hash(id, 48) : 1.13;
            col *= mix(1.0, shade, fill);
            float seal = sk_line(d, 0.75, wide) * on;
            col = mix(col, vec3(0.060, 0.061, 0.065), 0.45 * seal);
            spec += 0.10 * seal;
        }
    }

    // cracks along the road: by the centre and in the lanes, over some stretches
    if (half_width > 40.0 && kind != SK_MAJOR) {
        for (int k = 0; k < 3; k++) {
            float at = k == 0 ? 8.0 : (k == 1 ? -0.56 : 0.58) * half_width;
            float seed = float(k) * 7.0 + float(road & 63);
            float there = smoothstep(kind == SK_PAVED ? 0.48 : 0.63, kind == SK_PAVED ? 0.62 : 0.74, lk_noise(vec2(along, seed), 0.25));
            // (it wanders less than 11 units: on a road outside the towns the noise of that is only worked out near it)
            if (there > 0.0 && (kind == 0 || abs(across - at) < 11.0 + wide_across)) {
                float wig = 15.0 * (lk_noise(vec2(along, seed + 3.0), 1.0) - 0.5) + 4.0 * (lk_noise(vec2(along, seed + 5.0), 8.0) - 0.5) + 1.6 * (lk_noise(vec2(along, seed + 9.0), 32.0) - 0.5);
                float crack = sk_line(across - at - wig, 0.42 * there, wide_across);
                col *= 1.0 - 0.40 * crack * smoothstep(0.0, 0.3, wear);
            }
        }
        // and across it, now and then
        float cell = floor(along / 4.0);
        ivec2 id = ivec2(int(cell) & 1023, road & 1023);
        float at = 60.0 + 280.0 * sk_hash(id, 52);
        if (sk_hash(id, 51) < (kind == SK_PAVED ? 0.66 : 0.28) && (kind == 0 || abs((along - cell * 4.0) * 100.0 - at) < 11.0 + wide_along)) {
            float wig = 14.0 * (lk_noise(vec2(across * 0.01, cell), 4.0) - 0.5) + 4.0 * (lk_noise(vec2(across * 0.01, cell + 9.0), 16.0) - 0.5);
            float crack = sk_line((along - cell * 4.0) * 100.0 - at + wig, 0.6, wide_along);
            col *= 1.0 - 0.38 * crack * smoothstep(0.0, 0.3, wear);
        }
    }
    // wandering cracks and tar sealed ones, anywhere
    float area = lk_noise(p + 17.0, 0.25);
    if (area > (kind == SK_PAVED ? 0.58 : 0.66) && kind != SK_MAJOR) {
        col *= 1.0 - 0.26 * smoothstep(kind == SK_PAVED ? 0.58 : 0.66, 0.78, area) * sk_wander(p, 1.0, 0.09, 0.28, f);
    }
    float sealed = lk_noise(p + 71.0, 0.125);
    if (sealed > 0.68 && kind != SK_MAJOR) {
        float tar = smoothstep(0.68, 0.76, sealed) * sk_wander(p + 40.0, 0.5, 0.05, 1.4, f);
        col = mix(col, vec3(0.050, 0.051, 0.055), 0.62 * tar);
        spec += 0.14 * tar;
        gloss = mix(gloss, 40.0, tar);
    }

    // the gutter: darker, with a line of grit against the kerb; none at a junction, where the edge runs on across the other road
    float edge = half_width - a_across;
    if (edge < 16.0 && kind == 0) {
        float on = smoothstep(0.10, 0.45, wear);
        col *= 1.0 - 0.22 * on * smoothstep(14.0, 4.0, edge);
        float grit = on * smoothstep(9.0, 1.0, edge) * smoothstep(0.35, 0.75, lk_noise(p + 13.0, 2.0));
        s = sk_stones(p + 0.71, 32.0, 67, 0.9, f, tone);
        // (the dust between the stones has one colour: a cell's own tone outside its stone would show the cells)
        col = mix(col, SK_GRAVEL * 0.9, 0.25 * grit);
        col = mix(col, SK_GRAVEL * (0.55 + tone), grit * s);
    }

    // drains against the kerbs
    if (half_width > 75.0 && edge < 14.0 && wear > 0.3 && kind == 0) {
        float x = (fract(along / 8.0 + 0.37) - 0.5) * 800.0;
        float dx = abs(x) - 11.0;
        float dy = abs(edge - 6.0) - 4.2;
        float frame = sk_inside(dx - 1.6, wide_along) * sk_inside(dy - 1.6, wide_across);
        if (frame > 0.0) {
            float grate = sk_inside(dx, wide_along) * sk_inside(dy, wide_across);
            float slat = mix(0.45, sk_line(mod(x, 4.0) - 2.0, 1.0, wide_along), sk_seen(3.0, f));
            col = mix(col, vec3(0.135, 0.130, 0.124), frame);
            col = mix(col, mix(vec3(0.090, 0.080, 0.072), vec3(0.022), slat), grate);
            // (the holes catch no light: under a low sun the slats would else shine as the road does)
            spec = spec * (1.0 - grate) + 0.04 * frame;
        }
    }
    // a manhole in one lane, now and then
    if (half_width > 75.0 && kind == 0) {
        float cell = floor(along / 16.0);
        ivec2 id = ivec2(int(cell) & 255, road & 1023);
        if (sk_hash(id, 61) < 0.70) {
            float side = sk_hash(id, 62) < 0.5 ? -1.0 : 1.0;
            vec2 off = vec2((along - cell * 16.0) * 100.0 - 300.0 - 1000.0 * sk_hash(id, 63), across - side * 0.5 * half_width);
            float d = length(off);
            float on = smoothstep(0.6, 0.95, wear);
            if (d < 18.0 && on > 0.0) {
                vec2 out_dir = off / max(d, 1.0e-3);
                float wide = sk_wide(f, dir * out_dir.x + nrm * out_dir.y);
                col *= 1.0 - 0.18 * on * sk_line(d - 15.0, 2.5, wide);
                float lid = sk_inside(d - 12.0, wide) * on;
                float ridges = sk_seen(3.0, f) * (sk_line(mod(off.x, 4.0) - 2.0, 0.6, wide_along) + sk_line(mod(off.y, 4.0) - 2.0, 0.6, wide_across));
                vec3 iron = vec3(0.105, 0.090, 0.076) * (1.0 + 0.65 * min(ridges, 1.0) * sk_inside(d - 8.5, wide) + 0.25 * (lk_noise(p, 16.0) - 0.5));
                iron = mix(iron, vec3(0.022), sk_line(d - 10.0, 0.6, wide));
                col = mix(col, iron, lid);
                col = mix(col, vec3(0.24, 0.23, 0.21), sk_line(d - 13.0, 1.0, wide) * on);
                spec += 0.16 * lid;
                gloss = mix(gloss, 28.0, lid);
            }
        }
    }
    if (kind == SK_MAJOR) {
        // clean dark asphalt and a white line along each edge, which stops at junctions
        col *= mix(vec3(0.84, 0.85, 0.89), vec3(1.0), clamp(-rag, 0.0, 1.0));
        float line = sk_line(edge - 14.0, 3.5, wide_across) * smoothstep(0.02, 0.25, wear);
        if (line > 0.0) {
            float worn = 0.82 - 0.30 * smoothstep(0.55, 0.80, lk_noise(p + 3.0, 8.0)) * sk_seen(12.0, f);
            col = mix(col, vec3(0.56, 0.56, 0.53), line * worn);
        }
    } else if (kind == SK_PAVED) {
        // old asphalt: faded to a brownish grey in blotches, its edge broken off into the gravel
        col *= mix(vec3(1.34, 1.27, 1.12) * (0.86 + 0.28 * a), vec3(1.0), clamp(-rag, 0.0, 1.0));
        // (the bite reaches 26 units at most; its middle size of noise is `b`, worked out above)
        if (rag > 0.01 && edge < 27.0 + wide_across) {
            float bite = edge - rag * (2.0 + 26.0 * max(b - 0.3, 0.0) + 11.0 * (lk_noise(p + 9.0, 8.0) - 0.5) * sk_seen(10.0, f));
            float gone = sk_inside(bite, wide_across);
            if (gone > 0.0) {
                col = mix(col, sk_shoulder(p, kind, f), gone);
                spec *= 1.0 - gone;
            }
        }
    }
    return col;
}

// The samples of a pixel that a surface covering `cover` of it takes: the rest see what lies under it.
int sk_mask(float cover) {
    int n = int(clamp(cover, 0.0, 1.0) * 4.0 + 0.5);
    return n == 0 ? 0 : (n == 1 ? 0x22 : (n == 2 ? 0x55 : (n == 3 ? 0x77 : -1)));
}

// Loose gravel, and the paler gravel packed where the wheels go.
const vec3 SK_LOOSE = vec3(0.232, 0.196, 0.142);
const vec3 SK_RUT = vec3(0.375, 0.335, 0.255);

// A gravel road, a dirt track, and what of them lies on the asphalt they join. `across` as for asphalt (on a disc: from its middle);
// `solid`: 1 on a bridge's deck (spilt: how much lies here). `cover`: how much of the pixel is road; the rest is the ground beneath.
vec3 sk_loose(vec2 p, float across, vec2 dir, float half_width, float wear, float solid, int kind, Foot f, inout float spec, inout float gloss, out float cover) {
    float a = abs(across);
    float wide = sk_wide(f, vec2(-dir.y, dir.x));
    bool disc = kind == SK_DISC_GRAVEL || kind == SK_DISC_TRACK;
    bool earth = kind == SK_TRACK || kind == SK_SPILL_EARTH || kind == SK_DISC_TRACK;
    // wandering at three non-orthogonal sizes: a step, a stride and a hand
    const mat2 L1 = mat2(2.0, 1.0, -1.0, 2.0);
    const mat2 L2 = mat2(1.0, 1.0, -1.0, 1.0);
    float n1 = lk_noise(L1 * p + 2.0, 0.5) - 0.5;
    float n2 = (lk_noise(L2 * p + 6.0, 4.0) - 0.5) * sk_seen(16.0, f);
    float n3 = (lk_noise(L1 * p + 11.0, 8.0) - 0.5) * sk_seen(5.0, f);
    float n4 = (lk_noise(p + 23.0, 64.0) - 0.5) * sk_seen(1.5, f); // and a crumb
    float mott = lk_noise(p + 31.0, 0.25);
    float ragged = a + 34.0 * n1 + 20.0 * n2 + 9.0 * n3;
    float tone;
    vec3 col;
    spec = 0.0;
    if (kind == SK_SPILL_GRAVEL || kind == SK_SPILL_EARTH) {
        // gravel: a tongue of it over the asphalt's end, its front uneven; earth: mud off the two ruts. Then thrown stones,
        // thinning further out and towards the sides
        float much = solid * (1.0 - smoothstep(half_width - 30.0, half_width + 10.0, ragged));
        vec3 thrown = (earth ? SK_EARTH * 1.15 : SK_GRAVEL) * (0.80 + 0.40 * mott);
        float s = sk_stones(p + 0.2, 32.0, 211, (earth ? 0.45 : 0.95) * much, f, tone);
        thrown *= 1.0 + s * (tone - 0.5) * 0.7;
        float big = sk_stones(p + 0.45, 16.0, 213, (earth ? 0.20 : 0.55) * much, f, tone);
        float dust = smoothstep(0.0, 0.20, much - 0.58 - 0.9 * n1 - 0.6 * n2 - 0.4 * n3);
        // the tongue is the road itself carried on (its colours, stones and tracks), so that no line shows where that ends
        if (earth) {
            float off = abs(a - 0.43 * half_width + 9.0 * n1 + 5.0 * n2);
            col = SK_EARTH * (0.78 + 0.44 * mott + 0.25 * n2 + 0.16 * n3) * (1.0 - 0.30 * (1.0 - smoothstep(4.0, 15.0, off)));
            dust *= 1.0 - smoothstep(9.0, 22.0, off + 16.0 * n3);
        } else {
            col = SK_LOOSE * (0.80 + 0.40 * mott + 0.20 * n2);
            float rut = (1.0 - smoothstep(11.0, 25.0, abs(a - 0.43 * half_width + 13.0 * n1 + 5.0 * n2))) * (0.30 + 0.70 * wear);
            rut = mix(0.30, rut, clamp(1.7 - 1.4 * wide / 26.0, 0.0, 1.0));
            col = mix(col, SK_RUT * (0.90 + 0.20 * mott), rut);
            float g = sk_stones(p, 32.0, 201, 0.78, f, tone);
            col *= 1.0 + g * (1.0 - 0.75 * rut) * (tone > 0.55 ? 0.90 * (tone - 0.3) : -0.38);
        }
        col = mix(thrown, col, dust);
        cover = max(max(s, big), dust);
        return col;
    }
    if (!earth) {
        // two compacted wheel tracks, paler and smooth; loose darker stones between them and beside them
        col = SK_LOOSE * (0.80 + 0.40 * mott + 0.20 * n2 + 0.30 * (lk_noise(p + 2.0, 32.0) - 0.5) * sk_seen(3.0, f));
        float rut = disc ? 0.0 : (1.0 - smoothstep(11.0, 25.0, abs(a - 0.43 * half_width + 13.0 * n1 + 5.0 * n2))) * (0.30 + 0.70 * wear);
        // (far off the two tracks are one tone: narrower than a pixel they would break into squares)
        rut = mix(disc ? 0.0 : 0.30, rut, clamp(1.7 - 1.4 * wide / 26.0, 0.0, 1.0));
        col = mix(col, SK_RUT * (0.90 + 0.20 * mott), rut);
        float s = sk_stones(p, 32.0, 201, 0.78, f, tone);
        col *= 1.0 + s * (1.0 - 0.75 * rut) * (tone > 0.55 ? 0.90 * (tone - 0.3) : -0.38);
        s = sk_stones(p + 0.31, 16.0, 203, 0.34 * (1.0 - rut) + 0.04, f, tone);
        col = mix(col, mix(vec3(0.135, 0.118, 0.092), vec3(0.43, 0.40, 0.32), tone), 0.9 * s);
        // earth shows towards the edges, which fray into stray stones and tufts
        col = mix(col, vec3(0.175, 0.130, 0.080), 0.55 * smoothstep(half_width - 40.0, half_width, ragged));
        cover = sk_inside(ragged + 9.0 * n4 - half_width - 2.0, wide + 9.0);
        // (finer noise breaks its outline, the side across the road too: smooth, it reads close up as a hole with straight sides)
        float tuft = smoothstep(0.56, 0.72, lk_noise(p + 19.0, 4.0) + 0.35 * n3 + 0.20 * n2) * smoothstep(half_width - 34.0, half_width - 4.0, ragged);
        cover *= 1.0 - 0.9 * tuft;
        float stray = sk_stones(p + 0.6, 32.0, 207, 0.55 * (1.0 - smoothstep(half_width - 6.0, half_width + 20.0, a)), f, tone);
        cover = max(cover, stray);
    } else {
        // two ruts of bare earth, grass down the middle and beyond them
        float off = abs(a - 0.43 * half_width + 9.0 * n1 + 5.0 * n2);
        col = SK_EARTH * (0.78 + 0.44 * mott + 0.25 * n2 + 0.16 * n3);
        float deep = disc ? 0.0 : 1.0 - smoothstep(4.0, 15.0, off);
        col *= 1.0 - 0.30 * deep;
        float s = sk_stones(p, 32.0, 221, 0.45, f, tone);
        col *= 1.0 + s * (tone > 0.55 ? 0.55 : -0.35);
        // wet here and there in the ruts
        float wet = smoothstep(0.62, 0.72, lk_noise(p + 43.0, 0.5)) * (1.0 - smoothstep(3.0, 13.0, off + 8.0 * n2)) * (disc ? 0.0 : 1.0);
        col = mix(col, vec3(0.052, 0.040, 0.028), wet);
        spec = 0.30 * wet;
        gloss = mix(gloss, 90.0, wet);
        float ruts = disc ? sk_inside(ragged - half_width + 12.0, wide + 8.0) : sk_inside(off - 17.0 + 14.0 * n3 + 10.0 * n4, wide + 9.0);
        // trodden patches: between the ruts and beside them, and all of the middle where a track meets another
        float patchy = 0.55 * lk_noise(p + 29.0, 1.0) + 0.45 * lk_noise(p + 3.0, 4.0) + 0.22 * n3 + 0.12 * n4;
        float inside = 1.0 - smoothstep(half_width - 20.0, half_width + 8.0, ragged);
        float junction = disc ? 1.0 : 1.0 - smoothstep(0.0, 0.7, wear);
        float worn = smoothstep(0.64, 0.76, patchy + 0.20 * junction) * inside;
        cover = max(ruts, worn * (disc ? 1.0 : 0.85));
        // (a bridge's deck is earth from side to side)
        col = mix(col, SK_EARTH * 1.12 * (0.80 + 0.40 * mott), solid * (1.0 - ruts));
    }
    cover = max(cover, solid);
    col *= 1.0 - 0.14 * exp(-pow((ragged - half_width) / 14.0, 2.0)) * (1.0 - solid);
    return col;
}

// Kerbstones and pavement. `d` units from the asphalt's edge outward; `dir` the way the joints run (zero: no joints).
vec3 sk_pavement(vec2 p, float d, vec2 dir, float joints, Foot f) {
    vec2 nrm = vec2(-dir.y, dir.x);
    float along = dot(p, dir) * 100.0;
    float wide_n = max(sk_wide(f, nrm), 0.3);
    bool stone = d < SK_KERB_STONE;
    float len = stone ? 32.0 : 64.0;
    float x = along + (stone ? 0.0 : 16.0);
    ivec2 id = ivec2(int(floor(x / len)) & 1023, stone ? 1 : 2);
    float tone = mix(0.5, sk_hash(id, 71), sk_seen(20.0, f) * joints);
    float mott = lk_noise(p, 1.0);
    vec3 col = (stone ? SK_STONE : SK_PAVE) * (0.91 + 0.18 * tone) * (0.90 + 0.20 * mott) * (1.0 + 0.14 * (lk_noise(p + 7.0, 8.0) - 0.5) * sk_seen(8.0, f));
    float t;
    float s = sk_stones(p, 32.0, 81, 0.45, f, t);
    col *= 1.0 + s * (t > 0.5 ? 0.14 : -0.17);
    // the joints: across the stones and the slabs, and between the two
    float j = sk_line(mod(x + 0.5 * len, len) - 0.5 * len, 0.55, sk_wide(f, dir)) * joints;
    float line = max(j, sk_line(d - SK_KERB_STONE, 0.55, wide_n));
    col = mix(col, col * 0.45, line);
    // a rounded edge that catches the light, and moss and dirt towards the gravel
    col *= 1.0 + 0.22 * sk_line(d - 0.9, 0.9, wide_n);
    float dirt = smoothstep(17.0, 25.0, d + 7.0 * (lk_noise(p + 19.0, 4.0) - 0.5));
    col = mix(col, col * vec3(0.72, 0.68, 0.55), dirt);
    return col;
}

// Worn paint: chipped where the wheels have been.
vec3 sk_paint(vec3 col, vec2 p, Foot f) {
    float w = 0.6 * lk_noise(p, 2.0) + 0.4 * lk_noise(p + 3.0, 8.0);
    w = mix(0.5, w, sk_seen(12.0, f));
    col *= 0.74 + 0.12 * lk_noise(p + 9.0, 1.0);
    float gone = smoothstep(0.58, 0.70, w);
    float t;
    float s = sk_stones(p, 32.0, 91, 0.8, f, t);
    gone = max(gone, s * smoothstep(0.40, 0.66, w));
    return mix(col, SK_ASPHALT * 1.5, 0.8 * gone);
}

// One layer of short blades lying in the grass: a stroke in some of the cells. Returns how much of the pixel it covers, and its tone.
float sk_blade(vec2 q, float cell, int salt, ivec2 mask, float share, Foot f, out float tone) {
    ivec2 c = ivec2(floor(q));
    vec2 in_cell = q - vec2(c);
    c &= mask;
    float h = sk_hash(c, salt);
    float k = sk_hash(c, salt + 1);
    tone = fract(h * 13.0 + k);
    if (fract(h * 7.0 + 0.3 * k) >= share) {
        return 0.0;
    }
    float a = 6.2831853 * fract(h * 3.0);
    vec2 v = vec2(cos(a), sin(a));
    vec2 off = in_cell - (0.40 + 0.20 * vec2(k, fract(h * 29.0)));
    float t = clamp(dot(off, v), -0.36, 0.36);
    float d = length(off - v * t) * cell;
    float wid = (0.068 - 0.13 * abs(t)) * cell; // thinner towards its ends
    return sk_inside(d - wid, f.round + 1.0e-4) * min(1.0, 2.5 * wid / (f.round + 1.0e-4));
}

// The ground near the eye: blades of short grass, crumbs of soil and small stones, on the colour that meadow() gave (and that the
// tufts grow out of). Changes it about evenly both ways, and not at all far off.
vec3 sk_turf(vec3 col, vec2 p, float green, float sand, Foot f) {
    // (not on snow or other very pale ground, where crumbs and pebbles would look like dirt)
    float near = clamp(1.9 - f.major / 8.5, 0.0, 1.0) * (1.0 - smoothstep(0.45, 0.62, dot(col, vec3(0.30, 0.60, 0.10))));
    if (near <= 0.0) {
        return col;
    }
    float tone;
    // worn spots where the soil shows: browner and duller than the grass round them
    float soil = smoothstep(0.62, 0.84, 0.65 * lk_noise(mat2(2.0, 1.0, -1.0, 2.0) * p + 23.0, 1.0) + 0.35 * lk_noise(mat2(1.0, -2.0, 2.0, 1.0) * p + 5.0, 4.0)) * green;
    float lum = dot(col, vec3(0.30, 0.60, 0.10));
    col = mix(col, lum * vec3(1.02, 0.93, 0.58), 0.75 * near * soil);
    // blades lie in clumps, thick here and thin there
    float clump = lk_noise(mat2(2.0, 1.0, -1.0, 2.0) * p + 51.0, 2.0);
    float blade_fade = clamp(1.6 - f.major / 4.2, 0.0, 1.0);
    float blades = blade_fade * green * (1.0 - 0.7 * soil) * (1.0 - smoothstep(0.45, 0.62, lum));
    if (blades > 0.0) {
        float share = 0.65 + 0.8 * clump;
        float s = sk_blade(p * 16.0, 6.25, 101, ivec2(65535), share, f, tone);
        col *= 1.0 + blades * s * (tone > 0.45 ? tone * vec3(0.44, 0.40, 0.16) : vec3(-0.30, -0.23, -0.22));
        // a second layer, turned and shifted, so that no rows show
        s = sk_blade(mat2(1.0, -1.0, 1.0, 1.0) * p * 8.0 + 0.5, 8.84, 111, ivec2(32767), share, f, tone);
        col *= 1.0 + blades * s * (tone > 0.5 ? tone * vec3(0.34, 0.31, 0.12) : vec3(-0.26, -0.20, -0.20));
    }
    // subtle micro-cavity darkening in troughs between turf clumps and soil crumbs
    float fine_grain = lk_noise(p + 61.0, 32.0);
    col *= exp(-0.55 * max(clump - fine_grain, 0.0) * near * (0.45 + 0.55 * green));
    col *= 1.0 + near * 0.15 * (fine_grain - 0.5) * sk_seen(3.0, f);
    float bare = max(soil, 0.4 * (1.0 - green));
    float s = sk_stones(p, 32.0, 121, 0.7, f, tone);
    col *= 1.0 + near * s * (0.25 + 0.75 * bare) * (tone > 0.55 ? 0.18 : -0.22);
    s = sk_stones(p + 0.21, 16.0, 131, mix(0.008, 0.05, bare), f, tone);
    vec3 pebble = mix(vec3(0.33, 0.29, 0.22), vec3(0.17, 0.14, 0.10), tone) * (1.0 + 0.6 * sand);
    col = mix(col, pebble, s * near);
    return col;
}

// The gravel between a pavement and the ground, over the ground's colour there (already through meadow()). `t` 0 at the pavement.
vec3 sk_verge(vec3 col, vec2 p, float t, Foot f) {
    const mat2 V1 = mat2(2.0, 1.0, -1.0, 2.0);
    const mat2 V2 = mat2(1.0, 1.0, -1.0, 1.0);
    float ragged = t + 0.55 * (lk_noise(V1 * p + 6.0, 1.0) - 0.5)
                     + 0.45 * (lk_noise(V2 * p + 2.0, 4.0) - 0.5) * sk_seen(10.0, f)
                     + 0.25 * (lk_noise(V1 * p + 13.0, 8.0) - 0.5) * sk_seen(4.0, f);
    float g = 1.0 - smoothstep(0.42, 0.80, ragged);
    float tone;
    vec3 gravel = SK_GRAVEL * (0.72 + 0.34 * lk_noise(p + 4.0, 1.0) + 0.22 * lk_noise(p + 8.0, 4.0));
    float s = sk_stones(p + 0.13, 32.0, 141, 0.85, f, tone);
    gravel = mix(gravel, SK_GRAVEL * (0.55 + 1.05 * tone), 0.8 * s);
    s = sk_stones(p + 0.57, 16.0, 151, 0.18, f, tone);
    gravel = mix(gravel, mix(vec3(0.17, 0.16, 0.135), vec3(0.40, 0.38, 0.33), tone), s);
    col = mix(col, gravel, g);
    col *= 1.0 - 0.16 * exp(-pow((ragged - 0.62) / 0.22, 2.0)) * (1.0 - g);
    // a few stones strayed into the grass
    s = sk_stones(p + 0.91, 16.0, 161, 0.07 * (1.0 - t), f, tone);
    return mix(col, vec3(0.34, 0.32, 0.27), s * (1.0 - g));
}
