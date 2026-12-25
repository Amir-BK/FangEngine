// How much of the sun reaches the point: the finest shadow map it is inside, nine taps of the hardware's 2 x 2 filter; `outside` beyond them all.
float sun_shadow(vec3 pos, vec3 n, float nl, float outside) {
    float bias_k = 1.0 + 2.0 * (1.0 - nl);
    float t = (lk.join.z > 0.0) ? lk.join.z : (1.0 / 4096.0);
    for (int i = 0; i < 4; i++) {
        vec3 p = pos + n * (lk.texel[i] * bias_k);
        vec3 s = (lk.cascade[i] * vec4(p, 1.0)).xyz;
        vec2 e = abs(s.xy - 0.5);
        float m = max(e.x, e.y);
        if (m > 0.492 || s.z <= 0.0 || s.z >= 1.0) {
            continue;
        }
        vec2 center = vec2(float(i & 1), float(i >> 1)) * 0.5 + s.xy * 0.5;
        float sum = 0.0;
        for (int y = -1; y <= 1; y++) {
            for (int x = -1; x <= 1; x++) {
                sum += texture(u_shadow, vec3(center + vec2(float(x), float(y)) * t, s.z));
            }
        }
        sum /= 9.0;
        return i == 3 ? mix(sum, outside, smoothstep(0.42, 0.492, m)) : sum;
    }
    return outside;
}
