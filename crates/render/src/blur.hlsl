float4 paint(float2 uv) {
    float4 sum = 0;
    float total = 0;
    float2 stepUV = max(x,1.0)/float2(width,height);
    for (int j=-3; j<=3; ++j)
        for (int i=-3; i<=3; ++i) {
            float4 c = imageAt(uv + float2(i,j)*stepUV);
            float weight = exp(-(i*i+j*j)/4.0);
            sum += float4(c.rgb*c.a, c.a)*weight;
            total += weight;
        }
    return float4(sum.rgb/max(sum.a,0.0001), sum.a/total);
}
