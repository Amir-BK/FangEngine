// people.glsl - how a figure's skin, cloth, and hair and leather take the light (fang::batch MAT_SKIN, MAT_CLOTH, MAT_SHEEN; 20 to 22).
// Included by look.frag, which lights what this sets up. No pattern by place in the world: a figure moves, and it would crawl over it.

const int SKIN = 20;
const int CLOTH = 21;
const int SHEEN = 22;

void lk_person(int mat, int grain, vec3 n, vec3 view, vec3 l, float rain_wet, inout vec3 col, inout float wrap, inout float spec, inout float gloss) {
    float edge = 1.0 - clamp(dot(-view, n), 0.0, 1.0); // toward the outline
    bool is_dead = (grain & 1) != 0;
    float blood = float((grain >> 1) & 7) / 7.0;
    bool eye_glint = (grain & 16) != 0;

    if (is_dead) {
        if (eye_glint) {
            // Pale milky cataract sheen that catches flashlight & headlights eerily at night
            wrap = 0.25;
            col *= 1.15;
            spec = 0.45;
            gloss = 48.0;
        } else if (mat == SKIN) {
            // Necrotic bruised olive terminator & cooler clammy edge falloff
            wrap = 0.26;
            float nl = dot(n, l);
            float term = exp(-pow((nl - 0.06) * 3.2, 2.0));
            col *= mix(vec3(1.0), vec3(0.84, 0.90, 0.78), term * 0.55);
            col *= mix(vec3(1.0), vec3(0.92, 0.98, 0.95), edge * edge * 0.7);
            spec = 0.10;
            gloss = 26.0;
        } else if (mat == CLOTH) {
            // Heavier matte tattered folds
            wrap = 0.22;
            col *= 0.92 + 0.42 * edge * edge;
        } else {
            // Dead hair, worn leather, sunglasses lenses
            wrap = 0.14;
            col *= 1.0 + 0.55 * edge * edge;
            spec = 0.12;
            gloss = 22.0;
        }
        if (blood > 0.15) {
            col *= 1.0 - 0.16 * blood;
            spec = max(spec, 0.38 * blood);
            gloss = mix(gloss, 64.0, blood);
        }
    } else if (mat == SKIN) {
        // warm subsurface shadow terminator and outline scatter
        wrap = 0.36;
        float nl = dot(n, l);
        float term = exp(-pow((nl - 0.08) * 3.0, 2.0));
        col *= mix(vec3(1.0), vec3(1.16, 1.01, 0.92), term * 0.6);
        col *= mix(vec3(1.0), vec3(1.26, 1.16, 1.09), edge * edge);
        spec = 0.08;
        gloss = 22.0;
    } else if (mat == CLOTH) {
        // soft matte cotton/denim velvet rim, slightly deeper face-on so planar folds read cleanly
        wrap = 0.26;
        col *= 0.96 + 0.68 * edge * edge;
    } else {
        // hair, leather & boots: anisotropic band sheen (Kajiya-Kay style) along the vertical strand direction
        wrap = 0.16;
        col *= 1.0 + 0.8 * edge * edge;
        vec3 up_t = vec3(0.0, 1.0, 0.0) - n * n.y;
        float tl = length(up_t);
        vec3 t = tl > 0.01 ? up_t / tl : vec3(1.0, 0.0, 0.0);
        vec3 h = normalize(l - view);
        float th = dot(t, h);
        float band = pow(sqrt(max(1.0 - th * th, 0.0)), 18.0);
        float facing = clamp(dot(n, l) * 0.8 + 0.25, 0.0, 1.0);
        col += col * (0.36 * band * facing);
        spec = 0.08 + 0.10 * band * facing;
        gloss = 16.0;
    }

    // Dynamic rain weathering on outdoor humans and zombies
    if (rain_wet > 0.0) {
        if (mat == CLOTH) {
            col *= 1.0 - 0.18 * rain_wet;
        } else if (!eye_glint) {
            spec = max(spec, 0.22 * rain_wet);
            gloss = mix(gloss, 52.0, rain_wet * 0.6);
        }
    }
}
