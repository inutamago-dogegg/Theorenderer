float3 tint(float3 color, float depth) {
    return lerp(color, float3(0.6,0.89,1.0), 0.18+0.28*saturate(depth));
}
float4 paint(float2 uv) {
    float mask = imageAt(uv).a;
    if (mask == 0) return behind(uv);
    float2 pos = uv + float2(x+4*sin(uv.y*36+seconds),3)/float2(width,height);
    return lerp(behind(uv),float4(tint(behind(pos).rgb,depthAt(uv)),1),mask);
}
