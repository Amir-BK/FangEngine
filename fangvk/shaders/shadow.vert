#version 450
// The shadow maps of the richer look: positions only, seen from the sun. With HORDE the instanced crowd (the bindings of horde.vert).
layout(location = 0) in vec3 in_pos;
#ifdef HORDE
layout(location = 3) in vec4 in_row0;
layout(location = 4) in vec4 in_row1;
layout(location = 5) in vec4 in_row2;
#endif

layout(push_constant) uniform Frame {
    mat4 light;  // from the renderer's space to the shadow map's clip space
    vec4 offset; // xyz: translation of the mesh
} pc;

void main() {
#ifdef HORDE
    vec4 p = vec4(in_pos, 1.0);
    vec3 world = vec3(dot(in_row0, p), dot(in_row1, p), dot(in_row2, p)) + pc.offset.xyz;
#else
    vec3 world = in_pos + pc.offset.xyz;
#endif
    gl_Position = pc.light * vec4(world, 1.0);
}
