#version 450
// The dressed crowd of the richer look (worldlib's planar.rs, "the dead"): a posed mesh that all zombies of one figure share, and what makes
// them different people in the instance's four look bytes. A vertex's colour bytes are not a colour: the region of paint, how bloody and how
// dirty the spot gets, and how light its plane is (hundredths). With SHADOW the same for the shadow maps. The region numbers are people.rs's,
// the look bytes zombie_look's and dead_look's.
layout(location = 0) in vec3 in_pos;
#ifndef SHADOW
layout(location = 1) in vec4 in_normal4; // the fourth: the material
#endif
layout(location = 2) in vec4 in_color;
layout(location = 3) in vec4 in_row0;
layout(location = 4) in vec4 in_row1;
layout(location = 5) in vec4 in_row2;
layout(location = 6) in vec4 in_look;

#ifdef SHADOW
layout(push_constant) uniform Frame {
    mat4 light;
    vec4 offset;
} pc;
#else
layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 fog_color;
} pc;

layout(location = 0) out vec3 v_normal;
layout(location = 1) out vec3 v_color;
layout(location = 2) out vec3 v_rel;
layout(location = 3) flat out float v_mat;

// Worn, washed-out clothes and dead skin, sRGB. Nothing is near black: a figure has to read against the road.
const vec3 SKIN[8] = vec3[8](
    vec3(172, 162, 152), vec3(156, 150, 136), vec3(144, 146, 134), vec3(164, 150, 134),
    vec3(132, 126, 116), vec3(148, 136, 122), vec3(118, 108, 98),  vec3(136, 138, 126));
const vec3 TOP[16] = vec3[16](
    vec3(98, 110, 128), vec3(150, 142, 120), vec3(128, 82, 72), vec3(90, 108, 88),
    vec3(158, 152, 136), vec3(138, 118, 78), vec3(72, 98, 108), vec3(90, 112, 112),
    vec3(116, 116, 116), vec3(142, 126, 96), vec3(76, 86, 108), vec3(100, 106, 76),
    vec3(104, 86, 106), vec3(116, 94, 74), vec3(168, 164, 154), vec3(86, 86, 90));
const vec3 BOTTOM[16] = vec3[16](
    vec3(76, 90, 112), vec3(66, 76, 96), vec3(116, 106, 86), vec3(86, 92, 70),
    vec3(98, 100, 104), vec3(78, 78, 82), vec3(98, 82, 68), vec3(130, 118, 94),
    vec3(80, 90, 100), vec3(74, 75, 78), vec3(90, 104, 124), vec3(104, 90, 76),
    vec3(112, 111, 106), vec3(72, 84, 86), vec3(94, 74, 66), vec3(126, 122, 112));
const vec3 HAIR[8] = vec3[8](
    vec3(74, 56, 42), vec3(58, 50, 46), vec3(104, 80, 56), vec3(140, 120, 84),
    vec3(128, 120, 104), vec3(96, 92, 86), vec3(104, 62, 46), vec3(66, 57, 44));
const vec3 BOOT[4] = vec3[4](vec3(92, 68, 52), vec3(108, 84, 60), vec3(92, 91, 92), vec3(76, 72, 70));
const vec3 SHIRT[4] = vec3[4](vec3(170, 164, 148), vec3(140, 146, 152), vec3(156, 146, 128), vec3(150, 150, 142));
const vec3 HAT[4] = vec3[4](vec3(122, 74, 62), vec3(74, 88, 106), vec3(96, 98, 74), vec3(84, 82, 84));
const vec3 DRIED = vec3(66, 16, 14);
const vec3 MUD = vec3(82, 66, 42);
// OUTFIT, the fourth look byte: 0 anybody, 1 police, 2 a soldier, 3 a worker, 4 a suit
const vec3 SUIT[4] = vec3[4](vec3(84, 84, 90), vec3(94, 86, 78), vec3(76, 82, 94), vec3(98, 96, 90));
const vec3 TIE[4] = vec3[4](vec3(118, 54, 50), vec3(66, 80, 112), vec3(116, 96, 56), vec3(70, 88, 72));

vec3 faded(vec3 c) {
    return mix(c, vec3(dot(c, vec3(0.30, 0.59, 0.11))) * vec3(1.03, 1.0, 0.94), 0.34);
}
#endif

