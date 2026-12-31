// What all passes of fangray share: the one descriptor set, the frame's numbers and the places of the pictures.
#extension GL_EXT_nonuniform_qualifier : require
#extension GL_EXT_shader_image_load_formatted : require

struct Geo { uint verts, first, mat, flags; };   // flags 1: light goes through
struct Mat { vec4 base; vec4 emit_metal; vec4 rtin; ivec4 tex; }; // rtin: roughness, transmission, ior, normal scale; tex: base, normal, orm, flags (1: laid by the place in the world, 2 m a tile)
struct Light { vec4 at; vec4 u; vec4 v; vec4 rad; }; // a rectangle: middle, half sides, light; at.w 1: an opening to the sky; it shines along cross(u, v)

layout(set = 0, binding = 1) readonly buffer Verts { uint w[]; } b_vert;
layout(set = 0, binding = 2) readonly buffer Index { uint i[]; } b_idx;
layout(set = 0, binding = 3) readonly buffer Geos { Geo g[]; } b_geo;
layout(set = 0, binding = 4) readonly buffer Mats { Mat m[]; } b_mat;
layout(set = 0, binding = 5) readonly buffer Lights { Light l[]; } b_light;
layout(set = 0, binding = 6) uniform sampler2D u_tex[1024];
layout(set = 0, binding = 7) uniform Frame {
    vec4 eye;        // w: tangent of half a pixel's angle
    vec4 right;      // to the picture's right edge at distance 1; w: width
    vec4 up;         // to its top edge; w: height
    vec4 fwd;        // w: frame number
    vec4 p_eye;      // the frame before; w: 1 if there was one
    vec4 p_right;
    vec4 p_up;
    vec4 p_fwd;
    vec4 jitter;     // xy in pixels, z: still frames so far, w: paths a pixel
    vec4 sun;        // towards it; w: the sine of its radius
    vec4 sun_rad;    // the light a face turned to it gets; w: scattering of the air a metre
    vec4 sky;        // zenith colour; w: strength
    vec4 haze;       // horizon colour; w: lights
    vec4 lens;       // radius, focus distance, exposure in stops, bounces
    vec4 room_lo;    // the room: outside it the sky is open
    vec4 room_hi;    // w: what to show (0 the picture)
} f;
layout(set = 0, binding = 8) uniform image2D u_img[40];
layout(set = 0, binding = 9) uniform sampler2D u_smp[40];

layout(push_constant) uniform Push { ivec4 a; ivec4 b; } pc; // a.x: which of each pair is this frame's (0, 1)

const int DIFF = 0, SPEC = 1, NORM = 2, PLACE = 4, ALB = 6, SALB = 7, GLOW = 8, AIR = 9, H_DIFF = 10, H_SPEC = 12, H_MOM = 14, F_DIFF = 16, F_SPEC = 18, H_AIR = 20, HDR = 22, H_TAA = 23, SUM = 25, BLOOM = 26, EYE = 32, OUT = 33, SOFT = 34;

const float PI = 3.14159265;
float lum(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }

vec3 octa(vec2 e) {
    vec3 v = vec3(e, 1.0 - abs(e.x) - abs(e.y));
    if (v.z < 0.0) v.xy = (1.0 - abs(v.yx)) * vec2(v.x >= 0.0 ? 1.0 : -1.0, v.y >= 0.0 ? 1.0 : -1.0);
    return normalize(v);
}

// where a place was in the picture of the frame before (xy 0..1, z: distance along its axis)
vec3 before(vec3 p) {
    vec3 d = p - f.p_eye.xyz;
    float z = dot(d, f.p_fwd.xyz);
    vec2 s = vec2(dot(d, f.p_right.xyz) / dot(f.p_right.xyz, f.p_right.xyz), dot(d, f.p_up.xyz) / dot(f.p_up.xyz, f.p_up.xyz)) / z;
    return vec3(s.x * 0.5 + 0.5, 0.5 - s.y * 0.5, z);
}
