// rooms.glsl - what the walls, floors and ceilings of a room are made of and how they have fared (docs/design/bleak.md): paper, oil paint, tiles
// and whitewash, boards, parquet and linoleum, with their stains, tears and chips. Worked out from the place in the world like every other
// pattern, so it costs no triangles. Included by look.frag.
//
// The material says wall, floor or ceiling (worldlib's roompaint.rs). The lowest two bits of the colour's blue say which finish it has (of a
// ceiling: how much rain has come through), those of its green which variety. On a wall the byte that is the grain of a level face says how high
// the room's floor is: a 255th of ROOM_RUN, of what is left of its height over whole ones. So a pattern knows how far above the floor it is, on
// every storey.

const int ROOM_WALL = 6; // (they mean ground, bark and earth outdoors: look.frag tells them apart by INDOOR)
const int ROOM_FLOOR = 12;
const int ROOM_CEILING = 15;
const float ROOM_RUN = 1.25; // roompaint.rs has it too

// How well the building was looked after (worldlib's upkeep.rs): 0 left for years, which is the game's look, 0.5 worn, 1 in good order. Every
// kind of wear below goes by it, and with 0 each is exactly what it is without.
float rm_kept = 0.0;

const vec3 RM_LIME = vec3(0.45, 0.425, 0.355); // old whitewash
const vec3 RM_CEMENT = vec3(0.215, 0.205, 0.180); // what is under everything
const vec3 RM_BROWN = vec3(0.105, 0.070, 0.050); // the paint of skirting boards

// Nothing in a house left to itself has the colour it was bought in. (And in a dim room the curve that makes the picture would give everything
// more of it: it drives dark colours apart.)
vec3 rm_faded(vec3 c) {
    return mix(c, dot(c, vec3(0.30, 0.59, 0.11)) * vec3(1.05, 1.00, 0.90), 0.40 - 0.24 * rm_kept);
}

// Paint and plaster break in pieces with straight edges, `freq` to a unit: the middle of the piece that p is in (xy), and a roll for it (z).
vec3 rm_piece(vec2 p, float freq) {
    vec2 q = p * freq;
    vec2 i = floor(q);
    vec3 best = vec3(0.0);
    float d = 9.0;
    for (int k = 0; k < 9; k++) {
        vec2 c = i + vec2(float(k % 3 - 1), float(k / 3 - 1));
        ivec2 h = ivec2(c);
        vec2 at = c + vec2(lk_hash(h + 301), lk_hash(h + 302));
        vec2 o = at - q;
        float e = dot(o, o);
        if (e < d) {
            d = e;
            best = vec3(at / freq, lk_hash(h + 303));
        }
    }
    return best;
}

// What breaks off goes in patches: the field that says where.
float rm_worn(vec2 p) {
    return 0.65 * lk_noise(p + 57.0, 2.0) + 0.35 * lk_noise(p + 31.0, 8.0);
}

// What every finish is worked out from, once for all of them: a compiler copies a function into each place that calls it, and with these in the
// wall, the floor and the ceiling a browser needed a third longer to get the shader ready.
struct Wear {
    float big; // slow to fine noise at the place
    float mid;
    float fine;
    float grit;
    float crack; // (not on floors)
    float off;   // the paint, the plaster or the linoleum is gone, in pieces with straight edges
    vec2 cell;   // of ceilings: the middle of the piece that the place is in
};

// Where water got in and dried: a tinge with a brown rim, where the field `f` is above `at`.
vec3 rm_stain(vec3 c, float f, float at) {
    at += 0.5 * rm_kept;
    float wet = smoothstep(at, at + 0.025, f);
    float rim = wet * (1.0 - smoothstep(at + 0.010, at + 0.060, f));
    return c * mix(vec3(1.0), vec3(0.92, 0.88, 0.80), wet) * mix(vec3(1.0), vec3(0.87, 0.79, 0.67), rim);
}

// Cracks in plaster, here and there: straight ones, along the edges of large pieces.
float rm_crack(vec2 p, float pixel) {
    float here = smoothstep(0.50, 0.62, lk_noise(p + 61.0, 1.0) - 0.5 * rm_kept) * line_seen(0.0024, pixel);
    if (here <= 0.0) {
        return 0.0;
    }
    vec2 q = p + 0.05 * (vec2(lk_noise(p, 8.0), lk_noise(p + 13.0, 8.0)) - 0.5);
    float c = abs(lk_noise(q + 23.0, 2.0) - 0.5);
    return here * (1.0 - smoothstep(0.0006, 0.0036, c));
}

