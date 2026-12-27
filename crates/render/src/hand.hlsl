cbuffer Params : register(b0) { uint width; uint height; float x; float seconds; }
Texture2D<uint4> inputs : register(t0);
RWStructuredBuffer<uint> pixels : register(u0);
int2 location(float2 uv) {
    return clamp(int2(uv * float2(width,height)), int2(0,0), int2(width,height)-1);
}
float4 imageAt(float2 uv) { return inputs.Load(int3(location(uv),0))/255.0; }
float4 behind(float2 uv) { return inputs.Load(int3(location(uv)+int2(0,height),0))/255.0; }
float depthAt(float2 uv) {
    uint4 b = inputs.Load(int3(location(uv)+int2(0,2*height),0));
    return asfloat(b.x | (b.y<<8) | (b.z<<16) | (b.w<<24));
}
float4 paint(float2 uv);
[numthreads(8,8,1)]
void hand(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= width || tid.y >= height) return;
    float2 uv = (float2(tid.xy)+0.5)/float2(width,height);
    uint4 c = uint4(saturate(paint(uv))*255.0+0.5);
    pixels[tid.y*width+tid.x] = c.x | (c.y<<8) | (c.z<<16) | (c.w<<24);
}
#line 1 "paint.hlsl"
