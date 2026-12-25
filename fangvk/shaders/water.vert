#version 450
#extension GL_GOOGLE_include_directive : require
// The see-through water near the eye (the richer look with a sea): the corners of worldlib's water quads, moved by the swell and the surf.
layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec4 in_data;  // not a normal: x the depth beyond 52 units (in 384ths), z 1 for water above the sea's level
layout(location = 2) in vec4 in_color; // r the depth (-12 to 52 units), g the distance from the shore (-200 to 800), b the swell's share

layout(push_constant) uniform Frame {
    mat4 vp;
    vec4 offset_fog_start;
    vec4 cam_fog_end;
    vec4 light_ambient;
    vec4 phases; // waves::phases of the time
} pc;

#define LK_SET 0
#include "look_block.glsl"
#include "waves.glsl"
#include "surf.glsl"

layout(location = 0) out vec3 v_rel;
layout(location = 1) out vec4 v_data;  // depth (game units), shore distance, swell share, 1 above the sea's level
layout(location = 2) out vec2 v_slope; // of the swell
layout(location = 3) out vec3 v_flow;  // which way the water runs (renderer units a second), and how white it is

void main() {
    vec3 world = in_pos + pc.offset_fog_start.xyz;
    float depth = in_color.r * 64.0 - 12.0 + max(in_data.x, 0.0) * 384.0;
    float shore = in_color.g * 1000.0 - 200.0;
    float open = in_color.b;
    // where the water runs there is more in the same bytes (chunk.rs, sea_data)
    float fresh = in_data.z;
    int south = int(round(in_data.z * 127.0));
    v_flow = vec3(0.0);
    if (south != 0 && south != 127) {
        fresh = south > 0 ? 1.0 : 0.0;
        float lake = 31.0 / 255.0; // waves::LAKE
        v_flow = vec3(1.3 * in_data.y, 1.3 * (float(abs(south)) - 63.5) / 62.5, clamp((open - lake) * (255.0 / 200.0), 0.0, 1.0));
        open = lake;
    }
    vec2 at = world.xz + lk.origin.xy;
    float near = 1.0 - smoothstep(40.0, 120.0, length(world - pc.cam_fog_end.xyz));
    vec3 swell = wv_swell(at, pc.phases, depth, open) * near;
    float rise = 0.0;
    if (open > 0.5) {
        float phase = sf_phase(at, shore, lk.origin.z);
        float f = fract(phase);
        float crest = 1.0 - smoothstep(0.0, 0.3, min(f, 1.0 - f));
        float band = smoothstep(20.0, 140.0, shore) * (1.0 - smoothstep(250.0, 650.0, shore));
        rise = 0.11 * crest * band * sf_size(at, int(floor(phase + 0.5))) * near * smoothstep(0.0, 8.0, depth);
    }
    world.y += swell.x + rise;
    vec4 c = pc.vp * vec4(world, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);
    v_rel = world - pc.cam_fog_end.xyz;
    v_data = vec4(depth, shore, open, fresh);
    v_slope = swell.yz;
}