// The print of a wallpaper, 0 to 1.
float rm_print(int variety, vec2 p, float pixel) {
    if (variety == 0) {
        // stripes, a broad one and a thin one
        float t = fract(p.x / 0.0354);
        float e = 0.04 + pixel / 0.0354;
        return 0.75 * (smoothstep(0.0, e, t) - smoothstep(0.42, 0.42 + e, t)) + smoothstep(0.66, 0.66 + e, t) - smoothstep(0.74, 0.74 + e, t);
    }
    if (variety == 1) {
        // sprigs in a net of diamonds
        vec2 f = fract(vec2(p.x + p.y, p.x - p.y) / 0.0626) - 0.5;
        float e = 0.03 + pixel / 0.0626;
        float flower = (1.0 - smoothstep(0.20, 0.20 + e, length(f))) * smoothstep(0.0, 0.035 + e, abs(abs(f.x) - abs(f.y)));
        return max(flower, 0.45 * smoothstep(0.455 - e, 0.455, max(abs(f.x), abs(f.y))));
    }
    if (variety == 2) {
        // damask
        float u = p.x * 35.5;
        float v = p.y * 26.6;
        float e = 0.06 + 8.0 * pixel;
        return smoothstep(0.0, e, abs(cos(u) * cos(v)) - 0.36 + 0.20 * cos(2.0 * u) - 0.16 * cos(4.0 * v));
    }
    // rings and dots in squares
    vec2 f = fract(p / 0.0590) - 0.5;
    float r = length(f);
    float e = 0.03 + pixel / 0.0590;
    return max(1.0 - smoothstep(0.05, 0.05 + e, abs(r - 0.31)), 1.0 - smoothstep(0.10, 0.10 + e, r));
}

// A strip of paper comes off from its seam: a long tongue down from `top`, its point below. Returns how far inside it is, units; below zero outside.
float rm_tongue(vec2 p, float h, float strip, int salt, float ragged) {
    float roll = lk_hash(ivec2(int(strip), salt));
    float top = 0.80 - 0.42 * lk_hash(ivec2(int(strip), salt + 1));
    float len = 0.12 + 0.34 * lk_hash(ivec2(int(strip), salt + 2));
    float wide = 0.030 + 0.075 * lk_hash(ivec2(int(strip), salt + 3));
    float t = (top - h) / len;
    if (roll > 0.34 - 0.34 * rm_kept || t < 0.0 || t > 1.0) {
        return -1.0;
    }
    float x = (p.x / 0.177 - strip) * 0.177;
    return min(wide * (1.0 - t) * (0.72 + 0.56 * ragged) - x, (top - h) * 0.6);
}

