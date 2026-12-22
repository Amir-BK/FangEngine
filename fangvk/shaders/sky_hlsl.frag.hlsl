// The HLSL port of sky.frag, used instead of it with FANG_VK_HLSL=1: keep the two in step. The view ray's elevation picks a
// colour from the horizon (the fog colour, which the distant scenery fades into) up to the zenith colour, plus a soft glow
// towards the light.
struct Sky {
    float4 top;         // rgb
    float4 horizon;     // rgb
    float4 fwd_tan_x;   // xyz: camera forward, w: tan(fov_x / 2)
    float4 right_tan_y; // xyz: camera right, w: tan(fov_y / 2)
    float4 up;          // xyz: camera up
    float4 light;       // xyz: unit vector towards the light, w: glow strength
};
[[vk::push_constant]] ConstantBuffer<Sky> pc; // a plain global of a struct type would silently become a uniform buffer

float4 main([[vk::location(0)]] float2 ndc : TEXCOORD0) : SV_Target0 {
    float3 ray = pc.fwd_tan_x.xyz + (ndc.x * pc.fwd_tan_x.w) * pc.right_tan_y.xyz - (ndc.y * pc.right_tan_y.w) * pc.up.xyz;
    ray = normalize(ray);
    float t = clamp(ray.y / 0.55, 0.0, 1.0);
    t = t * (2.0 - t); // eases out: no visible edge at the horizon
    float3 col = lerp(pc.horizon.rgb, pc.top.rgb, t);
    float g = pow(max(dot(ray, pc.light.xyz), 0.0), 40.0) * smoothstep(-0.05, 0.12, ray.y);
    col += float3(1.0, 0.93, 0.78) * (pc.light.w * g);
    return float4(min(col, float3(1.0, 1.0, 1.0)), 1.0);
}
