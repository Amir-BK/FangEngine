#version 450
// The overlay: flat-coloured rectangles. Positions arrive in normalized device coordinates (Vulkan's, y down), computed from
// pixel positions on the CPU, so there is nothing to transform.
layout(location = 0) in vec2 in_pos;
layout(location = 1) in vec4 in_color;

layout(location = 0) out vec4 v_color;

void main() {
    v_color = in_color;
    gl_Position = vec4(in_pos, 0.0, 1.0);
}
