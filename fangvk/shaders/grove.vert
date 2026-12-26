#version 450
#extension GL_GOOGLE_include_directive : require
// The branching trees of the richer look (docs/design/forest.md), instanced: from binding 0 the bark or the leaves of
// one variant (worldlib's eztree.rs), a tree of height 1 with its foot at the origin, from binding 1 one record per tree (mesh.rs
// GroveInstance). Shaded by look.frag; with SHADOW the same trees seen from the sun, the light's matrix in place of the camera's.
//
// A blade of the leaves is four vertices that all lie at its root; the first three colour bytes hold how far the corner is from there. They
// come through indices, so gl_VertexIndex is the vertex's place in the shape, and four to a blade say which blade it is.
// The blades' order is such that the first n of them are a fair sample of the crown, so a tree far away keeps only a share of them:
// blade k is there while k < keep * blades, shrinks to nothing over the last quarter of those, and all are larger the fewer there are. (A
// tree that is to have all of them whole has a keep of 4/3.)
layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec4 in_normal4; // the fourth: the material
layout(location = 2) in vec4 in_color;   // bark: a factor a channel (200/255 is one), and the radius; leaves: the corner's offset, and the factor in the fourth
layout(location = 3) in vec4 in_foot;    // xyz: the foot (renderer units), w: the height
layout(location = 4) in vec4 in_form;    // cos and sin of the turn, the spread (a factor on x and z), the share of the blades to keep
layout(location = 5) in vec4 in_leaf;    // the crown's colour, and in the fourth a factor on the size of all blades (a tree between two shapes) or on the bark's girth
layout(location = 6) in vec4 in_bark;    // the trunk's, and in the fourth a factor on the girth of the branches that the next bark is without

#include "wind.glsl"

layout(push_constant) uniform Frame {
    mat4 vp;               // SHADOW: from the renderer's space to the shadow map's clip space
    vec4 offset_fog_start;
    vec4 cam_fog_end;      // xyz: camera position
    vec4 light_ambient;    // w: the wind of the weather (wind.glsl), 0 without
    vec4 wind;             // x: time (seconds), yz: where the renderer's origin is in the world (with weather: less the wind's way), w: the blades of this shape
} pc;

#ifndef SHADOW
layout(location = 0) out vec3 v_normal;
layout(location = 1) out vec3 v_color;
layout(location = 2) out vec3 v_rel; // position relative to the camera
layout(location = 3) flat out float v_mat;
#endif

const float LEAF_REACH = 0.06; // eztree.rs has the same
const float BARK_REACH = 0.05; // likewise
const float GROW = 0.40;       // how much a crown's blades grow as it loses some: 0.5 would keep their area, and a crown overlaps itself
const float LARGEST = 9.0;

void main() {
    float mat = in_normal4.w * 127.0;
    float height = in_foot.w;
    vec3 p = in_pos;
    vec3 shade = in_color.rgb;
    vec3 tint = in_bark.rgb;
    bool leaf = int(mat + 0.5) == 19;
    if (leaf) {
        float kept = in_form.w * pc.wind.w;
        float there = clamp((kept - float(gl_VertexIndex / 4)) / max(0.25 * kept, 0.001), 0.0, 1.0) * in_leaf.a; // (a dead tree keeps none)
        if (there <= 0.0) {
            gl_Position = vec4(0.0, 0.0, -1.0, 1.0); // all corners at one point outside: nothing is drawn
#ifndef SHADOW
            v_normal = vec3(0.0, 1.0, 0.0);
            v_color = vec3(0.0);
            v_rel = vec3(0.0);
            v_mat = 0.0;
#endif
            return;
        }
        p += (in_color.rgb * 2.0 - 1.0) * vec3(1.0 / in_form.z, 1.0, 1.0 / in_form.z) * (LEAF_REACH * there * min(pow(min(in_form.w, 1.0), -GROW), LARGEST));
        shade = vec3(in_color.a);
        tint = in_leaf.rgb;
        mat = 30.0; // look.frag's CROWN
    } else {
        // Bark: the fourth byte has the branch's radius here and whether the next coarser bark is without this branch. The corner is that far
        // from the branch's axis along its normal, so a branch can be drawn down to a line before a coarser bark, or none, takes over.
        float code = floor(in_color.a * 255.0 + 0.5);
        float goes = step(127.5, code);
        float r = (code - 128.0 * goes) / 127.0;
        p -= in_normal4.xyz * (BARK_REACH * r * r * (1.0 - in_leaf.a * mix(1.0, in_bark.a, goes)));
    }
    p.xz *= in_form.z;
    vec3 world = in_foot.xyz + height * vec3(p.x * in_form.x + p.z * in_form.y, p.y, -p.x * in_form.y + p.z * in_form.x);
    // the wind: the whole tree leans in slow swells that run over the forest, the outer crown stirs a little more
    vec2 at = in_foot.xz + pc.wind.yz;
    float t = pc.wind.x;
    if (pc.light_ambient.w > 0.0) {
        // the trunk bows and swings back between the gusts, the boughs follow the more the farther out they reach, the leaves shiver
        vec2 blow = wd_blow(pc.light_ambient.w);
        float s = length(blow);
        float g = wd_gust(at);
        vec2 to = blow / max(s, 0.001);
        float own = 6.2831853 * fract(in_form.x * 3.7 + in_form.y * 5.3 + in_foot.w); // of this tree, whatever else changes
        float high = max(p.y, 0.0);
        float out_ = length(p.xz);
        float swing = sin(t * 1.5 + own);
        float along = high * high * (s * (0.004 + s * (0.012 + 0.042 * g)) + (0.004 + 0.012 * s * g) * swing);
        float beat = sin(t * 2.7 + own + 8.0 * p.x + 6.0 * p.y) + 0.5 * sin(t * 4.9 + own + 11.0 * p.z - 7.0 * p.y);
        along += out_ * (0.09 * s * s * g + (0.008 + 0.035 * s * g) * beat);
        world.xz += to * (height * along) + vec2(-to.y, to.x) * (height * (0.35 * high * high * (0.004 + 0.012 * s * g) * sin(t * 1.1 + 2.0 * own)));
        world.y += height * out_ * (0.006 + 0.028 * s * g) * sin(t * 3.4 + own + 7.0 * p.x - 9.0 * p.z);
        if (leaf) {
            float blade = float(gl_VertexIndex / 4);
            world += vec3(to.x, 0.6, to.y) * (height * s * (0.0015 + 0.0035 * g) * sin(t * (9.0 + fract(blade * 0.37) * 5.0) + blade * 2.4));
        }
    } else {
        float swell = sin(t * 0.9 + at.x * 0.23 + at.y * 0.17) + 0.5 * sin(t * 2.1 + at.x * 0.71 - at.y * 0.53);
        float stir = sin(t * 3.3 + 9.0 * p.x + 7.0 * p.y + at.x) * length(p.xz);
        world.xz += vec2(0.8, 0.6) * (height * (0.007 * swell * p.y * p.y + 0.010 * stir));
    }
#ifdef SHADOW
    gl_Position = pc.vp * vec4(world, 1.0);
#else
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);
    v_mat = mat;
    vec3 n = in_normal4.xyz;
    v_normal = vec3(n.x * in_form.x + n.z * in_form.y, n.y, -n.x * in_form.y + n.z * in_form.x);
    v_color = tint * shade * 1.275;
    v_rel = world - pc.cam_fog_end.xyz;
#endif
}
