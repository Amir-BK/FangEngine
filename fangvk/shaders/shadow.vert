#version 450
// The shadow maps of the richer look: positions (and the material: road paint, 16, lies a little above the road and throws no shadow), seen from the sun. With HORDE the instanced crowd (the bindings of horde.vert).
layout(location = 0) in vec3 in_pos;
#ifndef HORDE
layout(location = 1) in vec4 in_normal; // the fourth: the material
#endif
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
#ifndef HORDE
    // (nor do the road, its kerbs and its gravel, 26 to 28: they lie on the ground, and their little faces would only speckle it)
    int mat = int(in_normal.w < 0.0 ? in_normal.w * 127.0 + 128.5 : in_normal.w * 127.0 + 0.5);
    if (mat == 16 || (mat >= 26 && mat <= 28)) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0); // all three corners at one point outside: nothing is drawn
    }
#endif
}
