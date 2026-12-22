// people.glsl - how a figure's skin, cloth, and hair and leather take the light (fang::batch MAT_SKIN, MAT_CLOTH, MAT_SHEEN; 20 to 22).
// Included by look.frag, which lights what this sets up. No pattern by place in the world: a figure moves, and it would crawl over it.

const int SKIN = 20;
const int CLOTH = 21;
const int SHEEN = 22;

void lk_person(int mat, vec3 n, vec3 view, inout vec3 col, inout float wrap, inout float spec, inout float gloss) {
    float edge = 1.0 - clamp(dot(-view, n), 0.0, 1.0); // toward the outline
    if (mat == SKIN) {
        // light goes a little round it and comes back warm at the outline
        wrap = 0.35;
        col *= mix(vec3(1.0), vec3(1.26, 1.18, 1.12), edge * edge);
        spec = 0.07;
        gloss = 18.0;
    } else if (mat == CLOTH) {
        // the fuzz of cloth catches light at the outline, which keeps a figure apart from what is behind it
        wrap = 0.22;
        col *= 1.0 + 0.6 * edge * edge;
    } else {
        wrap = 0.15;
        col *= 1.0 + 0.8 * edge * edge;
        spec = 0.09; // more turns a flat lock of hair into a pale patch
        gloss = 14.0;
    }
}