// `p`: along the wall and up it; `h`: above the floor.
vec3 rm_wall(vec3 col, int kind, int variety, vec2 p, float h, Wear w, float pixel, inout float spec, inout float gloss) {
    float big = w.big;
    float mid = w.mid;
    float fine = w.fine;
    float grit = w.grit;
    float near = seen(0.0156, pixel);
    float mottle = 0.82 + 0.20 * big + 0.12 * (mid - 0.5) + 0.08 * (fine - 0.5) + 0.08 * near * (grit - 0.5);
    float age = 0.56 * big + 0.34 * mid + 0.10 * fine;
    vec3 lime = (kind == 0 ? col : RM_LIME) * mottle;
    lime = rm_stain(lime, age, 0.70);
    lime *= 1.0 - 0.45 * w.crack;
    vec3 c = lime;
    float skirt = 0.034;
    if (kind == 1 && h < 0.82) {
        // paper in strips of 53 cm, up to where the picture rail would be
        float s = p.x / 0.177;
        float k = floor(s);
        float seam = min(s - k, 1.0 - s + k) * 0.177;
        c = col * (1.0 + 0.24 * seen(0.035, pixel) * (rm_print(variety, p, pixel) - 0.38));
        c *= mottle * (0.97 + 0.08 * lk_hash(ivec2(int(k), 5)));
        c = mix(c, c * vec3(1.00, 0.90, 0.74), 0.7 * (1.0 - rm_kept) * smoothstep(0.35, 0.80, age)); // browned
        c = rm_stain(c, age, 0.68);
        c *= 1.0 - 0.26 * line_seen(0.0022, pixel) * (1.0 - smoothstep(0.0008, 0.0030, seam));
        // where it has come off are paste and plaster, at the edge the white of the paper's back
        float ragged = 0.6 * lk_noise(vec2(p.y, p.x) + 47.0, 16.0) + 0.4 * lk_noise(p + 53.0, 64.0);
        float off = max(rm_tongue(p, h, k, 9, ragged), rm_tongue(vec2((2.0 * k + 1.0) * 0.177 - p.x, p.y), h, k, 21, ragged));
        off = max(off, 0.030 * (0.46 + 0.9 * ragged) - h * 0.55 - 0.10 * (1.0 - smoothstep(0.55, 0.75, mid)) - 0.05 * rm_kept);
        float bare = smoothstep(0.0030, 0.0030 + pixel, off);
        c = mix(c, vec3(0.40, 0.375, 0.31), smoothstep(0.0, pixel, off) * (1.0 - bare));
        c = mix(c, RM_LIME * (0.62 + 0.30 * mid + 0.22 * (fine - 0.5)), bare);
        // the border
        float edge = smoothstep(0.792, 0.795, h);
        c = mix(c, col * vec3(0.55, 0.50, 0.46) * (1.0 + 0.4 * seen(0.03, pixel) * (rm_print(3, vec2(p.x, h - 0.807) * 1.9, pixel) - 0.4)), edge);
    } else if (kind == 2 && h < 0.475) {
        // oil paint to breast height, thick and shiny, over an older coat
        c = col * (mottle + 0.05);
        c *= 1.0 - 0.22 * (1.0 - rm_kept) * smoothstep(0.55, 0.95, lk_noise(vec2(p.x * 16.0, p.y * 1.5), 1.0)) * smoothstep(0.35, 0.7, big); // what ran down it
        c = mix(c, mix(RM_LIME * 0.80, RM_CEMENT, smoothstep(0.45, 0.60, mid)) * (0.85 + 0.3 * fine), w.off);
        c = mix(c, col * 0.45, smoothstep(0.466, 0.468, h));
        spec = 0.35 * (1.0 - w.off);
        gloss = 32.0;
    } else if (kind == 3 && h < 0.60) {
        // tiles of 15 cm, some cracked, some gone
        vec2 q = vec2(p.x, h) / 0.05;
        ivec2 t = ivec2(floor(q));
        vec2 f = fract(q);
        float roll = lk_hash(t + 13);
        float s = seen(0.05, pixel);
        float joint = smoothstep(0.462, 0.478, max(abs(f.x - 0.5), abs(f.y - 0.5))) * line_seen(0.0024, pixel);
        c = (t.y == 11 ? col * vec3(0.42, 0.48, 0.54) : col) * (0.90 + 0.12 * big + s * 0.10 * (lk_hash(t + 29) - 0.5));
        c = mix(c, vec3(0.115, 0.100, 0.080), 0.66 * joint);
        float split = roll < 0.10 - 0.10 * rm_kept ? 1.0 - smoothstep(0.012, 0.030, abs(f.x - 0.35 - 0.55 * f.y + 0.22 * lk_noise(q, 4.0))) : 0.0;
        c *= 1.0 - 0.6 * split * line_seen(0.002, pixel);
        float gone = lk_hash(t + 17) < (0.02 + 0.34 * smoothstep(0.66, 0.86, lk_noise(vec2(t) * 0.05 + 7.0, 2.0))) * (1.0 - rm_kept) ? 1.0 : 0.0;
        c = mix(c, RM_CEMENT * (0.95 + 0.35 * step(0.5, fract(f.x * 5.0))), gone * s);
        c *= 1.0 - 0.30 * (1.0 - rm_kept) * smoothstep(0.50, 0.90, mid) * (1.0 - smoothstep(0.0, 0.5, h));
        spec = 0.5 * (1.0 - gone);
        gloss = 60.0;
        skirt = 0.0;
    } else {
        // plaster fallen off the bricks or the laths
        c = mix(c, RM_CEMENT * (0.80 + 0.45 * fine + 0.2 * near * (grit - 0.5)), w.off);
    }
    // damp and dirt climb from the floor
    float tide = h - 0.13 * mid - 0.05 * fine;
    c *= mix(vec3(0.55, 0.53, 0.47), vec3(1.0), max(smoothstep(-0.06, 0.12, tide), rm_kept));
    if (h < skirt) {
        c = RM_BROWN * (0.75 + 0.5 * mid) * (1.0 + 0.8 * smoothstep(0.028, 0.032, h));
        c = mix(c, vec3(0.16, 0.135, 0.105), smoothstep(0.60, 0.66, 0.6 * fine + 0.4 * grit) * near * (1.0 - rm_kept));
        spec = 0.2;
    } else {
        c *= 1.0 - 0.40 * (1.0 - smoothstep(skirt, skirt + 0.006, h)) * line_seen(0.004, pixel);
    }
    return c;
}

// The outer walls of buildings nobody looks after. Such a wall says with its byte where its foot is, as those of rooms do (roompaint.rs:
// foot_byte): `h` is how high above it a point is. `base`: its colour before the pattern of its material, `col`: with it.
const float OUT_RUN = 5.10; // roompaint.rs has it too
const float RM_COAT = 0.665; // of rm_bare: from here on the paint is gone,
const float RM_BRICKS = 0.720; // and from here on the plaster

// The field that says where plaster has come off: at the foot, and in patches farther up.
float rm_bare(vec2 p, float h) {
    float f = 0.62 * lk_noise(p + 71.0, 1.0) + 0.38 * lk_noise(p + 83.0, 4.0);
    return f + 0.26 * exp(-4.0 * max(h, 0.0)) - 0.45 * rm_kept;
}

