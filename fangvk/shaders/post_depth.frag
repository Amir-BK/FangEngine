#version 450
// The richer look, after the scene: the depth buffer as the distance in front of the eye (renderer units), one value a pixel. With
// multisampling the farthest sample counts, so that a pixel on the rim of a tree against the sky is taken for sky and gets no shade.
#ifdef MS
layout(set = 0, binding = 0) uniform sampler2DMS u_depth;
#else
layout(set = 0, binding = 0) uniform sampler2D u_depth;
#endif

layout(push_constant) uniform Post {
    vec4 cam;  // near, far, tan(fov_x / 2), tan(fov_y / 2)
    vec4 size; // of the full picture: width, height; samples, unused
    vec4 v;
} pc;

layout(location = 0) out vec4 out_color;

void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
#ifdef MS
    float z = 1.0;
    for (int i = 0; i < int(pc.size.z); i++) {
        z = min(z, texelFetch(u_depth, p, i).r); // reversed: the smallest is the farthest
    }
#else
    float z = texelFetch(u_depth, p, 0).r;
#endif
    float n = pc.cam.x;
    float f = pc.cam.y;
    out_color = vec4(n * f / (z * (f - n) + n), 0.0, 0.0, 1.0);
}
