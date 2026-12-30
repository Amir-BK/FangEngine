// Rotated 9-tap Vogel-disk PCF on one cascade tile.
float shadow_sample(int i, vec3 pos, vec3 n, float bias_k, float t, float rot) {
    vec3 p = pos + n * (lk.texel[i] * bias_k);
    vec3 s = (lk.cascade[i] * vec4(p, 1.0)).xyz;
    vec2 center = vec2(float(i & 1), float(i >> 1)) * 0.5 + s.xy * 0.5;
    float spread = 1.15 + 0.15 * float(i);
    float sum = 0.0;
    for (int k = 0; k < 9; k++) {
        float r = sqrt((float(k) + 0.5) / 9.0) * spread;
        float theta = float(k) * 2.3999632 + rot;
        vec2 off = vec2(cos(theta), sin(theta)) * (r * t);
        sum += texture(u_shadow, vec3(center + off, s.z));
    }
    return sum / 9.0;
}

// How much of the sun reaches the point: finest shadow map it is inside with rotated Vogel-disk PCF and smooth cascade blending; `outside` beyond them all.
float sun_shadow(vec3 pos, vec3 n, float nl, float outside) {
    float bias_k = 1.0 + 2.0 * (1.0 - nl);
    float t = (lk.join.z > 0.0) ? lk.join.z : (1.0 / 4096.0);
    float rot = 6.2831853 * fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    int ci = -1;
    float cm = 0.0;
    for (int i = 0; i < 4; i++) {
        vec3 p = pos + n * (lk.texel[i] * bias_k);
        vec3 s = (lk.cascade[i] * vec4(p, 1.0)).xyz;
        vec2 e = abs(s.xy - 0.5);
        float m = max(e.x, e.y);
        if (m <= 0.492 && s.z > 0.0 && s.z < 1.0) {
            ci = i;
            cm = m;
            break;
        }
    }
    if (ci < 0) {
        return outside;
    }
    float sum = shadow_sample(ci, pos, n, bias_k, t, rot);
    if (ci < 3) {
        if (cm > 0.432) {
            float blend = smoothstep(0.432, 0.492, cm);
            float next = shadow_sample(ci + 1, pos, n, bias_k, t, rot);
            return mix(sum, next, blend);
        }
        return sum;
    }
    return mix(sum, outside, smoothstep(0.42, 0.492, cm));
}
