#version 450
#extension GL_GOOGLE_include_directive : enable
// Distant trees, instanced: the scenery's vertex format from binding 0 (one small shape: a tree of height 1 above its foot and crown
// radius 1, in a few flat faces) and, from binding 1 with one record per tree, where it stands in its tile (x and z unorm16 across
// 128 renderer units from the tile's corner - the trees', mode 0 below, across 320 from the corner of their block of tiles -, y unorm16 in game units, so 0.01 renderer units a step), how it is turned and shaped (the
// fourth unorm16 holds turn * 256 + shape), and its colour and size (unorm8: red, green, blue, and the height in steps of 3 game
// units). Shaded by world.frag, so lighting and fog are those of every other mesh (road strips by road.frag: the same, with an alpha).
//
// The matrix in the push constants is not the scenery's: its depth row is already the reversed depth (z = n (f - w) / (f - n), see
// Gpu::begin_frame), because the usual (w - z) / 2 loses its precision at kilometres, and the far pass has to agree with this to a few
// centimetres to hide trees behind a ridge. fog_color.w carries the ring: the chunks' own trees stand in the chunks within
// R = floor(ring / 32768) chunks of the camera's (a square) that are also within sqrt(ring - R * 32768) of it (a disc); a stand-in
// there would be a second tree beside the real one, so it is left out (moved out of the clip volume). Houses and roads are not left out
// here (worldvk uploads only those whose chunk is not drawn): their R is the chunk view's square, and for the houses the number below R
// is the half-width of the built square (both for the depth pull).
//
// The branching trees' stand-ins (FANG_VK_LOOK=1) have a shape and rules of their own: tree_forest.glsl.
//
// Five modes, by floor(fog_color.w / 2^22) (Gpu::draw_trees adds the shape's slot times 2^22 to the ring): 0 the trees above, 1 the
// distant houses (a unit house, scaled by the record's width, depth, storeys and rise), 2 the distant roads: flat strips of road, runway
// and apron lying on the far ground (a quad; its length, width, slope and direction are in the record, see the road branch below and
// worldlib's farroads.rs), 3 a landmark (Gpu::draw_landmark): a mesh as the chunks have it, drawn once where it stands, 4 wires
// (Gpu::draw_wires, see wire() below), which are drawn here at every distance and by nothing else.
layout(location = 0) in vec3 in_pos;
#ifdef LOOK
layout(location = 1) in vec4 in_normal4; // the fourth: the material
#define in_normal in_normal4.xyz
#define FLAT
layout(location = 3) flat out float v_mat;
#else
layout(location = 1) in vec3 in_normal;
#define FLAT flat
#endif
layout(location = 2) in vec4 in_color;
layout(location = 3) in vec4 in_at;
layout(location = 4) in vec4 in_tint;

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start; // xyz: the tile's corner (renderer units), w: fog start
    vec4 cam_fog_end;      // xyz: camera position, w: fog end
    vec4 light_ambient;    // xyz: unit vector towards the light, w: ambient
    vec4 fog_color;        // rgb, w: the ring
} pc;

layout(location = 0) FLAT out vec3 v_normal;
layout(location = 1) FLAT out vec3 v_color;
layout(location = 2) out vec3 v_rel; // position relative to the camera

// road strips: the narrowest a strip is drawn (half a width of 1.2 pixels), how faint a widened one may get, and the depth pull
const float ROAD_MIN_HALF_PX = 0.6;
const float ROAD_FAINTEST = 0.3;      // a street or a track
const float ROAD_FAINTEST_AREA = 0.6; // a cell of a runway or an apron: the cells beside it share its pixels, so one has to carry them
const float ROAD_PULL_PX = 0.7;       // pixels of the ground's depth gradient a strip is nearer than where it is drawn
const float ROAD_PULL_MAX = 0.9;      // of the distance, a stop for an eye in the strip's plane (the share below stays under 1 anyway)

#ifdef LOOK
#include "tree_forest.glsl"
#endif

