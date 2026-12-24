#version 450
// The richer look: ambient occlusion at half the size, from the depth alone. A half-size pixel stands for the full pixel (2 x, 2 y). Its
// place and the surface's direction come from the depth around it; a few points on a spiral round it say how much of the space above the
// surface within RADIUS is filled. A point farther than RADIUS counts for nothing, so what stands in front of a far background throws no
// halo onto it. The spiral is turned by the pixel's place in a 4 x 4 pattern, which the blur after it averages away.
layout(set = 0, binding = 0) uniform sampler2D u_dist;

layout(push_constant) uniform Post {
    vec4 cam;  // near, far, tan(fov_x / 2), tan(fov_y / 2)
    vec4 size; // of the full picture: width, height; samples, unused
    vec4 v;
} pc;

layout(location = 0) out vec4 out_color;

const float RADIUS = 0.40;    // renderer units (3 m)
const float FADE_FROM = 28.0; // no shade is left beyond FADE_TO
const float FADE_TO = 64.0;
const int SAMPLES = 12;
const float THIN = 0.017;     // a thing with nothing beside it so far to its left and right (5 cm) is a blade of grass, a leaf, a wire ...

float dist_at(ivec2 p) {
    return texelFetch(u_dist, clamp(p, ivec2(0), ivec2(pc.size.xy) - 1), 0).r;
}

// the place of pixel p at distance d, in the eye's space (x right, y up, z ahead)
vec3 place(ivec2 p, float d) {
    vec2 ndc = (vec2(p) + 0.5) / pc.size.xy * 2.0 - 1.0;
    return vec3(ndc.x * pc.cam.z, -ndc.y * pc.cam.w, 1.0) * d;
}

void main() {
    ivec2 h = ivec2(gl_FragCoord.xy);
    ivec2 p = h * 2;
    float d = dist_at(p);
    if (d > FADE_TO) {
        out_color = vec4(1.0);
        return;
    }
    vec3 at = place(p, d);
    // the neighbour on each side that is nearer in depth: across an edge the other one belongs to something else
    float dl = dist_at(p - ivec2(1, 0));
    float dr = dist_at(p + ivec2(1, 0));
    float du = dist_at(p - ivec2(0, 1));
    float dd = dist_at(p + ivec2(0, 1));
    vec3 ax = abs(dr - d) < abs(dl - d) ? place(p + ivec2(1, 0), dr) - at : at - place(p - ivec2(1, 0), dl);
    vec3 ay = abs(dd - d) < abs(du - d) ? place(p + ivec2(0, 1), dd) - at : at - place(p - ivec2(0, 1), du);
    vec3 n = normalize(cross(ax, ay));
    if (dot(n, at) > 0.0) {
        n = -n;
    }
    float reach = min(RADIUS / (d * pc.cam.w) * 0.5 * pc.size.y, pc.size.y * 0.09); // the radius in pixels
    if (reach < 2.0) {
        out_color = vec4(1.0);
        return;
    }
    int k = (h.x & 3) * 4 + (h.y & 3);
    float turn = float((k * 7) & 15) * (6.2831853 / 16.0);
    float shift = float((k * 5) & 15) / 16.0;
    float bias = 0.006 + 0.0015 * d; // the depth's own roughness
    float sum = 0.0;
    for (int i = 0; i < SAMPLES; i++) {
        float t = (float(i) + 0.3 + 0.7 * shift) / float(SAMPLES);
        float a = turn + float(i) * 2.3999632;
        ivec2 q = p + ivec2(floor(vec2(cos(a), sin(a)) * (1.0 + t * reach) + 0.5));
        vec3 to = place(q, dist_at(q)) - at;
        float far2 = dot(to, to);
        float over = (dot(to, n) - bias) / sqrt(far2 + 1.0e-6); // how high above the surface the point stands, as a cosine
        sum += max(over, 0.0) * clamp(1.0 - far2 / (RADIUS * RADIUS), 0.0, 1.0);
    }
    float open = 1.0 - clamp(sum * (4.0 / float(SAMPLES)), 0.0, 0.85);
    open = mix(open, 1.0, smoothstep(FADE_FROM, FADE_TO, d));
    open = mix(1.0, open, clamp(reach / 4.0 - 0.5, 0.0, 1.0)); // too small to sample well: fade out
    // ... and is lit from all round: its upright face would otherwise count the ground before it as a wall, and a meadow be full of dark spikes
    int w = int(clamp(THIN / (d * pc.cam.z) * 0.5 * pc.size.x + 0.5, 1.0, 40.0));
    float beside = min(dist_at(p - ivec2(w, 0)), dist_at(p + ivec2(w, 0))) - d;
    open = mix(open, 1.0, 0.85 * smoothstep(bias, 3.0 * bias, beside));
    out_color = vec4(open, open, open, 1.0);
}
