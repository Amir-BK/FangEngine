#version 450
#extension GL_GOOGLE_include_directive : require
// Ground cover and the sprays of leaves on the near trees (the richer look only), instanced: from binding 0 the shape of one kind of
// plant in units of its size (worldlib's groundcover.rs), from binding 1 one record per plant in the layout of the stand-in trees
// (mesh.rs TreeInstance): x and z as unorm16 across 16 renderer units from 3 before the chunk's corner, y as unorm16 in game units,
// turn * 256 + rank, the colour and the size in game units. A plant shrinks into its foot with distance, those of low rank first, so
// that the cover thins out without an edge; the wind bends it more the higher up. Shaded by look.frag.
// With FAR: the plants as a scope shows them (docs/design/forest.md, "Through a rifle scope"). They stand out to 440 m, fewer and fewer the
// farther off they look, and blades of grass are as much wider that the ground stays as green.
#include "wind.glsl"

layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec4 in_normal4; // the fourth: the material
layout(location = 2) in vec4 in_color;   // a factor on the plant's colour (200/255 is one), or the colour itself (MAT_PLAIN)
layout(location = 3) in vec4 in_at;
layout(location = 4) in vec4 in_tint;

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start; // xyz: the chunk's corner (renderer units), w: fog start
    vec4 cam_fog_end;      // xyz: camera position, w: fog end
    vec4 light_ambient;    // xyz: unit vector towards the light, w: the wind of the weather (wind.glsl), 0 without
    vec4 wind;             // x: time (seconds), yz: where the renderer's origin is in the world (with weather: less the wind's way), w: where the last plants have shrunk away
                           // (FAR: how much a distance counts through the scope, below 0 for what is not made of blades; and the offset's y is how far the plants have grown, 0 to 1)
} pc;

#ifdef FAR
// worldvk's scopeplants.rs has the same numbers. A plant of rank r (0 to 1) stands until it looks FULL * (1 - r)^(-1 / POWER) renderer units away
const float RIM = 146.0;                 // where the last ones stand, by the real distance
const vec2 BLADES = vec2(7.0, 1.5);      // FULL and POWER of the grass ...
const vec2 LEAVES = vec2(12.0, 1.0);     // ... and of all else
#endif

#ifdef LK_TIME
#define LIGHT_HERE 1
// With the time of day, which the game always has, what hardly changes over a blade is worked out here, once a corner, and not once a pixel, where
// blade lies over blade: the tones of the meadow, the clouds' shade, the haze and where snow lies. (look.frag with PLANTS; it was more than half of what the
// grass cost.)
#define LK_SET 0 // the look's own set
#include "look.glsl"
float seen(float size, float pixel) {
    return clamp(1.6 - 3.2 * pixel / size, 0.0, 1.0);
}
#include "meadow.glsl"
layout(location = 4) out vec3 v_shade;  // how much of the sun the clouds let through; how much snow lies here and its bumps (weather_scene.glsl)
layout(location = 5) out vec3 v_keep;   // so much of a colour comes through the air ...
layout(location = 6) out vec3 v_air;    // ... and this is added on the way
layout(location = 7) out vec2 v_blade;  // x: blade height 0..1, y: rolling wind-wave crest intensity
#endif

layout(location = 0) out vec3 v_normal;
layout(location = 1) out vec3 v_color;
layout(location = 2) out vec3 v_rel; // position relative to the camera
layout(location = 3) flat out float v_mat;

