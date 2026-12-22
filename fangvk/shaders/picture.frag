#version 450
// The picture is read texel by texel (no filtering: pixel art stays sharp), by the same rules as rattlib's software renderer
// (rattlib/src/image.rs): a sprite draws nothing outside its part; a shape holds the place inside its triangle's own range and then
// repeats the picture. Texels with alpha below half are left out, and so write no depth.
layout(set = 0, binding = 0) uniform sampler2D picture;

layout(push_constant) uniform Push {
    mat4 vp;
    vec4 mode;
} pc;

layout(location = 0) in vec2 v_uv;
layout(location = 1) flat in vec4 v_rect;
layout(location = 2) flat in vec3 v_color;
layout(location = 3) flat in vec2 v_base;
layout(location = 4) flat in vec4 v_map;

layout(location = 0) out vec4 out_color;

// i modulo n for any i, n above 0
int around(int i, int n) {
    return i >= 0 ? i % n : n - 1 - (-i - 1) % n;
}

void main() {
    ivec2 size = textureSize(picture, 0);
    ivec2 t;
    if (pc.mode.x > 0.5) {
        // SpriteMap::at (rattlib/src/image.rs): the same sum in the same order, not contracted, gives the same picture pixel
        vec2 p = floor(gl_FragCoord.xy);
        precise float u = v_base.x + v_map.x * p.x + v_map.y * p.y;
        precise float v = v_base.y + v_map.z * p.x + v_map.w * p.y;
        if (u < v_rect.x || v < v_rect.y || u >= v_rect.z || v >= v_rect.w) {
            discard;
        }
        t = ivec2(floor(vec2(u, v)));
    } else {
        vec2 low = v_rect.xy + 0.001;
        vec2 high = max(v_rect.zw - 0.001, low);
        ivec2 i = ivec2(floor(clamp(v_uv, low, high)));
        t = ivec2(around(i.x, size.x), around(i.y, size.y));
    }
    vec4 c = texelFetch(picture, t, 0);
    if (c.a < 0.5) {
        discard;
    }
    // rounded as the software renderer rounds: the texel's bytes, times the colour, to the nearest byte
    precise vec3 lit = floor(c.rgb * 255.0 + 0.5) * v_color;
    out_color = vec4(floor(lit + 0.5) / 255.0, 1.0);
}
