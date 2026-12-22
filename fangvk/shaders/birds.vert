#version 450
// One bird per instance, six vertices made here: two triangles, the wings, in a shallow V. The instance data is the record
// birds.comp writes (position relative to the flock's roost and the wing phase; velocity and how hard the wings beat), read as a
// per-instance vertex buffer. The matrix is the tree pass's (the depth row already reversed, see Gpu::draw_instances), so that the
// birds keep their place against the far terrain at a kilometre.
layout(location = 0) in vec4 in_pos;
layout(location = 1) in vec4 in_vel;

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start; // xyz: the flock's roost (renderer units), w: fog start
    vec4 cam_fog_end;      // xyz: camera position, w: fog end
    vec4 light_ambient;
    vec4 fog_color;        // rgb
} pc;

layout(location = 0) out vec3 v_rel; // position relative to the camera

const float HALF_SPAN = 0.34;   // 1 m: a goose more than a starling, so that a flock reads at a few hundred metres
const float FADE_FROM = 250.0;  // beyond this (750 m) the birds shrink, and by FADE_TO they are gone (worldvk keeps flocks farther out)
const float FADE_TO = 320.0;

void main() {
    vec3 at = pc.offset_fog_start.xyz + in_pos.xyz;
    float speed = length(in_vel.xyz);
    vec3 f = speed > 1.0e-4 ? in_vel.xyz / speed : vec3(0.0, 0.0, 1.0);
    vec3 side = cross(f, vec3(0.0, 1.0, 0.0));
    vec3 r = dot(side, side) > 1.0e-6 ? normalize(side) : vec3(1.0, 0.0, 0.0);
    vec3 u = cross(r, f);
    float dist = length(at - pc.cam_fog_end.xyz);
    // a little larger with distance (a bird of two metres is under two pixels at 500 m in a 720p picture), then fading out
    float size = HALF_SPAN * clamp(dist / 80.0, 1.0, 1.7) * (1.0 - smoothstep(FADE_FROM, FADE_TO, dist));
    float flap = sin(in_pos.w) * 0.65 * in_vel.w + 0.18;
    // the two wings: nose, tip, tail (and mirrored)
    int k = gl_VertexIndex;
    float mirror = k < 3 ? -1.0 : 1.0;
    int c = k % 3;
    vec3 q = vec3(0.0, 0.0, 0.55);            // the nose
    if (c == 1) {
        q = vec3(mirror, flap, -0.35);        // the wing tip
    } else if (c == 2) {
        q = vec3(0.0, 0.0, -0.20);            // the tail
    }
    vec3 world = at + (r * q.x + u * q.y + f * q.z) * size;
    vec4 clip = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(clip.x, -clip.y, clip.z, clip.w);
    v_rel = world - pc.cam_fog_end.xyz;
}