vec3 rm_outside(int mat, vec3 base, vec3 col, vec2 p, float h, float pixel) {
    float big = lk_noise(p + 7.0, 0.5);
    float mid = lk_noise(p + 19.0, 2.0);
    float fine = lk_noise(p + 41.0, 8.0);
    // what the rain has drawn down it: threads and broad veils, in a few places close together and elsewhere hardly any
    float wetter = smoothstep(0.34, 0.74, lk_noise(vec2(p.x * 0.9, p.y * 0.30) + 57.0, 1.0));
    float run = (0.30 * lk_noise(vec2(p.x * 17.0, p.y * 1.10) + 11.0, 1.0) + 0.34 * lk_noise(vec2(p.x * 7.3, p.y * 0.80) + 23.0, 1.0) + 0.36 * lk_noise(vec2(p.x * 2.6, p.y * 0.55) + 31.0, 1.0)) * (0.62 + 0.66 * wetter) - 0.40 * rm_kept;
    vec3 c = col;
    if (mat == PLASTER) {
        c = base * (0.80 + 0.20 * big + 0.16 * (mid - 0.5) + 0.08 * (fine - 0.5));
        c = mix(c, c * vec3(0.72, 0.70, 0.66), 0.8 * smoothstep(0.46, 0.78, run));
        c *= 1.0 - 0.5 * rm_crack(p * 0.6, pixel * 0.6);
        // down to the bricks, in pieces with straight edges; round them the coat under the paint
        const float FREQ = 7.0;
        float s = seen(1.0 / FREQ, pixel);
        float at = rm_bare(p, h);
        vec2 q = rm_piece(p, FREQ).xy;
        float cell = rm_bare(q, h + q.y - p.y);
        float field = mix(at, cell, s);
        float coat = smoothstep(RM_COAT, RM_COAT + 0.015 + pixel, field);
        float off = smoothstep(RM_BRICKS, RM_BRICKS + 0.015 + pixel, field);
        c = mix(c, vec3(0.30, 0.285, 0.25) * (0.82 + 0.3 * fine), coat);
        if (off > 0.0) {
            float row = p.y / 0.030;
            float k = floor(row);
            float b = p.x / 0.085 + 0.5 * mod(k, 2.0);
            vec2 f = vec2(fract(b), row - k);
            float mortar = max(smoothstep(0.88, 0.95, f.x), smoothstep(0.76, 0.88, f.y)) * line_seen(0.0055, pixel);
            float tone = lk_hash(ivec2(int(floor(b)), int(k)));
            vec3 brick = vec3(0.240, 0.157, 0.120) * (0.72 + 0.55 * mix(0.5, tone, seen(0.045, pixel)));
            brick = mix(brick, vec3(0.275, 0.252, 0.217), 0.75 * mortar);
            c = mix(c, brick * (0.80 + 0.35 * fine), off);
        }
        // the edge of what is left stands over it and throws a little shadow
        float above = rm_bare(rm_piece(p + vec2(0.0, 0.012), FREQ).xy, h + 0.012);
        c *= 1.0 - 0.38 * s * step(RM_COAT, cell) * (1.0 - step(RM_COAT, above));
    } else if (mat == SIDING) {
        // the paint has gone board by board, along the grain; what shows is grey wood
        float k = floor(p.y / 0.06);
        float board = lk_hash(ivec2(int(k), int(floor(p.x / 1.3 + 0.37 * k)) + 90));
        float vein = lk_noise(vec2(p.x * 2.4, p.y * 34.0) + 17.0, 1.0);
        float gone = smoothstep(0.42, 0.60, 0.42 * vein + 0.30 * mid + 0.28 * board + 0.10 * exp(-2.0 * max(h, 0.0)) - 0.45 * rm_kept);
        float lum = dot(col, vec3(0.30, 0.59, 0.11)) / max(dot(base, vec3(0.30, 0.59, 0.11)), 0.02);
        c = mix(col, vec3(0.200, 0.186, 0.162) * lum * (0.75 + 0.5 * vein), 0.85 * gone);
        c = mix(c, c * vec3(0.66, 0.64, 0.61), 0.7 * smoothstep(0.46, 0.80, run));
        // here and there a board has come off: tarred felt, and the shadow of the board above
        float lost = board > 0.980 + rm_kept ? seen(0.06, pixel) : 0.0;
        c = mix(c, vec3(0.085, 0.078, 0.066) * (0.55 + 0.45 * smoothstep(1.0, 0.55, p.y / 0.06 - k)), lost);
    } else if (mat == BRICK) {
        c = mix(col, dot(col, vec3(0.30, 0.59, 0.11)) * vec3(1.07, 1.0, 0.92), 0.54 - 0.30 * rm_kept) * (0.70 + 0.22 * rm_kept); // (farhouses.rs knows it)
        c = mix(c, vec3(0.31, 0.29, 0.26), 0.34 * (1.0 - rm_kept) * smoothstep(0.55, 0.85, 0.6 * mid + 0.4 * fine) * (1.0 - 0.6 * big)); // salt in it
        c = mix(c, c * vec3(0.58, 0.56, 0.54), 0.55 * smoothstep(0.46, 0.80, run));
        c *= (0.72 + 0.36 * big) * vec3(0.94, 0.99, 0.92);
    } else if (mat == TILE) {
        // sheet iron: the paint chalky, rust from the foot, from the ends of the sheets and wherever water runs
        float sheet = lk_hash(ivec2(int(floor(p.x / 0.90)), int(floor(p.y / 0.80)) + 40));
        float end = fract(p.y / 0.80);
        float eaten = 0.42 * mid + 0.24 * fine + 0.34 * lk_noise(vec2(p.x * 9.0, p.y * 0.9) + 29.0, 1.0) + 0.26 * (sheet - 0.5);
        eaten -= 0.45 * rm_kept;
        eaten += 0.16 * exp(-3.0 * max(h, 0.0)) + 0.10 * smoothstep(0.86, 1.0, end) + 0.06 * smoothstep(0.20, 0.0, end);
        c = mix(col, dot(col, vec3(0.30, 0.59, 0.11)) * vec3(1.03, 1.00, 0.94), 0.35) * (0.74 + 0.24 * big + 0.10 * (sheet - 0.5));
        c = mix(c, c * vec3(0.62, 0.58, 0.53), 0.7 * smoothstep(0.44, 0.78, run));
        float lum = dot(col, vec3(0.30, 0.59, 0.11)) / max(dot(base, vec3(0.30, 0.59, 0.11)), 0.02);
        vec3 rust = mix(vec3(0.150, 0.080, 0.049), vec3(0.270, 0.153, 0.088), fine) * lum;
        c = mix(c, mix(c, rust, 0.45), smoothstep(0.50, 0.61, eaten));
        c = mix(c, rust, smoothstep(0.63, 0.73, eaten));
    } else {
        c = mix(col, col * vec3(0.55, 0.53, 0.49), 0.8 * smoothstep(0.44, 0.78, run));
        c = mix(c, vec3(0.200, 0.125, 0.080), 0.40 * (1.0 - rm_kept) * smoothstep(0.66, 0.90, lk_noise(vec2(p.x * 14.0, p.y * 0.8) + 29.0, 1.0)) * mid); // rust
    }
    // damp climbs from the ground, with a green edge, and mud splashes over the lowest hand's breadth
    float tide = h - 0.34 * mid - 0.10 * fine;
    c = mix(c * vec3(0.52, 0.53, 0.45), c, max(smoothstep(-0.10, 0.22, tide), 0.9 * rm_kept));
    c = mix(vec3(0.115, 0.098, 0.074), c, max(smoothstep(-0.02, 0.10, h - 0.09 * fine), 0.8 * rm_kept));
    return mix(c, dot(c, vec3(0.30, 0.59, 0.11)) * vec3(1.04, 1.00, 0.92), 0.22 - 0.14 * rm_kept);
}

