#version 450
#extension GL_GOOGLE_include_directive : require
// Soft balls of dust and smoke, and tongues of flame (gpu/puff.rs, the richer look): one instance each, six corners of a quad. A ball's
// quad faces the camera; a flame's stands upright and turns about the vertical only. What is the same all over a puff is worked out here,
// once a corner: the sun on it, the lamps, the haze in front of it. puff.frag gives it its shape.
layout(location = 0) in vec4 in_at;    // xyz: renderer units; w: a ball's radius, or for a flame minus half its width
layout(location = 1) in vec3 in_own;   // a ball: the ground's height it fades out towards, its seed, its turn; a flame: its height, its seed, unused
layout(location = 2) in vec4 in_color; // rgb; a ball's thickness or how strong a flame burns

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 clock; // x: seconds, for what moves inside them
} pc;

#define LK_SET 0 // the look's own set
#include "look.glsl"
#ifdef LK_TIME
const int GLASS = 8; // what night_scene.glsl names, though nothing here has them
const int LAMPGLASS = 29;
#include "night_scene.glsl"
#endif

layout(location = 0) out vec3 v_rel;          // of the corner, from the camera
layout(location = 1) out vec2 v_uv;           // a ball: -1 to 1 both ways; a flame: across -1 to 1, up 0 to 1
layout(location = 2) flat out vec4 v_color;   // as in_color, with what is lost near the camera taken off the fourth
layout(location = 3) flat out vec4 v_own;     // 1 for a flame, seed, turn, radius
layout(location = 4) flat out vec3 v_right;
layout(location = 5) flat out vec3 v_up;
layout(location = 6) flat out vec3 v_sun;     // the sun's light on a ball
layout(location = 7) out vec3 v_lamps;        // the lamps' on it
layout(location = 8) flat out vec3 v_haze_by; // the haze: a colour behind it becomes colour * by + add
layout(location = 9) flat out vec3 v_haze_add;
layout(location = 10) out float v_high;       // over its ground

const vec2 CORNER[6] = vec2[](vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));

void main() {
    bool flame = in_at.w < 0.0;
    float wide = abs(in_at.w);
    vec2 c = CORNER[gl_VertexIndex % 6];
    vec3 middle = in_at.xyz + (flame ? vec3(0.0, 0.4 * in_own.x, 0.0) : vec3(0.0));
    vec3 to = pc.cam_fog_end.xyz - middle;
    float far = max(length(to), 1.0e-4);
    vec3 toward = to / far;
    vec3 right;
    vec3 up;
    vec3 world;
    float near;
    if (flame) {
        vec2 flat_to = length(to.xz) > 1.0e-4 ? normalize(to.xz) : vec2(0.0, 1.0);
        right = vec3(flat_to.y, 0.0, -flat_to.x);
        up = vec3(0.0, 1.0, 0.0);
        v_uv = vec2(c.x, c.y * 0.5 + 0.5);
        world = in_at.xyz + right * (c.x * wide * 1.5) + up * (v_uv.y * in_own.x * 1.2);
        near = smoothstep(0.1, 0.5, far);
        v_own = vec4(1.0, in_own.y, 0.0, wide);
    } else {
        right = cross(vec3(0.0, 1.0, 0.0), toward);
        right = length(right) > 1.0e-3 ? normalize(right) : vec3(1.0, 0.0, 0.0);
        up = cross(toward, right);
        v_uv = c;
        world = in_at.xyz + (right * c.x + up * c.y) * wide;
        // one comes into it: it goes before it can be a flat sheet before the eye
        near = smoothstep(0.6 * wide, 1.7 * wide + 0.1, far);
        v_own = vec4(0.0, in_own.y, in_own.z, wide);
    }
    v_right = right;
    v_up = up;
    v_color = vec4(in_color.rgb, in_color.a * near);
    v_high = flame ? 1.0 : world.y - in_own.x;
    v_rel = world - pc.cam_fog_end.xyz;

    vec3 l = normalize(pc.light_ambient.xyz);
    vec3 rel = middle - pc.cam_fog_end.xyz;
    vec3 w = vec3(middle.x + lk.origin.x, middle.y, middle.z + lk.origin.y);
    v_sun = flame ? vec3(0.0) : lk_sun(l) * lk_cloud_shade(w, l);
    v_lamps = vec3(0.0);
#ifdef LK_TIME
    if (!flame) {
        if (day.amb_below.w > 0.5) {
            v_lamps = nt_lamps(world, vec3(0.0, 1.0, 0.0));
        }
        v_lamps += nt_headlamps(world, normalize(day.car.xyz - world + vec3(0.0, 1.0e-3, 0.0)));
    }
#endif
    v_haze_add = lk_haze(vec3(0.0), rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w);
    v_haze_by = lk_haze(vec3(1.0), rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w) - v_haze_add;

    vec4 p = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(p.x, -p.y, (p.w - p.z) * 0.5, p.w);
    if (v_color.a <= 0.0) {
        gl_Position = vec4(0.0, 0.0, -1.0, 1.0); // all corners at one point outside: nothing is drawn
    }
}
