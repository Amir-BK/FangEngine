#version 450
// Pictures (gpu/sprite.rs): rattlib's sprites and textured shapes. The matrix is the frame's view-projection for shapes in the world,
// and one that takes pixels for sprites; the conversion to Vulkan's clip space is world.vert's.
layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec2 in_uv;    // a place in the picture, in picture pixels (sprite: of pixel 0, 0)
layout(location = 2) in vec4 in_rect;  // u0, v0, u1, v1 of the part read
layout(location = 3) in vec3 in_color; // what the picture's colour is multiplied by
layout(location = 4) in vec4 in_map;   // sprite: how the place moves per pixel, (du/dx, du/dy, dv/dx, dv/dy)

layout(push_constant) uniform Push {
    mat4 vp;
    vec4 mode; // x: 1 for a sprite
} pc;

layout(location = 0) out vec2 v_uv;
layout(location = 1) flat out vec4 v_rect;
layout(location = 2) flat out vec3 v_color;
layout(location = 3) flat out vec2 v_base;
layout(location = 4) flat out vec4 v_map;

void main() {
    vec4 c = pc.vp * vec4(in_pos, 1.0);
    gl_Position = vec4(c.x, -c.y, (c.w - c.z) * 0.5, c.w);
    v_uv = in_uv;
    v_rect = in_rect;
    v_color = in_color;
    v_base = in_uv;
    v_map = in_map;
}
