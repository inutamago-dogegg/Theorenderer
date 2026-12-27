float4 paint(float2 uv) {
    float4 sum = 0;
    float2 stepUV = max(x,1.0)/float2(width,height);
    for (int j=-2; j<=2; ++j)
        for (int i=-2; i<=2; ++i)
            sum += imageAt(uv + float2(i,j)*stepUV);
    return sum/25.0;
}