// Glass bricks of 19 cm in joints of cement: a pressed pane each, dirty, some cracked and some knocked out. `inside`: from the room, against the light.
vec3 rm_bricks(vec3 col, vec2 p, bool inside, float pixel, inout float spec, inout float gloss, inout float mirror) {
    vec2 q = p / 0.0625;
    ivec2 i = ivec2(floor(q));
    vec2 f = abs(fract(q) - 0.5);
    float edge = max(f.x, f.y);
    float s = seen(0.0625, pixel);
    float joint = smoothstep(0.405, 0.435, edge) * line_seen(0.010, pixel);
    float ring = smoothstep(0.22, 0.27, edge) * (1.0 - smoothstep(0.33, 0.38, edge));
    float gone = lk_hash(i + 211) < 0.035 - 0.035 * rm_kept ? s : 0.0;
    float split = lk_hash(i + 217) < 0.14 - 0.14 * rm_kept ? 1.0 - smoothstep(0.02, 0.06, abs(fract(q.x) - 0.3 - 0.4 * fract(q.y))) : 0.0;
    vec3 c = col * (0.70 + 0.34 * lk_noise(p + 3.0, 2.0) + s * 0.30 * (lk_hash(i + 213) - 0.5));
    c *= 1.0 - s * (0.26 * ring + 0.35 * split);
    c *= inside ? 2.6 : 0.52;
    c = mix(c, inside ? vec3(2.6) : vec3(0.010), gone);
    c = mix(c, vec3(0.215, 0.205, 0.180) * (inside ? 0.5 : 0.9), joint);
    spec = inside ? 0.0 : 0.7 * (1.0 - joint) * (1.0 - gone);
    gloss = 60.0;
    mirror = inside ? 0.0 : 0.06 * (1.0 - joint) * (1.0 - gone);
    return c;
}

