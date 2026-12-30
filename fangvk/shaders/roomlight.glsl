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

// Finds the room rect enclosing `pos` (in day.room[0]), hoisted out of the lamp loop to avoid nested loops.
bool rl_bunker_rect(vec3 pos, out vec4 rect, out float storey_h, out float z_pos) {
    rect = vec4(0.0);
    storey_h = 0.0;
    z_pos = 0.0;
    vec4 at = day.room[0];
    if (at.w <= 0.0) {
        return false;
    }
    vec4 turn = day.room[1];
    vec4 up = day.room[2];
    vec3 d = pos - at.xyz;
    vec3 x = vec3(dot(d.xz, turn.xy), dot(d.xz, vec2(turn.y, -turn.x)), d.y);
    if (x.x < -0.5 || x.y < -0.5 || x.x > turn.z + 0.5 || x.y > turn.w + 0.5 || x.z < -0.5 || x.z > up.w + 0.5) {
        return false;
    }
    int k = min(max(int(floor(x.z / up.x)) - int(up.y), 0), int(up.z) - 1);
    vec4 first = day.room[3];
    int last = int(first[k + 1]);
    for (int r = int(first[k]); r < last; r++) {
        vec4 b = day.room[RL_RECTS + r * 2];
        if (x.x >= b.x && x.x <= b.y && x.y >= b.z && x.y <= b.w) {
            rect = b;
            storey_h = up.x;
            z_pos = x.z;
            return true;
        }
    }
    return false;
}

// Gates bunker/underground room lamps by the pre-fetched room rect, preventing bleed through walls.
float rl_bunker_eval(vec3 lamp_pos, vec4 rect, float storey_h, float z_pos) {
    vec4 at = day.room[0];
    vec4 turn = day.room[1];
    vec3 dl = lamp_pos - at.xyz;
    vec3 lx = vec3(dot(dl.xz, turn.xy), dot(dl.xz, vec2(turn.y, -turn.x)), dl.y);
    // Allow small bleed margin (0.55 ru ~ 1.65 m) around open doorways and passages.
    float dx = max(max(rect.x - lx.x, lx.x - rect.y), 0.0);
    float dy = max(max(rect.z - lx.y, lx.y - rect.w), 0.0);
    float dz = abs(lx.z - z_pos);
    if (dz > storey_h * 1.1) {
        return 0.0;
    }
    return 1.0 - smoothstep(0.25, 0.70, max(dx, dy));
}

// The light on a surface at `pos` that looks along `n`; returns how much of it to take (0: not in a room that is known).
// Also computes directional floor sun-patch VPL bounce and analytical window specular (`room_spec`).
float rl_light(vec3 pos, vec3 n, vec3 view, float wrap, float rough, float f0, out vec3 light, out vec3 room_spec) {
    light = vec3(0.0);
    room_spec = vec3(0.0);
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
        vec3 v_loc = vec3(dot(view.xz, turn.xy), dot(view.xz, vec2(turn.y, -turn.x)), view.y);
        vec3 refl_l = reflect(v_loc, m);
        vec3 sun_l = vec3(dot(day.sun.xz, turn.xy), dot(day.sun.xz, vec2(turn.y, -turn.x)), day.sun.y);
        // the street's side of a frame or a door in the outer wall is lit by the street
        float rim = k == int(up.z) - 1 ? over - 0.05 : -0.05;
        if (m.x < -0.5 && x.x < -rim || m.x > 0.5 && x.x > turn.z + rim || m.y < -0.5 && x.y < -rim || m.y > 0.5 && x.y > turn.w + rim) {
            return 0.0;
        }
        float floor_z = float(k + int(up.y)) * up.x;
        float spec_exp = mix(48.0, 4.0, clamp(rough, 0.0, 1.0));
        float nv = max(dot(-v_loc, m), 0.0);
        float fres = f0 + (1.0 - f0) * pow(1.0 - nv, 5.0);
        int last = int(first[k + 1]);
        for (int r = int(first[k]); r < last; r++) {
            vec4 b = day.room[RL_RECTS + r * 2];
            if (x.x < b.x || x.x > b.y || x.y < b.z || x.y > b.w) {
                continue;
            }
            vec4 has = day.room[RL_RECTS + r * 2 + 1];
            vec3 sum = vec3(0.0);
            vec3 vpl_sum = vec3(0.0);
            vec3 sp_sum = vec3(0.0);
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
                float area = 4.0 * q.x * q.y;
                if (q.w < -0.5) {
                    // Window specular highlight on floors, tiles, oil paint, and indoor glass.
                    if (out_of > 0.0 && dot(refl_l, m) > 0.0) {
                        float align = max(dot(refl_l, u), 0.0);
                        vec3 view_col = rl_view(u.z);
                        float lobe = pow(align, spec_exp) * (spec_exp + 2.0) * 0.06;
                        float solid_a = area * out_of / (3.14159265 * d2 + area);
                        sp_sum += view_col * (solid_a * lobe * q.z);
                    }
                    // Sun-patch floor bounce (1-bounce directional indoor VPL).
                    float sun_in = max(-q.w - 1.0, 0.0);
                    if (sun_in > 0.05 && day.sun.y > 0.05 && day.key.w > 0.05) {
                        float dz = max(p.z - floor_z, 0.0);
                        float t_hit = dz / max(sun_l.z, 0.12);
                        vec2 patch_xy = p.xy - sun_l.xy * min(t_hit, 3.5);
                        patch_xy = clamp(patch_xy, b.xz + vec2(0.05), b.yw - vec2(0.05));
                        vec3 patch_p = vec3(patch_xy, floor_z + 0.01);
                        vec3 vp = patch_p - x;
                        float vd2 = dot(vp, vp) + 0.35;
                        vec3 vu = vp * inversesqrt(vd2);
                        float v_onto = max(dot(m, vu), 0.0);
                        float v_emit = max(-vu.z, 0.0);
                        if (v_onto > 0.0 && v_emit > 0.0) {
                            vpl_sum += day.key.rgb * vec3(0.95, 0.86, 0.72) * (area * sun_in * q.z * v_onto * v_emit * 1.4 / vd2);
                        }
                    }
                }
                if (out_of <= 0.0 || onto <= 0.0) {
                    continue;
                }
                float share = area * out_of * onto / (3.14159265 * d2 + area);
                if (q.w < -0.5) {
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
            light += (day.amb_side.rgb * has.z + day.key.rgb * has.w) * vec3(1.06, 1.00, 0.90) * round_it + vpl_sum * day.key.w;
            light = (light + rl_base(n)) * used;
            room_spec = sp_sum * fres * (1.0 - rough * 0.7) * used;
            return at.w;
        }
    }
    return 0.0;
}
