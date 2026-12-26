cbuffer Frame : register(b0) {
 float4x4 vp, light, inverseVP;
 float4 eye, sun, power, ambient, horizon, zenith;
};
#ifdef __spirv__
[[vk::binding(1,0)]]
#endif
Texture2D<float> depthMap : register(t0);

#ifdef __spirv__
[[vk::binding(2,0)]]
#endif
Texture2D<float4> paint : register(t1);

struct Input {
 float3 p:LOC0; float3 n:LOC1; float2 uv:LOC2;
 float4 x:LOC3; float4 y:LOC4; float4 z:LOC5; float4 w:LOC6;
 float4 a:LOC7; float4 b:LOC8; float4 c:LOC9;
 float4 color:LOC10; float4 surface:LOC11;
};
struct Pixel {
 float4 pos:SV_Position; float3 world:TEXCOORD0; float3 normal:TEXCOORD1;
 float2 uv:TEXCOORD2; float4 color:TEXCOORD3; float4 surface:TEXCOORD4;
};
float3 world(Input i) {return i.x.xyz*i.p.x+i.y.xyz*i.p.y+i.z.xyz*i.p.z+i.w.xyz;}
float4 shadow(Input i):SV_Position {return mul(light,float4(world(i),1));}
Pixel vs(Input i){
 Pixel o;
 o.world=world(i);
 o.pos=mul(vp,float4(o.world,1));
 o.normal=i.a.xyz*i.n.x+i.b.xyz*i.n.y+i.c.xyz*i.n.z;
 o.uv=i.uv; o.color=i.color; o.surface=i.surface;
 return o;
}
float4 ps(Pixel i,bool face:SV_IsFrontFace):SV_Target {
 uint width,height; paint.GetDimensions(width,height);
 float4 base=i.color*paint.Load(int3(frac(i.uv)*float2(width,height),0));
 clip(base.a-i.surface.w);
 float3 n=normalize(i.normal)*(face?1:-1);
 float3 v=normalize(eye.xyz-i.world), h=normalize(v+sun.xyz);
 float nl=saturate(dot(n,sun.xyz)),nv=max(.001,saturate(dot(n,v))),nh=saturate(dot(n,h));
 float4 l=mul(light,float4(i.world,1));
 float2 uv=l.xy*float2(.5,-.5)+.5;
 float s=1;
 if(sun.w>0 && all(uv>0) && all(uv<1)){
 s=0;
 [unroll]for(int x=-1;x<=1;x++)[unroll]for(int y=-1;y<=1;y++)
 {
 float2 tap=floor(uv*2048)+float2(x,y);
 float2 d=abs(tap+.5-uv*2048);
 float2 weight=lerp(.75-d*d,.5*(1.5-d)*(1.5-d),step(.5,d));
 s+=weight.x*weight.y*step(l.z-.00025/max(nl,.15),depthMap.Load(int3(clamp(tap,0,2047),0)));
 }
 }
 // Cook-Torrance (GGX / Smith / Schlick)
 float r=clamp(i.surface.x,.09,1),m=i.surface.y,a2=r*r*r*r;
 float q=nh*nh*(a2-1)+1,k=(r+1)*(r+1)/8;
 float3 f0=lerp(.04,base.rgb,m);
 float3 f=f0+(1-f0)*pow(1-saturate(dot(v,h)),5);
 float3 spec=f*a2/(4*q*q*(nv*(1-k)+k)*(nl*(1-k)+k));
 float3 rgb=base.rgb*(ambient.rgb*(.82+.18*n.y)+i.surface.z)
 +power.rgb*nl*s*((1-f)*(1-m)*base.rgb+spec)/3.14159265;
 return float4(lerp(horizon.rgb,rgb,exp(-ambient.w*distance(eye.xyz,i.world))),base.a);
}
struct Sky {float4 p:SV_Position;float3 dir:TEXCOORD0;};
Sky sky(uint id:SV_VertexID){
 Sky o;
 o.p=float4(id==1?3:-1,id==2?3:-1,1,1);
 float4 farPoint=mul(inverseVP,o.p);
 o.dir=farPoint.xyz-eye.xyz*farPoint.w;
 return o;
}
float4 background(Sky i):SV_Target{
 return float4(lerp(horizon.rgb,zenith.rgb,smoothstep(-.05,.36,normalize(i.dir).y)),1);
}