// A roof of tiles or shingles: moss where it stays wet, soot and rain in streaks, and here and there a course that has slipped. `p`: across it and
// down it.
vec3 rm_roof(vec3 c, vec2 p, float pixel) {
    float big = lk_noise(p + 7.0, 0.5);
    float mid = lk_noise(p + 19.0, 2.0);
    float fine = lk_noise(p + 41.0, 16.0);
    c = mix(c, dot(c, vec3(0.30, 0.59, 0.11)) * vec3(1.08, 1.00, 0.90), 0.30) * (0.72 + 0.34 * mid);
    float run = lk_noise(vec2(p.x * 6.0, p.y * 0.5) + 31.0, 1.0);
    c *= 1.0 - 0.38 * (1.0 - 0.8 * rm_kept) * smoothstep(0.45, 0.80, run);
    float moss = smoothstep(0.50, 0.66, 0.45 * big + 0.35 * mid + 0.20 * fine - 0.4 * rm_kept);
    c = mix(c, vec3(0.088, 0.094, 0.048) * (0.7 + 0.6 * fine), 0.72 * moss);
    vec2 q = rm_piece(p, 8.0).xy;
    float gone = step(0.80, 0.6 * lk_noise(q + 11.0, 1.0) + 0.4 * lk_noise(q + 23.0, 4.0) - 0.5 * rm_kept);
    return mix(c, vec3(0.050, 0.043, 0.036), 0.85 * gone * seen(0.12, pixel));
}

// Sheets of paper left lying, one at most to a patch of 75 cm.
vec3 rm_litter(vec3 c, vec2 p, float pixel, float much) {
    vec2 q = p / 0.25;
    ivec2 i = ivec2(floor(q));
    if (lk_hash(i + 71) > much) {
        return c;
    }
    float turn = 6.2831853 * lk_hash(i + 72);
    vec2 d = (fract(q) - 0.36 - 0.28 * vec2(lk_hash(i + 73), lk_hash(i + 74))) * 0.25;
    d = vec2(d.x * cos(turn) + d.y * sin(turn), d.y * cos(turn) - d.x * sin(turn));
    vec2 half_size = lk_hash(i + 75) < 0.6 ? vec2(0.034, 0.048) : vec2(0.050, 0.066);
    vec2 e = half_size - abs(d);
    float sheet = smoothstep(0.0, 0.0015 + pixel, min(e.x, e.y));
    float text = step(0.5, fract(d.y / 0.0085)) * step(0.007, e.x) * step(0.009, e.y) * seen(0.0085, pixel);
    vec3 paper = mix(vec3(0.40, 0.37, 0.29), vec3(0.27, 0.25, 0.20), lk_hash(i + 76)) * (1.0 - 0.42 * text) * (0.80 + 0.35 * lk_noise(p, 16.0));
    float shadow = smoothstep(-0.006, 0.004, min(e.x, e.y));
    return mix(c * (1.0 - 0.35 * shadow), paper, sheet);
}

