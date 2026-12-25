float4 vs(uint id : SV_VertexID) : SV_Position {
    return float4(id == 1 ? 3 : -1, id == 2 ? 3 : -1, 0, 1);
}
float4 ps(float4 pos : SV_Position) : SV_Target {
    uint x = uint(pos.x), y = uint(pos.y);
    if (y > 0 && x % 3 == 0) return float4(0, 0, 0, 0);
    if (y > 0 && x % 3 == 1) return float4(0, 0, 0, 128.0 / 255.0);
    return float4(x + 17, y, y * 3, 255) / 255.0;
}
cbuffer Params : register(b0) { uint addend; }
Texture2D<float4> image : register(t0);
RWStructuredBuffer<uint> result : register(u0);
[numthreads(1,1,1)]
void cs(uint3 id : SV_DispatchThreadID) {
    result[id.x] += addend + uint(round(image.Load(int3(id.xy, 0)).r * 255));
}
