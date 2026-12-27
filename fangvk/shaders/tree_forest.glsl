// tree_forest.glsl - the branching trees' stand-ins (tree.vert, docs/design/forest.md). The shape is a flat outline that turns to the camera: a
// left and a right corner on each of four rings, and a top; a vertex says which ring it is on (the colour's red) and on which side (the
// normal's x), and here are the outlines of the species. Its normals are a round crown's, so it is lit as one. A record's fourth number is, from
// the top: the turn (3 bits), the species (3), the rank's low 2 bits, how wide it is for its species (4), the rank's high 4 (worldlib's
// farforest.rs).
//
// Nothing switches here. Where the chunks' trees end, a stand-in grows inside the crown it stands for before that loses its leaves. And with
// the distance the trees go one by one, each at its rank, and the others get wider, so that the wood stays as full.
const int CACTUS = 7;
// height and radius of the four rings, in tree heights (eztree.rs: FAR)
const vec2 OUTLINE[32] = vec2[32](
    vec2(0.600, 0.106), vec2(0.700, 0.112), vec2(0.820, 0.169), vec2(0.920, 0.122),
    vec2(0.350, 0.291), vec2(0.500, 0.330), vec2(0.680, 0.308), vec2(0.860, 0.238),
    vec2(0.140, 0.162), vec2(0.340, 0.153), vec2(0.560, 0.119), vec2(0.780, 0.078),
    vec2(0.450, 0.157), vec2(0.580, 0.181), vec2(0.720, 0.170), vec2(0.870, 0.127),
    vec2(0.310, 0.160), vec2(0.480, 0.167), vec2(0.660, 0.125), vec2(0.840, 0.082),
    vec2(0.640, 0.127), vec2(0.730, 0.145), vec2(0.830, 0.157), vec2(0.920, 0.126),
    vec2(0.550, 0.091), vec2(0.660, 0.096), vec2(0.780, 0.082), vec2(0.890, 0.057),
    vec2(0.000, 0.060), vec2(0.350, 0.065), vec2(0.700, 0.065), vec2(0.950, 0.050));
// how light the leaves are there (eztree.rs: FAR_SHADE)
const vec4 SHADES[8] = vec4[8](
    vec4(0.79, 0.88, 0.92, 0.98),
    vec4(0.79, 0.78, 0.80, 0.91),
    vec4(0.71, 0.79, 0.84, 0.87),
    vec4(0.79, 0.80, 0.85, 0.93),
    vec4(0.77, 0.76, 0.79, 0.89),
    vec4(0.80, 0.78, 0.84, 0.93),
    vec4(0.68, 0.76, 0.84, 0.85),
    vec4(1.00, 1.00, 1.00, 1.00));
// the trunk below the crown: its colour (sRGB, about grove.rs's BARKS) and in the fourth its radius
const vec4 TRUNKS[8] = vec4[8](
    vec4(0.60, 0.40, 0.27, 0.012), vec4(0.40, 0.35, 0.29, 0.020), vec4(0.38, 0.30, 0.24, 0.013), vec4(0.80, 0.78, 0.74, 0.010),
    vec4(0.32, 0.29, 0.25, 0.012), vec4(0.58, 0.59, 0.51, 0.011), vec4(0.41, 0.34, 0.28, 0.011), vec4(0.0));
// How far the outline leans, in its radii there: the lowest ring to the camera, the highest away from it, the others and the top not. From the side
// that is not seen, and from above the outline is as large as the crown would be (within 5% up to 75 degrees), where an upright one is a line.
// Seen from below (woods on a mountainside) it leans the other way.
const float LEAN = 0.8;
const float KM = 1000.0 / 3.0; // renderer units
const vec2 SWAP = vec2(880.0, 1120.0); // (trees.rs has the same) beyond a place of its own in here a tree has the lighter of the two shapes

// The share of the trees that stand at a distance. Never more than farforest.rs has put into the tiles there (BAND_KM, BAND_KEEP), whose
// nearest corner is 170 m nearer than the middle a band goes by.
float forest_kept(float far) {
    const vec2 at[6] = vec2[6](vec2(0.9, 1.13), vec2(1.3, 0.70), vec2(2.3, 0.50), vec2(3.8, 0.35), vec2(5.8, 0.25), vec2(8.8, 0.18));
    float km = far / KM;
    float k = at[0].y;
    for (int i = 0; i < 5; i++) {
        k = mix(k, at[i + 1].y, clamp((km - at[i].x) / (at[i + 1].x - at[i].x), 0.0, 1.0));
    }
    return k;
}