// `p`: across the boards and along them.
vec3 rm_floor(vec3 col, int kind, int variety, vec2 p, Wear w, float pixel, inout float spec, inout float gloss) {
    float big = w.big;
    float mid = w.mid;
    float grit = w.grit;
    float worn = smoothstep(0.40, 0.74, 0.55 * big + 0.45 * mid - 0.35 * rm_kept);
    float near = seen(0.0156, pixel);
    // the grain of the wood; in parquet each square's runs across that of the next
    vec2 square = p / 0.133;
    ivec2 t = ivec2(floor(square));
    bool turn = ((t.x + t.y) & 1) == 0;
    float vein = lk_noise(kind == 1 ? (turn ? vec2(p.x * 40.0, p.y * 4.0) : vec2(p.y * 40.0, p.x * 4.0)) : vec2(p.x * 40.0, p.y * 2.0), 1.0);
    vec3 c;
    if (kind == 0) {
        // boards of 14 cm, painted once and walked bare
        float b = p.x / 0.047;
        float k = floor(b);
        float f = b - k;
        float e = p.y / 1.15 + lk_hash(ivec2(int(k), 3));
        float ke = floor(e);
        float tone = lk_hash(ivec2(int(k), int(ke) + 17));
        float s = seen(0.047, pixel);
        vec3 bare = vec3(0.165, 0.142, 0.116) * (0.72 + 0.55 * vein);
        c = col * (1.0 + s * 0.26 * (tone - 0.5)) * (0.90 + 0.16 * big);
        c = mix(c, bare * (1.0 + s * 0.40 * (tone - 0.5)), worn * (0.35 + 0.65 * smoothstep(0.25, 0.60, vein + 0.4 * (mid - 0.5))));
        float gap = max(1.0 - smoothstep(0.02, 0.05, min(f, 1.0 - f)), 1.0 - smoothstep(0.0015, 0.0030, min(fract(e), 1.0 - fract(e)) * 1.15 / 0.9));
        c *= 1.0 - 0.72 * gap * line_seen(0.0026, pixel);
        spec = 0.12 * (1.0 - worn);
        gloss = 18.0;
    } else if (kind == 1) {
        // parquet in squares of five blocks, some of them gone
        vec2 f = fract(square);
        float a = (turn ? f.x : f.y) * 5.0;
        float l = turn ? f.y : f.x;
        ivec2 id = ivec2(t.x * 7 + int(a), t.y * 5 + 31);
        float roll = lk_hash(id);
        float s = seen(0.027, pixel);
        c = col * (0.84 + 0.18 * big) * (1.0 + s * (0.26 * (lk_hash(id + 7) - 0.5) + 0.20 * (vein - 0.5)));
        c = mix(c, vec3(0.160, 0.138, 0.110) * (0.8 + 0.4 * vein), 0.65 * worn);
        float joint = max(smoothstep(0.90, 0.96, abs(fract(a) - 0.5) * 2.0), smoothstep(0.970, 0.985, abs(l - 0.5) * 2.0));
        c *= 1.0 - 0.50 * joint * line_seen(0.0016, pixel);
        c = mix(c, vec3(0.050, 0.045, 0.040), (roll < (0.012 + 0.22 * smoothstep(0.62, 0.90, mid) * big) * (1.0 - rm_kept) ? 1.0 : 0.0) * s);
        spec = 0.30 * (1.0 - 0.8 * worn);
        gloss = 30.0;
    } else if (kind == 2) {
        // linoleum: a printed check, walked pale, and torn to the boards here and there
        vec2 q = p / 0.060;
        ivec2 t = ivec2(floor(q));
        vec2 f = abs(fract(q) - 0.5);
        float s = seen(0.060, pixel);
        float e = 0.02 + pixel / 0.060;
        float print = ((t.x + t.y) & 1) == 0 ? 1.0 : 0.0;
        print = mix(print, 0.5, 1.0 - smoothstep(0.17, 0.17 + e, f.x + f.y));
        c = col * mix(1.0, 0.72 + 0.50 * print, 0.75 * s * (1.0 - 0.75 * worn)) * (0.86 + 0.20 * big);
        c = mix(c, vec3(0.170, 0.142, 0.110) * (0.8 + 0.4 * mid), 0.55 * worn);
        float seam = abs(fract(p.x / 0.5) - 0.5) * 0.5;
        c *= 1.0 - 0.5 * (1.0 - smoothstep(0.0012, 0.0036, seam)) * line_seen(0.003, pixel);
        c = mix(c, vec3(0.095, 0.078, 0.060) * (0.7 + 0.6 * vein), w.off);
        spec = 0.28 * (1.0 - worn) * (1.0 - w.off);
        gloss = 26.0;
    } else if (variety == 2) {
        // a concrete screed: mottled, cracked at the joints of its bays, oil on it
        c = col * (0.80 + 0.26 * big + 0.12 * (mid - 0.5) + 0.10 * (w.fine - 0.5) + 0.10 * near * (grit - 0.5));
        vec2 f = abs(fract(p / 1.9) - 0.5) * 1.9;
        c *= 1.0 - 0.45 * (1.0 - smoothstep(0.0012, 0.0040, 0.95 - max(f.x, f.y))) * line_seen(0.003, pixel);
        float oil = smoothstep(0.66, 0.74, 0.7 * lk_noise(p + 43.0, 2.0) + 0.3 * mid - 0.3 * rm_kept);
        c *= mix(vec3(1.0), vec3(0.55, 0.52, 0.47), oil);
        spec = 0.06 + 0.22 * oil;
        gloss = 30.0;
    } else {
        // small fired tiles, brown and ochre or two greys, some cracked and some gone
        vec2 q = p / 0.040;
        ivec2 t = ivec2(floor(q));
        vec2 f = abs(fract(q) - 0.5);
        float s = seen(0.040, pixel);
        bool dark = variety == 1 ? (t.x & 3) == 0 || (t.y & 3) == 0 : ((t.x + t.y) & 1) == 0;
        c = col * mix(1.0, dark ? 0.62 : 1.20, s) * (0.84 + 0.20 * big + s * 0.16 * (lk_hash(t + 5) - 0.5));
        c = mix(c, vec3(0.070, 0.062, 0.052), 0.65 * smoothstep(0.440, 0.465, max(f.x, f.y)) * line_seen(0.0026, pixel));
        c = mix(c, RM_CEMENT * 0.62, (lk_hash(t + 43) < (0.008 + 0.40 * smoothstep(0.70, 0.90, lk_noise(vec2(t) * 0.04 + 9.0, 2.0))) * (1.0 - rm_kept) ? 1.0 : 0.0) * s);
        c = mix(c, c * vec3(0.66, 0.62, 0.54), 0.8 * worn);
        spec = 0.30 * (1.0 - 0.7 * worn);
        gloss = 40.0;
    }
    // the dirt of years, dust and grit
    c *= 0.80 + 0.26 * max(smoothstep(0.15, 0.65, lk_noise(p + 29.0, 2.0)), rm_kept);
    c = mix(c, vec3(0.165, 0.150, 0.125), 0.30 * (1.0 - rm_kept) * smoothstep(0.60, 0.95, 0.5 * w.fine + 0.5 * mid));
    c *= 1.0 - 0.40 * (1.0 - rm_kept) * near * smoothstep(0.82, 0.95, grit);
    return rm_litter(c, p, pixel, 0.055 * (1.0 - rm_kept));
}

