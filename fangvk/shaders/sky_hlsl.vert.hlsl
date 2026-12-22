// The HLSL port of sky.vert, used instead of it with FANG_VK_HLSL=1. One triangle that covers the screen; ndc is the position
// in Vulkan's normalized device coordinates (y down: nothing is flipped here or by the compiler).
struct VsOut {
    [[vk::location(0)]] float2 ndc : TEXCOORD0;
    float4 pos : SV_Position;
};

VsOut main(uint id : SV_VertexID) {
    float2 p = float2(float((id << 1) & 2), float(id & 2));
    VsOut o;
    o.ndc = p * 2.0 - 1.0;
    o.pos = float4(o.ndc, 0.0, 1.0);
    return o;
}