void forest_tree() {
    uint w = uint(in_at.w * 65535.0 + 0.5);
    int kind = int((w >> 10) & 7u);
    vec2 foot = pc.offset_fog_start.xz + in_at.xy * 320.0;
    float away = length(foot - pc.cam_fog_end.xz + vec2(0.0, pc.fog_color.b));
    float grown;
    if (kind == CACTUS) { // the chunks have their own as plain meshes: this one is there or not, by the ring (as in tree.vert)
        float ring = pc.fog_color.w;
        float rr = floor(ring / 32768.0);
        vec2 c = floor(foot / 10.0);
        grown = abs(c.x) <= rr && abs(c.y) <= rr ? 0.0 : 1.0;
    } else {
        grown = smoothstep(0.0, 0.6, (away - pc.fog_color.r + pc.fog_color.g) / pc.fog_color.g);
    }
    float rank = (float(((w & 15u) << 2) | ((w >> 8) & 3u)) + 0.5) / 64.0;
    float kept = forest_kept(away);
    grown *= clamp((kept - rank) / (0.12 * kept), 0.0, 1.0); // the last eighth of those kept are shrinking
    // each tree changes its shape on its own, not a whole block of them at once
    bool light = in_color.a > 0.1;
    if (light != (away > mix(SWAP.x, SWAP.y, fract(in_at.x * 977.0 + in_at.y * 613.0)))) {
        grown = 0.0;
    }
    if (grown <= 0.0) {
        gl_Position = vec4(0.0, 0.0, -1.0, 1.0);
        v_normal = vec3(0.0, 1.0, 0.0);
        v_color = vec3(0.0);
        v_rel = vec3(0.0);
        v_mat = 0.0;
        return;
    }
    // such trees nearly touch, so it is the ground between them that has to be covered: wider, and higher only by the root of that, up to
    // the 30 m a record can say
    float wider = max(1.0, inversesqrt(kept * 0.94));
    float height = in_tint.a * 255.0 * 0.04;
    float tall = min(height * sqrt(wider), max(height, 10.2)) * grown;
    float broad = height * wider * grown * (0.80 + 0.03 * float((w >> 4) & 15u));
    int ring = int(in_color.r * 255.0 + 0.5);
    vec2 to = foot - pc.cam_fog_end.xz; // away from the camera
    to /= max(length(to), 0.001);
    vec2 out_to = vec2(-to.y, to.x) * in_normal.x; // from the axis to the corner
    vec2 looks = 0.8 * out_to - 0.6 * to; // the normals: between the two sides the crown looks at the camera
    vec2 lean = to * (pc.cam_fog_end.y < in_at.z * 655.35 ? -LEAN : LEAN);
    vec3 p;
    vec3 n;
    vec3 col;
    if (in_color.b > 0.5) { // the trunk
        vec4 t = TRUNKS[kind];
        vec2 crown = OUTLINE[kind * 4]; // it ends at the crown's lower edge, which leans: so it is never in front of the crown
        vec3 end = ring == 0 ? vec3(0.0, 0.0, -0.02 * tall) : vec3(-lean * crown.y * broad, crown.x * tall);
        p = (end + vec3(out_to * 0.83 * t.w * height * wider * grown, 0.0)).xzy;
        n = vec3(looks.x, 0.0, looks.y);
        col = t.rgb;
        v_mat = 12.0; // look.frag's BARK
    } else {
        vec2 here = ring < 4 ? OUTLINE[kind * 4 + ring] : vec2(1.0, 0.0);
        vec2 below = ring > 0 ? OUTLINE[kind * 4 + ring - 1] : vec2(here.x - 0.05, 0.0);
        vec2 above = ring < 3 ? OUTLINE[kind * 4 + ring + 1] : vec2(1.0, 0.0);
        // no crown is turned on a lathe: each tree has its own bumps, left and right
        float bump = fract(float(w) * 0.618034 + float(ring) * 0.382 + in_normal.x * 0.21);
        float r = here.y * ((light ? 0.67 : 0.78) + 0.28 * bump);
        float side = ring == 0 ? -here.y : ring == 3 ? here.y : 0.0;
        p = vec3((out_to * r + lean * side) * broad, here.x * tall).xzy;
        float slope = clamp((below.y - above.y) * broad / max((above.x - below.x) * tall, 1.0e-4), -1.2, 1.2);
        n = normalize(vec3(looks.x, slope + 0.35, looks.y)); // the leaves lean up a little (eztree.rs)
        if (ring == 4) {
            n = vec3(0.0, 1.0, 0.0);
        }
        col = in_tint.rgb * (ring < 4 ? SHADES[kind][ring] : SHADES[kind][3]);
        v_mat = kind == CACTUS ? 9.0 : 31.0; // look.frag's FOLIAGE and FARCROWN
    }
    vec3 world = vec3(foot.x + p.x, in_at.z * 655.35 + p.y, foot.y + p.z);
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, c.z, c.w);
    v_normal = n;
    v_color = col;
    v_rel = world - pc.cam_fog_end.xyz;
}