// `rain`: how much of it has come through, 0 to 3.
vec3 rm_ceiling(vec3 col, int rain, vec2 p, Wear w, float pixel) {
    float big = w.big;
    float mid = w.mid;
    float fine = w.fine;
    float f = 0.64 * big + 0.30 * mid + 0.06 * fine;
    vec3 c = col * (0.88 + 0.14 * big + 0.08 * (fine - 0.5));
    c *= 1.0 - 0.45 * w.crack;
    if (rain > 0) {
        float at = 0.80 - 0.05 * float(rain);
        c = rm_stain(c, f, at);
        c = mix(c, c * vec3(0.80, 0.76, 0.68), smoothstep(at + 0.02, at + 0.20, f));
        // the plaster has come down off the laths where it was wet longest
        float s = seen(0.10, pixel);
        float g = 0.64 * lk_noise(w.cell + 3.0, 1.0) + 0.36 * lk_noise(w.cell + 19.0, 4.0);
        float off = mix(smoothstep(at + 0.07, at + 0.13, f), step(at + 0.10, g), s) * smoothstep(at - 0.05, at + 0.03, f);
        float lath = smoothstep(0.10, 0.22, abs(fract(p.x / 0.0165) - 0.5)) * seen(0.0165, pixel);
        c = mix(c, vec3(0.120, 0.102, 0.080) * (0.55 + 0.75 * lath) * (0.8 + 0.4 * mid), off);
    }
    return c;
}

// The finish of a surface: `along` and `up` are look.frag's, `byte` its grain.
vec3 rm_finish(int what, vec3 col, vec3 tint, float along, float up, float y, int byte, float pixel, inout float spec, inout float gloss) {
    int kind = int(tint.b * 255.0 + 0.5) & 3;
    int variety = int(tint.g * 255.0 + 0.5) & 3;
    vec2 p = vec2(along, what == ROOM_WALL ? y : up);
    // (a hair below the floor is not the top of the storey below)
    float h = byte > 0 ? fract(y / ROOM_RUN - float(255 - byte) / 255.0 + 0.016) * ROOM_RUN - 0.02 : 0.60;
    Wear w;
    w.big = lk_noise(p + 3.0, 1.0);
    w.mid = lk_noise(p + 19.0, 4.0);
    w.fine = lk_noise(p + 41.0, 16.0);
    w.grit = what == ROOM_CEILING ? 0.5 : lk_noise(p + 5.0, 64.0);
    w.crack = what == ROOM_FLOOR ? 0.0 : rm_crack(p, pixel);
    // what breaks off here: pieces `freq` to a unit, 0 for nothing; the more of them the higher `much` (0 to 1)
    vec2 from = p;
    float freq = 0.0;
    float much = 0.0;
    if (what == ROOM_CEILING) {
        freq = kind > 0 ? 10.0 : 0.0;
    } else if (what == ROOM_FLOOR) {
        if (kind == 2) {
            from = p + 7.0;
            freq = 9.0;
            much = 0.10;
        }
    } else if (kind == 2 && h < 0.475) {
        freq = 20.0;
        much = 0.24 + 0.42 * exp(-9.0 * h);
    } else if (!(kind == 1 && h < 0.82) && !(kind == 3 && h < 0.60)) {
        from = p + 77.0;
        freq = 11.0;
        much = 0.14 + 0.10 * exp(-5.0 * h);
    }
    w.off = 0.0;
    w.cell = p;
    if (freq > 0.0) {
        float at = 0.80 - 0.32 * much + 0.4 * rm_kept;
        float f = what == ROOM_CEILING ? 1.0 : rm_worn(from);
        if (f >= at - 0.16) {
            w.cell = rm_piece(from, freq).xy;
            w.off = mix(smoothstep(at - 0.04, at + 0.04, f), step(at, rm_worn(w.cell)), seen(1.0 / freq, pixel));
        }
    }
    if (what == ROOM_FLOOR) {
        return rm_floor(col, kind, variety, p, w, pixel, spec, gloss);
    }
    if (what == ROOM_CEILING) {
        return rm_ceiling(col, kind, p, w, pixel);
    }
    return rm_wall(col, kind, variety, p, h, w, pixel, spec, gloss);
}
