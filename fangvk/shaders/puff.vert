#version 450
#extension GL_GOOGLE_include_directive : require
// Soft balls of dust and smoke, and tongues of flame (gpu/puff.rs, the richer look): one instance each, six corners of a quad. A ball's
// quad faces the camera; a flame's stands upright, but for one seen from above, and turns about the vertical only. What is the same all over a puff is worked out here,
// once a corner: a ball's colour lit and in shade (the sun, the sky, the lamps and the haze on it), the haze in front of a flame. puff.frag gives
// it its shape; what it does for every point of a ball is little, for dust is many balls over one another.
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
layout(location = 3) flat out vec4 v_own;     // 0, seed, turn, radius; or 1 for a flame, seed, height, half its width
layout(location = 4) flat out vec3 v_right;
layout(location = 5) flat out vec3 v_up;
layout(location = 6) out vec3 v_lit;          // a ball's colour on the screen where it faces the sun
layout(location = 7) out vec3 v_shade;        // and where it does not
layout(location = 8) flat out vec3 v_haze_by; // the haze: a colour behind it becomes colour * by + add
layout(location = 9) flat out vec3 v_haze_add;
layout(location = 10) out float v_high;       // over its ground

const vec2 CORNER[6] = vec2[](vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));

void main() {
    bool is_flash = in_at.w < 0.0 && in_own.z > 0.5;
    bool flame = in_at.w < 0.0 && !is_flash;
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
    if (is_flash) {
        right = cross(vec3(0.0, 1.0, 0.0), toward);
        right = length(right) > 1.0e-3 ? normalize(right) : vec3(1.0, 0.0, 0.0);
        up = cross(toward, right);
        v_uv = c;
        world = in_at.xyz + (right * c.x + up * c.y) * wide;
        near = smoothstep(0.05, 0.15, far);
        v_own = vec4(2.0, 0.0, 0.0, wide);
    } else if (flame) {
        vec2 flat_to = length(to.xz) > 1.0e-4 ? normalize(to.xz) : vec2(0.0, 1.0);
        right = vec3(flat_to.y, 0.0, -flat_to.x);
        // (seen from above it leans back, or one would see little but its foot)
        up = normalize(mix(vec3(0.0, 1.0, 0.0), cross(toward, right), 0.6 * smoothstep(0.2, 0.85, toward.y)));
        vec2 lean = in_color.rg * 2.0 - 1.0;
        lean = vec2(abs(lean.x) < 0.015 ? 0.0 : lean.x, abs(lean.y) < 0.015 ? 0.0 : lean.y);
        vec3 wind3 = vec3(lean.x, 0.0, lean.y);
        v_uv = vec2(c.x, c.y * 0.5 + 0.5);
        world = in_at.xyz + right * (c.x * wide * 1.55) + (up + wind3 * 0.55) * (v_uv.y * in_own.x * 1.25);
        near = smoothstep(0.1, 0.5, far);
        v_own = vec4(1.0, in_own.y, in_own.x, wide);
        v_lit = vec3(dot(wind3, right), length(lean), 0.0);
    } else {
        right = cross(vec3(0.0, 1.0, 0.0), toward);
        right = length(right) > 1.0e-3 ? normalize(right) : vec3(1.0, 0.0, 0.0);
        up = cross(toward, right);
        v_uv = c;
        world = in_at.xyz + (right * c.x + up * c.y) * wide;
        // one comes into it: it goes before the eye reaches its middle. A big one is still there far inside its own radius, or a cloud would
        // have a room cleared round the one who stands in it.
        near = smoothstep(0.25 + 0.1 * wide, 0.8 + 0.7 * wide, far);
        if (in_own.y < 0.0) {
            near = smoothstep(0.06, 0.30, far); // breath is small and thin: a face fills the picture before it is in the way
        }
        float ember_q = floor(max(in_own.y, 0.0) / 1024.0);
        float ember = min(ember_q / 63.0, 1.0);
        float seed_raw = in_own.y - ember_q * 1024.0;
        v_own = vec4(-ember, seed_raw, in_own.z, wide);
    }
    v_right = right;
    v_up = up;
    v_color = vec4(in_color.rgb, in_color.a * near);
    v_high = flame ? 1.0 : world.y - in_own.x;
    v_rel = world - pc.cam_fog_end.xyz;

    vec3 l = normalize(pc.light_ambient.xyz);
    vec3 rel = middle - pc.cam_fog_end.xyz;
    v_haze_add = lk_haze(vec3(0.0), rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w);
    v_haze_by = lk_haze(vec3(1.0), rel, l, pc.offset_fog_start.w, pc.cam_fog_end.w) - v_haze_add;
    if (!flame) {
        v_lit = vec3(0.0);
    }
    v_shade = vec3(0.0);
    if (!flame && !is_flash) {
        float ember = max(-v_own.x, 0.0);
        vec3 hb = v_haze_by;
        vec3 w = vec3(middle.x + lk.origin.x, middle.y, middle.z + lk.origin.y);
        vec3 sun = lk_sun(l) * lk_cloud_shade(w, l) * 0.46;
        vec3 corner_n = normalize(right * (c.x * 0.6) + up * (c.y * 0.9) + toward * 0.5);
        vec3 lamps = vec3(0.0);
#ifdef LK_TIME
        if (day.amb_below.w > 0.5) {
            lamps = nt_lamps(world, corner_n);
        }
        lamps += nt_headlamps(world, normalize(day.car.xyz - world + vec3(0.0, 1.0e-3, 0.0)));
#endif
        // darker underneath: each corner sees more sky or more ground
        vec3 sky = lk_ambient(corner_n) * 1.05 + lamps * 0.9;
        vec3 albedo = lk_linear(in_color.rgb);
        v_lit = lk_finish(albedo * (sun + sky) * hb + v_haze_add);
        v_shade = lk_finish(albedo * sky * hb + v_haze_add);
        // Repurpose unused haze varyings for clouds: sun forward-scattering rim and warm fire under-glow tint.
        vec3 view_dir = rel / max(length(rel), 1.0e-4);
        float fwd = pow(max(dot(view_dir, l), 0.0), 4.0);
        v_haze_by = min(sun * (0.28 * fwd) * hb, vec3(0.65));
        v_haze_add = ember > 0.0 ? vec3(1.0, 0.36, 0.05) * hb : vec3(0.0);
        if (in_own.y < 0.0) {
            // breath is droplets and no dust: the light goes through it, so its far side is hardly darker, and against the sun it shines
            v_shade = mix(v_shade, v_lit, 0.75);
            v_haze_by = min(sun * (0.10 + 0.75 * fwd) * hb, vec3(0.65));
        }
    }

    vec4 p = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(p.x, -p.y, (p.w - p.z) * 0.5, p.w);
    if (v_color.a <= 0.0) {
        gl_Position = vec4(0.0, 0.0, -1.0, 1.0); // all corners at one point outside: nothing is drawn
    }
}