// wires: one narrower on screen than a pixel or so is widened to that and blended by true / drawn width, as the road strips are
const float WIRE_MIN_HALF_PX = 0.6;
const float WIRE_FAINTEST = 0.3;  // how faint a widened one gets near: still a line against the sky
const float WIRE_FADE = 500.0;    // from here (1.5 km) that floor fades out ...
const float WIRE_GONE = 1000.0;   // ... and by here (3 km) nothing is left of a wire (worldvk's wires.rs culls there)
const float WIRE_PULL = 0.98;     // beyond the chunk view's square: of the distance, for the far map's ground that stands a little high

const float EDGE_KEEP = 0.02; // houses: the share of the distance beyond the chunk view's square that the pulled depth keeps

// The depth of a point of a thing that stands at its real height, `gap` below the far map's ground (hills the chunks flatten), and is drawn
// there: `c` is the point's place in clip space, `mid` the thing's middle, `ground` its floor. The far pass writes the far ground's depth, so
// the depth (only the depth) is taken from the thing shrunk towards the eye by k, which covers the same pixels.
//
// Inside the chunk view's square (the chunks -rr to rr from the camera's) the far pass writes only the depth of its edge, and what the chunks draw there
// must stay in front of a thing beyond it: a vertex is pulled no nearer than where the ray to it leaves the square (not at all
// inside), and keeps a little of its distance past that, so that the stand-ins there keep their order.
// One whose middle is in that square stands in for a chunk that is still missing: the stand-in trees round it are on the far
// ground, so it is still pulled, but no nearer than the edge of the built square (half-width d2), where all the chunks are drawn.
float pulled(vec3 p, vec4 c, vec2 mid, float k, float nearer, float rr, float d2) {
    vec3 eye = pc.cam_fog_end.xyz;
    float reach = abs(floor(mid.x / 10.0)) <= rr && abs(floor(mid.y / 10.0)) <= rr ? d2 : rr;
    vec2 to = p.xz - eye.xz;
    vec2 side = vec2(to.x > 0.0 ? (reach + 1.0) * 10.0 : -reach * 10.0, to.y > 0.0 ? (reach + 1.0) * 10.0 : -reach * 10.0);
    vec2 at = abs(side - eye.xz) / max(abs(to), vec2(1.0e-4));
    float leave = min(at.x, at.y); // the share of the way to the vertex that is inside the square
    float m = max(k, min(leave + (1.0 - leave) * EDGE_KEEP, 1.0));
    vec4 nc = pc.vp * vec4(eye + (p - eye) * (m * nearer), 1.0);
    return nc.z * c.w / nc.w;
}

// A wire. The mesh has two corners for every point of it: the position is the point on the wire (renderer units, x and z from the offset, y the
// height), the normal the wire's direction, the colour's alpha 128 for the second side plus the radius in tenths of a game unit.
// pc.offset_fog_start.y is half the frame's height in pixels. The corners are moved apart across the line of sight, in the world (by the wire's
// radius, or what makes WIRE_MIN_HALF_PX on screen), so that the ribbon faces the eye wherever it is. The alpha goes to the fragment shader as
// the normal's length, as the road strips' does; the normal itself is the wire's upper side, so its light does not change with the eye.
void wire(float ring) {
    vec3 p = in_pos + vec3(pc.offset_fog_start.x, 0.0, pc.offset_fog_start.z);
    vec3 eye = pc.cam_fog_end.xyz;
    vec3 t = normalize(in_normal);
    vec3 to_eye = eye - p;
    float dist = length(to_eye);
    uint packed_side = uint(in_color.a * 255.0 + 0.5);
    float side = packed_side < 128u ? -1.0 : 1.0;
    float r = float(packed_side & 127u) * 0.001;
    float focal_px = pc.offset_fog_start.y * length(vec3(pc.vp[0].y, pc.vp[1].y, pc.vp[2].y));
    float ahead = (pc.vp * vec4(p, 1.0)).w;
    float drawn = max(r, WIRE_MIN_HALF_PX * ahead / focal_px);
    vec3 across = cross(t, to_eye);
    float al = length(across);
    across = al > 1.0e-4 * dist ? across / al : normalize(vec3(-t.z, 0.0, t.x + 1.0e-4));
    vec3 q = p + across * (side * drawn);
    float faint = WIRE_FAINTEST * (1.0 - smoothstep(WIRE_FADE, WIRE_GONE, dist));
    float alpha = max(r / drawn, faint) * (1.0 - smoothstep(0.85 * WIRE_GONE, WIRE_GONE, dist));
    vec4 c = pc.vp * vec4(q, 1.0);
    // the far pass writes the far ground's depth beyond the chunk view's square (no chunk draws a wire: hence the far-off middle)
    float z = c.w > 1.0 ? pulled(q, c, vec2(1.0e9), WIRE_PULL, 1.0, floor(ring / 32768.0), 0.0) : c.z;
    gl_Position = vec4(c.x, -c.y, z, c.w);
    vec3 n = vec3(0.0, 1.0, 0.0) - t * t.y;
    float nl = length(n);
    v_normal = (nl > 0.01 ? n / nl : vec3(1.0, 0.0, 0.0)) * max(alpha, 0.002);
    v_color = in_color.rgb;
    v_rel = q - eye;
#ifdef LOOK
    v_mat = 0.0; // plain
#endif
}

