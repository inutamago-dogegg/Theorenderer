cbuffer Params : register(b0) { uint opacity; uint mode; uint stride; uint origin; float2 offset; float2 scale; }
Texture2D<uint4> source : register(t0);
RWStructuredBuffer<uint> outputPixels : register(u0);

// sRGB 上の source-over。透明な縁の色を保つため最後にだけ丸める。
[numthreads(8,8,1)]
void blend(uint3 id : SV_DispatchThreadID) {
    uint w, h;
    source.GetDimensions(w, h);
    id.xy += uint2(origin & 65535, origin >> 16);
    if (id.x >= w || id.y >= h) return;
    uint i = id.y * stride + id.x;
    if (mode == 3) { outputPixels[i] = 0; return; }
    if (mode == 1) { outputPixels[i] = 0xffffffff; return; }
    if (mode == 2) {
        uint c = outputPixels[i];
        uint3 v = ((uint3(c,c>>8,c>>16)&255)*(c>>24)+127)/255;
        outputPixels[i] = (c&0xff000000) | v.r | (v.g<<8) | (v.b<<16);
        return;
    }
    if (any(scale == 0)) return;
    float2 center = float2(w,h)*0.5;
    float2 uv = (float2(id.xy)+0.5-center-offset)/scale+center;
    if (any(uv < 0) || any(uv >= float2(w,h))) return;
    uint4 src = source.Load(int3(uv, 0));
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
