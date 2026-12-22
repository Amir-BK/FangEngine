#version 450
// The dressed crowd of the richer look (worldlib's people.rs): one posed mesh that every zombie shares, and what makes them different
// people in the instance's four look bytes. A vertex's colour bytes are not a colour: the region of paint, how bloody and how dirty the
// spot gets, and which part it belongs to (0: everybody's). A part this zombie does not have is moved out of sight, all three corners to
// one point. With SHADOW the same for the shadow maps. The region numbers are people.rs's, the look bytes zombie_look's.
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

// Faded, dirty clothes and dead skin, sRGB. Nothing is near black: a figure has to read against the road.
const vec3 SKIN[8] = vec3[8](
    vec3(138, 164, 128), vec3(158, 176, 148), vec3(122, 150, 134), vec3(164, 168, 138),
    vec3(136, 158, 154), vec3(118, 144, 108), vec3(154, 156, 140), vec3(128, 166, 138));
const vec3 TOP[16] = vec3[16](
    vec3(108, 128, 158), vec3(180, 170, 140), vec3(158, 88, 72), vec3(108, 142, 108),
    vec3(196, 190, 170), vec3(178, 142, 76), vec3(66, 118, 140), vec3(96, 136, 140),
    vec3(134, 136, 140), vec3(184, 158, 104), vec3(78, 96, 134), vec3(112, 122, 76),
    vec3(122, 90, 132), vec3(140, 108, 80), vec3(208, 204, 194), vec3(98, 100, 108));
const vec3 BOTTOM[16] = vec3[16](
    vec3(76, 100, 138), vec3(66, 84, 116), vec3(136, 120, 92), vec3(96, 106, 74),
    vec3(112, 116, 124), vec3(86, 86, 94), vec3(112, 90, 70), vec3(158, 138, 104),
    vec3(82, 98, 114), vec3(78, 80, 86), vec3(96, 120, 150), vec3(120, 100, 82),
    vec3(130, 130, 124), vec3(70, 92, 96), vec3(110, 76, 66), vec3(150, 146, 134));
const vec3 HAIR[8] = vec3[8](
    vec3(82, 56, 38), vec3(62, 52, 48), vec3(124, 88, 54), vec3(180, 144, 88),
    vec3(172, 150, 100), vec3(104, 100, 94), vec3(136, 64, 40), vec3(72, 60, 42));
const vec3 BOOT[4] = vec3[4](vec3(96, 68, 48), vec3(122, 90, 60), vec3(104, 104, 108), vec3(78, 74, 74));
const vec3 SHIRT[8] = vec3[8](
    vec3(204, 196, 174), vec3(146, 158, 170), vec3(174, 120, 100), vec3(126, 138, 104),
    vec3(214, 210, 202), vec3(120, 108, 134), vec3(186, 164, 110), vec3(100, 134, 146));
const vec3 CAP[4] = vec3[4](vec3(162, 68, 52), vec3(66, 90, 124), vec3(104, 110, 74), vec3(84, 82, 88));
const vec3 DRIED = vec3(92, 18, 14);
const vec3 MUD = vec3(82, 66, 42);
#endif

