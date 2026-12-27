// roomlight.glsl - the daylight in a house: for a place in one of the rooms of the nearest houses, what comes straight in at the windows and
// doors of that room, and what its walls throw back. The rooms and their openings are in the block of the time of day (worldlib's
// roomlight.rs fills it), places in the house's own frame: `a` across its front, `f` towards the front, `h` above its ground floor. Included by
// look.frag when it is compiled with LK_TIME.

const float RL_GAIN = 9.0; // of what comes straight in: a picture has no eye that gets used to a dim room
const float RL_DOOR = 3.0; // and of the light of the next room in a doorway

// What a window shows of the world in a direction that goes up by `e`: ground, the far side, the sky.
vec3 rl_view(float e) {
    vec3 up = mix(day.amb_up.rgb, vec3(dot(day.amb_up.rgb, vec3(0.30, 0.59, 0.11))), 0.45);
    return mix(mix(day.amb_below.rgb * 1.2, day.amb_side.rgb, smoothstep(-0.40, 0.05, e)), up, smoothstep(0.05, 0.55, e));
}

// What a room has without a window or an open door: with the power out next to nothing, else its lamps.
vec3 rl_base(vec3 n) {
    bool dead = day.glow.w < 0.0;
    vec3 bright = dead ? day.amb_side.rgb * vec3(0.17, 0.17, 0.175) : vec3(0.40, 0.375, 0.34);
    vec3 dark = dead ? vec3(0.015, 0.016, 0.027) : vec3(0.165, 0.165, 0.22) * min(day.amb_side.b / 0.215, 1.0);
    return mix(bright, dark, day.sun.w) * (0.80 + 0.12 * abs(n.x) + 0.06 * n.z + 0.10 * n.y);
}

// The light on a surface at `pos` that looks along `n`; returns how much of it to take (0: not in a room that is known).
float rl_light(vec3 pos, vec3 n, float wrap, out vec3 light) {
    light = vec3(0.0);
    for (int i = 0; i < 2; i++) {
        vec4 at = day.room[i * 5];
        if (at.w <= 0.0) {
            continue;
        }
        vec4 turn = day.room[i * 5 + 1];
        vec4 up = day.room[i * 5 + 2];
        float over = day.room[i * 5 + 4].x;
        float used = mix(day.room[i * 5 + 4].y, 1.0, day.sun.w); // the eye to the room: by day a window is dark from the street
        // a little off the surface, so that a wall is in the room it looks into
        vec3 d = pos + n * 0.025 - at.xyz;
        vec3 x = vec3(dot(d.xz, turn.xy), dot(d.xz, vec2(turn.y, -turn.x)), d.y);
        if (min(x.x, x.y) < -over || x.x > turn.z + over || x.y > turn.w + over || x.z < 0.0 || x.z > up.w) {
            continue;
        }
        // (the top storey may be higher than the others)
        int k = min(int(floor(x.z / up.x)) - int(up.y), int(up.z) - 1);
        if (k < 0) {
            continue;
        }
        vec4 first = day.room[i * 5 + 3];
        vec3 m = vec3(dot(n.xz, turn.xy), dot(n.xz, vec2(turn.y, -turn.x)), n.y);
        // the street's side of a frame or a door in the outer wall is lit by the street
        float rim = k == int(up.z) - 1 ? over - 0.05 : -0.05;
        if (m.x < -0.5 && x.x < -rim || m.x > 0.5 && x.x > turn.z + rim || m.y < -0.5 && x.y < -rim || m.y > 0.5 && x.y > turn.w + rim) {
            return 0.0;
        }
        int last = int(first[k + 1]);
        for (int r = int(first[k]); r < last; r++) {
            vec4 b = day.room[RL_RECTS + r * 2];
            if (x.x < b.x || x.x > b.y || x.y < b.z || x.y > b.w) {
                continue;
            }
            vec4 has = day.room[RL_RECTS + r * 2 + 1];
            vec3 sum = vec3(0.0);
            float all = 1.0e-4;
            int end = int(has.x) + int(has.y);
            for (int j = int(has.x); j < end; j++) {
                vec4 p = day.room[RL_LIGHTS + j * 2];
                vec4 q = day.room[RL_LIGHTS + j * 2 + 1];
                int way = int(p.w);
                float side = (way & 1) == 0 ? 1.0 : -1.0;
                vec3 into = way < 2 ? vec3(0.0, side, 0.0) : way < 4 ? vec3(side, 0.0, 0.0) : vec3(0.0, 0.0, -side);
                vec3 half_size = way < 2 ? vec3(q.x, 0.0, q.y) : way < 4 ? vec3(0.0, q.x, q.y) : vec3(q.x, q.y, 0.0);
                // the light of a wide opening comes from its near part as much as from its middle
                vec3 v = p.xyz - x;
                v -= clamp(v, -half_size, half_size) * 0.6;
                float d2 = dot(v, v) + 1.0e-4;
                vec3 u = v * inversesqrt(d2);
                float out_of = -dot(u, into);
                float onto = (dot(u, m) + wrap) / (1.0 + wrap);
                if (out_of <= 0.0 || onto <= 0.0) {
                    continue;
                }
                float area = 4.0 * q.x * q.y;
                float share = area * out_of * onto / (3.14159265 * d2 + area);
                if (q.w < 0.0) {
                    share *= RL_GAIN * q.z;
                    sum += share * rl_view(u.z);
                } else {
                    share *= RL_DOOR;
                    sum += share * (day.amb_side.rgb * q.z + day.key.rgb * q.w);
                }
                all += share;
            }
            // however much comes in, it is no more than what is outside
            light = sum / all * (1.0 - exp(-all));
            // what comes back from the floor and the walls, a little of their colour
            float round_it = 0.80 + 0.12 * abs(m.x) + 0.06 * m.y - 0.10 * m.z;
            light += (day.amb_side.rgb * has.z + day.key.rgb * has.w) * vec3(1.06, 1.00, 0.90) * round_it;
            light = (light + rl_base(n)) * used;
            return at.w;
        }
    }
    return 0.0;
}
