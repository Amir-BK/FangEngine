#version 450
// The richer look's overlay: letters (a quad of the distance image each) and flat rectangles. Positions arrive in normalized device
// coordinates.
layout(location = 0) in vec2 in_pos;
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec4 in_color;
layout(location = 3) in vec3 in_shape; // the stroke's radius (units), pixels to a unit, 1 for the soft rim under a letter

layout(location = 0) out vec2 v_uv;
layout(location = 1) out vec4 v_color;
layout(location = 2) flat out vec3 v_shape;

void main() {
    v_uv = in_uv;
    v_color = in_color;
    v_shape = in_shape;
    gl_Position = vec4(in_pos, 0.0, 1.0);
}