void main() {
    int region = int(in_color.r * 255.0 + 0.5);
    int part = int(in_color.a * 255.0 + 0.5);
    int b0 = int(in_look.r * 255.0 + 0.5);
    int b1 = int(in_look.g * 255.0 + 0.5);
    int b2 = int(in_look.b * 255.0 + 0.5);
    int mask = int(in_look.a * 255.0 + 0.5);
    vec4 p = vec4(in_pos, 1.0);
    vec3 world = vec3(dot(in_row0, p), dot(in_row1, p), dot(in_row2, p));
    bool there = part == 0 || (mask & (1 << (part - 1))) != 0;
#ifdef SHADOW
    gl_Position = there ? pc.light * vec4(world + pc.offset.xyz, 1.0) : vec4(2.0, 2.0, 2.0, 1.0);
#else
    world += pc.offset_fog_start.xyz;
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = there ? vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w) : vec4(2.0, 2.0, 2.0, 1.0);

    vec3 skin = SKIN[b1 & 7];
    vec3 top = TOP[b0 & 15];
    vec3 bottom = BOTTOM[b0 >> 4];
    vec3 hair = HAIR[(b1 >> 3) & 7];
    vec3 boot = BOOT[b1 >> 6];
    vec3 shirt = SHIRT[b2 & 7];
    bool short_sleeves = (b2 & 8) != 0;
    bool shorts = (b2 & 16) != 0;
    bool torn = (b2 & 32) != 0;
    bool waistcoat = (b2 & 64) != 0;
    bool open = (mask & 32) != 0; // a collar: the top stands open
    // clothes that have been out in all weathers: greyer and darker than new
    float worn = 0.14 + 0.05 * float((b0 ^ b1) & 3);
    top = mix(top, vec3(dot(top, vec3(0.30, 0.59, 0.11))), worn) * 0.94;
    bottom = mix(bottom, vec3(dot(bottom, vec3(0.30, 0.59, 0.11))), worn);
    shirt = mix(shirt, vec3(dot(shirt, vec3(0.30, 0.59, 0.11))) * vec3(1.02, 1.0, 0.9), worn) * 0.92;
    vec3 sleeve = waistcoat ? shirt : top;

    vec3 col = skin;
    bool bare = region == 0 || region == 22; // skin and hands
    if ((region == 25 || region == 26) && waistcoat) { region = 1; }
    if (region == 1) { col = top; }
    else if (region == 2) { col = open || waistcoat ? shirt : top; }
    else if (region == 3) { col = sleeve; }
    else if (region == 4) { col = short_sleeves || torn ? skin : sleeve; bare = short_sleeves || torn; }
    else if (region == 24) { col = short_sleeves || torn ? skin : sleeve * 0.76; bare = short_sleeves || torn; }
    else if (region == 5) { col = (mask & 64) != 0 ? skin : bottom; bare = (mask & 64) != 0; }
    else if (region == 6) { col = shorts ? skin : bottom; bare = shorts; }
    else if (region == 21) { col = shorts ? skin : min(bottom * 1.28, vec3(255.0)); bare = shorts; }
    else if (region == 23) { col = bottom * 0.74; }
    else if (region == 7) { col = boot; }
    else if (region == 8) { col = boot * 0.6; }
    else if (region == 9 || region == 27) { col = hair; }
    else if (region == 10) { col = vec3(86, 62, 42); }
    else if (region == 11) { col = vec3(46, 30, 28); }
    else if (region == 12) { col = vec3(214, 214, 180); }
    else if (region == 13) { col = vec3(70, 52, 40); }
    else if (region == 14) { col = vec3(120, 66, 62); }
    else if (region == 15) { col = CAP[(b0 + b1) & 3]; }
    else if (region == 16) { col = (waistcoat ? shirt : top) * 0.82; }
    else if (region == 17) { col = TOP[(b0 + 5) & 15] * 0.9; }
    else if (region == 18) { col = vec3(168, 146, 96); }
    else if (region == 19) { col = torn ? skin : (waistcoat ? top : top * 0.94); bare = torn; }
    else if (region == 20) { col = top * 0.72; }
    else if (region == 25) { col = (b0 & 3) == 1 ? top : top * 0.8; }
    else if (region == 26) { col = (b0 & 3) == 0 ? shirt : top; }

    // stains: the mesh says where, the look how much; a soft threshold gives each a core and a short edge
    float blood = smoothstep(0.34, 0.66, in_color.g) * ((b2 & 128) != 0 ? 0.95 : 0.7);
    float dirt = smoothstep(0.08, 0.62, in_color.b) * (0.5 + 0.16 * float((b0 + b1 * 3) & 3));
    if (region == 12 || region == 9 || region == 27 || region == 15) {
        blood = 0.0;
    }
    col = mix(col, MUD, dirt * (bare ? 0.7 : 1.0));
    col = mix(col, DRIED, blood);

    v_color = col / 255.0;
    // the material follows what shows: bare arms and legs are skin, not cloth
    float mat = in_normal4.w * 127.0;
    v_mat = bare && mat > 20.5 && mat < 21.5 ? 20.0 : mat;
    v_normal = vec3(dot(in_row0.xyz, in_normal4.xyz), dot(in_row1.xyz, in_normal4.xyz), dot(in_row2.xyz, in_normal4.xyz));
    v_rel = world - pc.cam_fog_end.xyz;
#endif
}