void main() {
    int raw_reg = int(in_color.r * 255.0 + 0.5);
    int slot = raw_reg / 40;
    int b2 = int(in_look.b * 255.0 + 0.5);
    if (slot > 0 && ((b2 >> (slot + 1)) & 1) == 0) {
        gl_Position = vec4(0.0, 0.0, 0.0, 1.0);
#ifndef SHADOW
        v_normal = vec3(0.0, 1.0, 0.0);
        v_color = vec3(0.0);
        v_rel = vec3(0.0);
        v_mat = 0.0;
#endif
        return;
    }
    vec4 p = vec4(in_pos, 1.0);
    vec3 world = vec3(dot(in_row0, p), dot(in_row1, p), dot(in_row2, p));
#ifdef SHADOW
    gl_Position = pc.light * vec4(world + pc.offset.xyz, 1.0);
#else
    int region = raw_reg - slot * 40;
    float tone = in_color.a * 2.55;
    int b0 = int(in_look.r * 255.0 + 0.5);
    int b1 = int(in_look.g * 255.0 + 0.5);
    int outfit = int(in_look.a * 255.0 + 0.5);
    world += pc.offset_fog_start.xyz;
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);

    vec3 top = TOP[b0 & 15];
    vec3 bottom = BOTTOM[b0 >> 4];
    vec3 vest = vec3(112, 100, 76);
    vec3 trim = vest * 0.76;
    vec3 hat = HAT[(b0 + b1) & 3];
    vec3 pack = HAT[(b0 + (b1 >> 2)) & 3];
    vec3 strap = vec3(66, 56, 48);
    vec3 metal = vec3(132, 126, 110);
    if (outfit == 1) {
        top = vec3(76, 86, 110); bottom = vec3(60, 66, 82); vest = vec3(56, 58, 64); trim = vec3(48, 50, 56);
        hat = vec3(56, 63, 84); pack = vec3(62, 66, 74); strap = vec3(52, 49, 48); metal = vec3(172, 158, 104);
    } else if (outfit == 2) {
        top = vec3(108, 109, 84); bottom = vec3(101, 102, 80); vest = vec3(88, 88, 66); trim = vec3(76, 76, 58);
        hat = vec3(94, 96, 72); pack = vec3(92, 94, 70); strap = vec3(72, 68, 54);
    } else if (outfit == 3) {
        vest = (b0 & 1) == 0 ? vec3(178, 106, 52) : vec3(164, 158, 70); trim = vest * 0.86; metal = vec3(178, 176, 156); hat = vec3(152, 124, 68);
    } else if (outfit == 4) {
        top = SUIT[b0 & 3]; bottom = top * 0.94; trim = TIE[(b0 >> 2) & 3];
    }
    vec3 boot = BOOT[b1 >> 6];
    // washed out and dusty: the light of the game brings the colours up again
    top = faded(top);
    bottom = faded(bottom);
    vest = faded(vest);
    trim = faded(trim);
    hat = faded(hat);
    pack = faded(pack);

    vec3 col = SKIN[b1 & 7];
    bool bare = region == 0 || region == 22; // skin and hands
    if (region == 1) { col = top; }
    else if (region == 2) { col = SHIRT[b2 & 3]; }
    else if (region == 5) { col = bottom; }
    else if (region == 7) { col = boot; }
    else if (region == 8) { col = boot * 0.6; }
    else if (region == 9) { col = HAIR[(b1 >> 3) & 7]; }
    else if (region == 10) { col = vec3(78, 62, 48); }
    else if (region == 11) { col = slot == 4 ? vec3(32, 34, 38) : vec3(46, 30, 28); }
    else if (region == 12) { col = vec3(208, 206, 174); }
    else if (region == 13) { col = vec3(70, 52, 40); }
    else if (region == 14) { col = vec3(120, 66, 62); }
    else if (region == 15) { col = hat; }
    else if (region == 16) { col = top * 0.8; }
    else if (region == 18) { col = metal; }
    else if (region == 28) { col = pack; }
    else if (region == 30) { col = strap; }
    else if (region == 32) { col = slot == 4 ? faded(HAT[(b0 + b2) & 3]) : hat * 0.78; }
    else if (region == 33) { col = vest; }
    else if (region == 34) { col = trim; }
    col = min(col * tone, vec3(255.0));

    // stains: the mesh says where, the look how much; a soft threshold gives each a core and a short edge
    float blood = smoothstep(0.18, 0.86, in_color.g) * ((b2 & 128) != 0 ? 0.85 : 0.62);
    float dirt = smoothstep(0.08, 0.62, in_color.b) * (0.5 + 0.16 * float((b0 + b1 * 3) & 3));
    if (region == 12 || region == 9 || region == 15 || slot == 4) {
        blood = 0.0;
    }
    col = mix(col, MUD, dirt * (bare ? 0.7 : 1.0));
    col = mix(col, DRIED, blood);

    // Pack dead shading flags into v_mat's upper grain bits (read by look.frag / people.glsl)
    int base_mat = int(in_normal4.w * 127.0 + 0.5);
    int eye_glint = (region == 12 || region == 13) ? 16 : 0;
    if (eye_glint != 0 && base_mat == 0) {
        base_mat = 22; // MAT_SHEEN so lk_person adds pale cataract glint
    }
    if (slot == 4 && region == 11) {
        base_mat = 22; // sunglasses lens sheen
    }
    int blood_lvl = int(clamp(blood * 7.0, 0.0, 7.0) + 0.5);
    int z_grain = 1 | (blood_lvl << 1) | eye_glint;

    v_color = col / 255.0;
    v_mat = float(base_mat + z_grain * 128);
    v_normal = vec3(dot(in_row0.xyz, in_normal4.xyz), dot(in_row1.xyz, in_normal4.xyz), dot(in_row2.xyz, in_normal4.xyz));
    v_rel = world - pc.cam_fog_end.xyz;
#endif
}