void main() {
    uint packed_turn = uint(in_at.w * 65535.0 + 0.5);
    float turn = float(packed_turn >> 8) * (6.2831853 / 256.0);
    float rank = float(packed_turn & 255u) / 255.0;
    int mat = int(in_normal4.w * 127.0 + 0.5);
#ifdef FAR
    vec3 foot = vec3(pc.offset_fog_start.x + in_at.x * 16.0 - 3.0, in_at.y * 655.35, pc.offset_fog_start.z + in_at.z * 16.0 - 3.0);
    float sight = abs(pc.wind.w);
    vec2 thin = pc.wind.w > 0.0 ? BLADES : LEAVES;
    float looks = length(foot - pc.cam_fog_end.xyz) * sight;
    float go = min(thin.x * pow(max(1.0 - rank, 0.001), -1.0 / thin.y), RIM * sight * (0.82 + 0.18 * rank));
    float f = min(clamp((go - looks) / (0.2 * go), 0.0, 1.0), clamp(2.0 * pc.offset_fog_start.y - 1.0 + rank, 0.0, 1.0));
    float wider = pc.wind.w > 0.0 ? clamp(pow(looks / thin.x, 0.5 * thin.y), 1.0, 4.0) : 1.0;
#else
    vec3 foot = vec3(pc.offset_fog_start.x + in_at.x * 16.0 - 3.0, pc.offset_fog_start.y + in_at.y * 655.35, pc.offset_fog_start.z + in_at.z * 16.0 - 3.0);
    float dist = length(foot - pc.cam_fog_end.xyz);
    float end = pc.wind.w;
    float f = clamp((end * (0.55 + 0.45 * rank) - dist) / (0.14 * end), 0.0, 1.0);
    float sight = 1.0;
    float wider = mat == 18 ? clamp(pow(max(dist, 1.0) / 11.5, 0.50), 1.0, 3.4) : 1.0;
#endif
    if (f <= 0.0) {
        gl_Position = vec4(0.0, 0.0, -1.0, 1.0);
        v_normal = vec3(0.0, 1.0, 0.0);
        v_color = vec3(0.0);
        v_rel = vec3(0.0);
        v_mat = 0.0;
#ifdef LIGHT_HERE
        v_shade = vec3(1.0, 0.0, 0.0);
        v_keep = vec3(0.0);
        v_air = vec3(0.0);
        v_blade = vec2(0.0);
#endif
        return;
    }
    float size = floor(in_tint.a * 255.0 + 0.5) * 0.01;
    float cs = cos(turn);
    float sn = sin(turn);
    vec3 p = in_pos * (size * f);
    p.xz *= wider;
    vec3 world = foot + vec3(p.x * cs + p.z * sn, p.y, -p.x * sn + p.z * cs);
    vec3 n = in_normal4.xyz;
    vec3 vn = vec3(n.x * cs + n.z * sn, n.y, -n.x * sn + n.z * cs);
    float up = clamp(in_pos.y, 0.0, 1.3);
    // Persistent toroidal trample map: crushed blades stay matted down along travel direction.
    float crush = 0.0;
    vec2 push = vec2(0.0);
#ifdef LK_TIME
    if (mat == 18) {
        vec2 t_rel = world.xz - pc.cam_fog_end.xz;
        float t_mask = 1.0 - smoothstep(6.2, 7.6, max(abs(t_rel.x), abs(t_rel.y)));
        if (t_mask > 0.0) {
            vec4 tr = textureLod(u_trample, fract((world.xz + lk.origin.xy) * (1.0 / 16.0)), 0.0);
            crush = tr.b * t_mask;
            push = tr.rg * 2.0 - 1.0;
        }
    }
#endif
    float wind_keep = 1.0 - 0.78 * crush;
    float gust_crest = 0.0;
    // the wind: travelling rolling gusts that visibly sweep across the meadow, plus quicker shimmer
    vec2 at = world.xz + pc.wind.yz;
    float t = pc.wind.x;
    if (pc.light_ambient.w > 0.0) {
        // the plant bows with the wind, the more the higher up, and keeps its length; rolling waves catch sunlight
        vec2 blow = wd_blow(pc.light_ambient.w);
        float s = length(blow);
        float g = wd_gust(foot.xz + pc.wind.yz);
        vec2 to = blow / max(s, 0.001);
        // (one runs a little to the left of the wind, some 14 units long, the other well to the right, 20 units)
        float turn_to = s > 0.0 ? atan(to.y, to.x) * 1.27323954 : 0.0;
        float wA = wd_wave(at, turn_to - 0.516, 298.0, t * 1.65);
        float wB = wd_wave(at, turn_to + 1.339, 210.0, t * 0.92 - 1.3);
        float roll_g = wA * wA * 0.70 + wB * 0.36;
        float own = 6.2831853 * fract(rank * 7.0 + turn);
        float bow = s * (0.14 + s * (0.28 + 0.90 * g)) + (0.10 + 0.22 * s) * roll_g;
        float nod = sin(t * 2.5 + own) * (0.06 + 0.12 * s * g) + sin(t * 7.1 + own * 3.0 + 2.0 * in_pos.x) * (0.015 + 0.08 * s * s * g);
        float lean = min(bow + nod, 1.25) * up * wind_keep;
        world.xz += (to * sin(lean) + vec2(-to.y, to.x) * (0.35 * nod * up * wind_keep)) * max(p.y, 0.0);
        world.y -= max(p.y, 0.0) * (1.0 - cos(lean));
        if (mat == 18) {
            vn = normalize(vn + vec3(to.x * sin(lean) * 1.15, -(1.0 - cos(lean)) * 0.50, to.y * sin(lean) * 1.15));
            gust_crest = clamp(roll_g * roll_g, 0.0, 1.0);
        }
    } else {
        vec2 wdir = normalize(vec2(0.84, 0.54));
        float wA = sin(dot(at, vec2(0.26, -0.17)) - t * 1.65) * 0.5 + 0.5;
        float wB = sin(dot(at, vec2(0.11, 0.19)) - t * 0.92 + 1.3) * 0.5 + 0.5;
        float roll_g = wA * wA * 0.72 + wB * 0.38;
        float flutter = sin(t * 3.1 + turn * 7.0 + at.x * 1.7 + at.y * 1.3) * 0.14;
        float gust = (0.12 + 0.62 * roll_g + flutter) * wind_keep;
        world.xz += wdir * (0.28 * gust * size * f * min(max(in_pos.y, 0.0) * max(in_pos.y, 0.0), 1.3));
        world.y -= max(p.y, 0.0) * clamp(0.10 * gust * gust * up, 0.0, 0.32);
        if (mat == 18) {
            vn = normalize(vn + vec3(wdir.x * gust * 0.85, -0.18 * gust, wdir.y * gust * 0.85));
            gust_crest = clamp(roll_g * roll_g, 0.0, 1.0);
        }
    }
#ifdef LK_TIME
    if (mat == 18 && crush > 0.005) {
        world.xz += push * (crush * up * size * f * 1.35);
        world.y -= max(p.y, 0.0) * (crush * 0.88);
        vn = normalize(vn + vec3(push.x * crush * 1.35, -0.42 * crush, push.y * crush * 1.35));
    }
    // Progressive snow burial: deep snow sinks blades under the blanket, while carved tracks reveal matted blades poking through.
    float snow_carved = 0.0;
    if (mat == 18 && day.air.y > 0.0) {
        vec2 s_rel = world.xz - pc.cam_fog_end.xz;
        float s_mask = 1.0 - smoothstep(6.2, 7.6, max(abs(s_rel.x), abs(s_rel.y)));
        if (s_mask > 0.0) {
            snow_carved = textureLod(u_snow, fract((world.xz + lk.origin.xy) * (1.0 / 16.0)), 0.0).r * s_mask;
        }
        float bury = clamp((day.air.y - 0.15) * 1.15 * (1.0 - 0.85 * snow_carved), 0.0, 0.88);
        world.y -= max(p.y, 0.0) * (bury * 0.85);
    }
#endif
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);
    v_mat = in_normal4.w * 127.0;
    v_normal = vn;
    v_color = mat == 18 || mat == 19 ? in_color.rgb * in_tint.rgb * 1.275 : in_color.rgb;
    v_rel = world - pc.cam_fog_end.xyz;
#ifdef LIGHT_HERE
    vec3 l = pc.light_ambient.xyz;
    vec3 w = world + vec3(lk.origin.x, 0.0, lk.origin.y);
    v_color = lk_linear(v_color);
    if (mat == 18) {
        v_color = meadow(v_color, w.xz, length(v_rel) * 0.0015 * sight, lk_noise(w.xz + 11.0, 4.0));
        if (crush > 0.005) {
            v_color *= mix(1.0, 0.58, crush * (1.0 - 0.30 * up));
        }
    }
    v_blade = vec2(clamp(in_pos.y, 0.0, 1.0), gust_crest * wind_keep);
    v_shade = vec3(lk_cloud_shade(w, l), 0.0, 0.0);
    if (day.air.y > 0.0) {
        float start = mat == 18 ? 0.0 : 0.15; // grass and leaves, as in wx_surface
        v_shade.y = wx_lying(w.xz, length(v_rel) * 0.0015 * sight, clamp((day.air.y - start) / (1.0 - start), 0.0, 1.0));
        v_shade.z = lk_noise(w.xz, 2.0) - 0.5;
    }
    v_air = lk_haze(vec3(0.0), v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w);
    v_keep = lk_haze(vec3(1.0), v_rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w) - v_air;
#endif
}
