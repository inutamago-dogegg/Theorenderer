cbuffer Params : register(b0) { uint opacity; }
Texture2D<uint4> source : register(t0);
RWStructuredBuffer<uint> outputPixels : register(u0);

// sRGB 上の source-over。透明な縁の色を保つため最後にだけ丸める。
[numthreads(8,8,1)]
void blend(uint3 id : SV_DispatchThreadID) {
    uint w, h;
    source.GetDimensions(w, h);
    if (id.x >= w || id.y >= h) return;
    uint i = id.y * w + id.x;
    uint4 src = source.Load(int3(id.xy, 0));
    uint a = src.a * opacity;
    if (a == 0) return;
    uint dst = outputPixels[i];
    uint3 rgb = uint3(dst, dst >> 8, dst >> 16) & 255;
    uint back = (dst >> 24) * (65025 - a);
    uint total = a * 255 + back;
    uint alpha = (total + 32512) / 65025;
    uint3 color = (src.rgb * (a * 255) + rgb * back + total / 2) / total;
    outputPixels[i] = alpha == 0 ? 0 : color.r | (color.g << 8) | (color.b << 16) | (alpha << 24);
}