void main() {
#ifdef LOOK
    v_mat = 9.0; // leaves
#endif
    float ring = pc.fog_color.w;
    float mode = floor(ring / 4194304.0);
#ifdef LOOK
    if (mode < 0.5 && in_color.a < 0.5) {
        forest_tree(); // the shape of the branching trees' stand-ins
        return;
    }
#endif
    ring -= mode * 4194304.0;
    if (mode > 3.5) {
        wire(ring);
        return;
    }
    if (mode > 2.5) {
        // landmark mode: the shape is a mesh in renderer units from its chunk's corner, with its own colours and materials. The record's x
        // says how far the far map's ground is above its floor, its z the floor (both unorm16 in game units)
        vec3 at = in_pos + pc.offset_fog_start.xyz;
        vec4 c = pc.vp * vec4(at, 1.0);
        float gap = in_at.x * 655.35;
        float over = pc.cam_fog_end.y - in_at.z * 655.35;
        float k = gap > 0.0 ? max(1.0 - (gap + 0.1) / max(over, 0.001), 0.85) : 1.0; // (as a house's, below)
        float rr = floor(ring / 32768.0);
        gl_Position = vec4(c.x, -c.y, pulled(at, c, pc.offset_fog_start.xz + 5.0, k, 1.0, rr, ring - rr * 32768.0), c.w);
#ifdef LOOK
        v_mat = in_normal4.w * 127.0;
#endif
        v_normal = in_normal;
        v_color = in_color.rgb;
        v_rel = at - pc.cam_fog_end.xyz;
        return;
    }
    float lx = in_at.x * 128.0;
    float lz = in_at.y * 128.0;
    if (mode < 0.5) { // the trees come in blocks of 4 x 4 tiles (worldvk's trees.rs: GROUP)
        lx = in_at.x * 320.0;
        lz = in_at.y * 320.0;
    }
    uint road_w = 0u;
    if (mode > 1.5) {
        // road mode: x and z hold the middle in 12 bits each (steps of 2 game units = 0.02), and the four bits above each hold half of the
        // strip's half width (the low half in x, the high half in z)
        uint px = uint(in_at.x * 65535.0 + 0.5);
        uint pz = uint(in_at.y * 65535.0 + 0.5);
        lx = float(px & 4095u) * 0.02;
        lz = float(pz & 4095u) * 0.02;
        road_w = (px >> 12) | ((pz >> 12) << 4);
    }
    float wx = pc.offset_fog_start.x + lx;
    float wz = pc.offset_fog_start.z + lz;
    float rr = floor(ring / 32768.0);
    float d2 = ring - rr * 32768.0;
    float cx = floor(wx / 10.0);
    float cz = floor(wz / 10.0);
    if (mode < 0.5 && abs(cx) <= rr && abs(cz) <= rr && cx * cx + cz * cz <= d2) {
        gl_Position = vec4(0.0, 0.0, -1.0, 1.0);
        v_normal = vec3(0.0, 1.0, 0.0);
        v_color = vec3(0.0);
        v_rel = vec3(0.0);
        return;
    }
    float ground = in_at.z * 655.35;
    uint packed_turn = uint(in_at.w * 65535.0 + 0.5);
    float turn = float(packed_turn >> 8) * (6.2831853 / 256.0);
    float cs = cos(turn);
    float sn = sin(turn);
    if (mode > 1.5) {
        // a strip of road, runway or apron lying on the ground: the shape is a flat quad from -1 to 1 in x (along the strip) and z (across);
        // the shape byte is the half length in steps of 4 game units (0.04) with its top bit set for a cell of a runway or an apron, road_w
        // the half width in the same steps, and the fourth byte of the tint the rise from the strip's start (x = -1) to its end (x = 1) as a
        // signed byte in steps of 3 game units (0.03). pc.offset_fog_start.y is half the frame's height in pixels (road strips only).
        //
        // Width: a road 6 m wide is a fraction of a pixel a few kilometres off (much less when it runs across the view, foreshortened),
        // and four samples a pixel make a dotted line of that. So the edges of a strip narrower on screen than 2 * ROAD_MIN_HALF_PX are
        // moved apart to that, on the screen, across the line the strip makes there (not in the world: that would take tens of metres of
        // ground, which hills and ridges cross), and it is drawn see-through by the ratio (road.frag blends it over the ground).
        //
        // Depth: the far pass writes one depth for a pixel, that of its centre, but the strip is tested at each sample with the depth of the
        // strip's plane there; a sample above the centre is farther than the ground's one depth, and lost, unless the strip is nearer by
        // what the ground's depth changes over that part of a pixel. So the depth (not the picture) is that of the plane's point some pixels
        // lower on the screen: ROAD_PULL_PX, and for the edge widening moved down the screen also how far it was moved (the ground's depth
        // there is nearer, while the vertex keeps the depth of the real edge; the edge moved up is nearer than its ground as it is). With x = those pixels' angle * distance / height of the eye
        // above the plane, it is nearer by the share x / (1 + x) of the distance. It lets a strip show through nothing that stands less high
        // on screen than those pixels.
        float half_px = pc.offset_fog_start.y;
        float hl = float(packed_turn & 127u) * 0.04;
        bool area = (packed_turn & 128u) != 0u;
#ifdef LOOK
        // by its colour, as the chunks have it (worldlib's town.rs, airfield.rs): grey asphalt, a grass runway, a dirt track or apron
        v_mat = abs(in_tint.r - in_tint.b) < 0.08 ? 7.0 : (in_tint.g > in_tint.r ? 6.0 : 15.0);
#endif
        float hwid = float(road_w) * 0.04;
        float sz = floor(in_tint.a * 255.0 + 0.5);
        if (sz > 127.5) {
            sz -= 256.0;
        }
        float rise = sz * 0.03;
        vec3 axis = vec3(cs, 0.5 * rise / max(hl, 1.0e-4), -sn); // along the strip, for a unit of its length
        vec3 across = vec3(sn, 0.0, cs);
        float alpha = 1.0;
        float pull_px = ROAD_PULL_PX;
        vec2 shift = vec2(0.0); // what widening adds to the vertex's place, in normalized device coordinates
        vec3 mid = vec3(wx + in_pos.x * hl * cs, ground + 0.5 * rise * in_pos.x, wz - in_pos.x * hl * sn);
        float focal_y = length(vec3(pc.vp[0].y, pc.vp[1].y, pc.vp[2].y));
        float focal_x = length(vec3(pc.vp[0].x, pc.vp[1].x, pc.vp[2].x));
        vec4 mc = pc.vp * vec4(mid, 1.0);
        if (mc.w > 0.0) {
            // the strip's half width in pixels, across the line it makes on screen: how its two directions move on screen (times w * w)
            vec4 a = pc.vp * vec4(axis, 0.0);
            vec4 b = pc.vp * vec4(across * hwid, 0.0);
            vec2 px = vec2(half_px * focal_y / focal_x, half_px);
            vec2 da = (a.xy * mc.w - mc.xy * a.w) * px;
            vec2 db = (b.xy * mc.w - mc.xy * b.w) * px;
            float len = length(da);
            float wide = abs(da.x * db.y - da.y * db.x) / max(len * mc.w * mc.w, 1.0e-6);
            if (wide < ROAD_MIN_HALF_PX && len > 0.0) {
                vec2 side = vec2(-da.y, da.x) / len; // across the line on screen, towards the strip's +z edge
                if (dot(db, side) < 0.0) {
                    side = -side;
                }
                float missing = ROAD_MIN_HALF_PX - wide;
                shift = side * (in_pos.z * missing) / px;
                pull_px += missing * max(-in_pos.z * side.y, 0.0); // the edge moved down the screen only
                alpha = max(wide / ROAD_MIN_HALF_PX, area ? ROAD_FAINTEST_AREA : ROAD_FAINTEST);
            }
        }
        vec3 rworld = mid + across * (in_pos.z * hwid);
        vec3 rn = normalize(vec3(-rise / (2.0 * max(hl, 1.0e-4)), 1.0, 0.0));
        rn = vec3(rn.x * cs, rn.y, -rn.x * sn);
        vec3 rel = rworld - pc.cam_fog_end.xyz;
        float above = max(dot(rn, -rel), 1.0e-3);
        float x = pull_px * length(rel) / (half_px * focal_y * above);
        float pull = min(x / (1.0 + x), ROAD_PULL_MAX);
        vec4 rc = pc.vp * vec4(rworld, 1.0);
        vec4 near_c = pc.vp * vec4(pc.cam_fog_end.xyz + rel * (1.0 - pull), 1.0);
        gl_Position = vec4(rc.x + shift.x * rc.w, -(rc.y + shift.y * rc.w), near_c.z * (rc.w / near_c.w), rc.w);
        // the alpha goes to road.frag as the normal's length (the shading normalizes it); flat, so a strip has its first vertex's
        v_normal = rn * alpha;
        v_color = in_tint.rgb;
        v_rel = rel;
        return;
    }
    if (mode > 0.5) {
        // house mode (worldlib's farhouses.rs has the record): x and z hold the middle in their upper 12 bits (steps of 3.125 game units =
        // 0.03125) and below it the gap (6 bits, steps of 8 game units = 0.08: how far the far map's ground is above the floor) and the
        // low bits of the two size codes; the shape byte the storeys (3: a hangar) and the codes' upper bits; the tint the walls' colour,
        // its fourth byte the roof's palette index (2 bits) and rise (6 bits, steps of 6 game units = 0.06). The shape has the walls
        // (colour alpha 1), four roofs, one in each palette colour (alpha = index / 255; the three others are left out), and a hangar's door
        // on the +z wall (alpha = 4 / 255; left out of a house), 2 game units in front of the wall as airfield.rs has it.
        uint px = uint(in_at.x * 65535.0 + 0.5);
        uint pz = uint(in_at.y * 65535.0 + 0.5);
        uint paint = uint(in_tint.a * 255.0 + 0.5);
        uint kind = uint(in_color.a * 255.0 + 0.5);
        bool roof = kind < 4u;
        bool door = kind == 4u;
        uint sb = packed_turn & 255u;
        bool big = (sb >> 6) == 3u; // a hangar: its own size steps, and walls 210 game units high
        if ((roof && kind != (paint >> 6)) || (door && !big)) {
            gl_Position = vec4(0.0, 0.0, -1.0, 1.0);
            v_normal = vec3(0.0, 1.0, 0.0);
            v_color = vec3(0.0);
            v_rel = vec3(0.0);
            return;
        }
        float along = float(((sb >> 3) & 7u) * 2u + ((pz >> 2) & 1u));
        float across = float((sb & 7u) * 2u + ((pz >> 3) & 1u));
        float hw = (big ? 500.0 + 100.0 * along : 320.0 + 32.0 * along) * 0.005;
        float hd = (big ? 500.0 + 100.0 * across : 320.0 + 32.0 * across) * 0.005;
        // walls from 10 below the base: a storey of a house is 100 and its floors stand 18 up; a section of a tower (no rise) has 90 and none
        bool section = (paint & 63u) == 0u;
        float wall = big ? 2.1 : (section ? (float(sb >> 6) + 1.0) * 0.9 + 0.1 : (float(sb >> 6) + 1.0) + 0.28);
        float rise = section ? 0.06 : float(paint & 63u) * 0.06;
#ifdef LOOK
        v_mat = roof ? 4.0 : (door ? 11.0 : 3.0); // shingles, the wood of a hangar's door, plaster
        if (!roof && !door && in_tint.r < 0.25) {
            v_mat = 40.0; // no wall is this dark but the glass of a control tower's cab, lit by night as in the chunks (MAT_GLASS + MAT_LIT)
        }
#endif
        float py = in_pos.y <= 1.0 ? in_pos.y * wall : wall + (in_pos.y - 1.0) * rise;
        vec3 q = vec3(in_pos.x * hw, py, in_pos.z * hd + (door ? 0.02 : 0.0));
        float hx = pc.offset_fog_start.x + float(px >> 4) * 0.03125; // wx and wz above have the bits below the position in them
        float hz = pc.offset_fog_start.z + float(pz >> 4) * 0.03125;
        vec3 hworld = vec3(hx + q.x * cs + q.z * sn, ground + q.y, hz - q.x * sn + q.z * cs);
        vec4 hc = pc.vp * vec4(hworld, 1.0);
        // The house stands at its real height, below the far map's ground where that keeps hills the chunks flatten, and the far pass
        // writes that ground's depth. So the depth (only the depth) is taken from a house shrunk towards the eye, which covers the same
        // pixels: by enough that its floor is above the far ground and the road strips lying on it. One factor for the whole house, so
        // its faces stay as they are to each other. At most 15%: a house must not show through a ridge.
        vec3 eye = pc.cam_fog_end.xyz;
        float gap = float((px & 15u) | ((pz & 3u) << 4)) * 0.08;
        float need = gap + 0.1;
        float over = eye.y - ground;
        float k = max(1.0 - need / max(over, 0.001), 0.85); // an eye below the floor pulls the most, so there is no jump
        // the door a hair nearer in depth than its wall: past the square the depths are too close together for its 2 units
        gl_Position = vec4(hc.x, -hc.y, pulled(hworld, hc, vec2(hx, hz), k, door ? 0.9999 : 1.0, rr, d2), hc.w);
        vec3 hn = vec3(in_normal.x / hw, in_normal.y / (roof ? max(rise, 1.0e-4) : wall), in_normal.z / hd);
        v_normal = vec3(hn.x * cs + hn.z * sn, hn.y, -hn.x * sn + hn.z * cs);
        v_color = roof || door ? in_color.rgb : in_tint.rgb;
        v_rel = hworld - eye;
        return;
    }
    float shape = float(packed_turn & 255u) / 255.0;
    float height = in_tint.a * 255.0 * 0.03;
    float radius = shape * 0.6 * height; // the crown radius is up to 0.6 of the height
    // the shape's x, z are in crown radii, its y in heights; turned about the vertical, then scaled
    vec3 p = vec3(in_pos.x * radius, in_pos.y * height, in_pos.z * radius);
    vec3 world = vec3(wx + p.x * cs + p.z * sn, ground + p.y, wz - p.x * sn + p.z * cs);
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, c.z, c.w);
    // a normal of the scaled shape: the shape's normal over the scale, turned the same way (world.frag normalizes)
    vec3 n = vec3(in_normal.x / max(radius, 1.0e-4), in_normal.y / max(height, 1.0e-4), in_normal.z / max(radius, 1.0e-4));
    v_normal = vec3(n.x * cs + n.z * sn, n.y, -n.x * sn + n.z * cs);
    v_color = in_color.rgb * in_tint.rgb;
    v_rel = world - pc.cam_fog_end.xyz;
}
