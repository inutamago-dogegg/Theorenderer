
struct Lamp {float4 dir,pos,power,params;};
cbuffer Frame : register(b0) {
 float4x4 vp,inverseVP;
 float4 eye,ambient,horizon,zenith,settings;
 Lamp lamps[32];
 float4x4 maps[65];
 float4 bias[65];
 float4x4 frameInverse; float4 dark,bright,environment;
};
#ifdef __spirv__
#define B(n) [[vk::binding(n,0)]]
#else
#define B(n)
#endif
B(1) Texture2D<float4> panorama : register(t0);
B(2) Texture2DArray<float> depthMap : register(t1);
B(3) Texture2D<float4> paint : register(t2);
B(4) Texture2D<float4> normals : register(t3);
B(5) Texture2D<float4> material : register(t4);
B(6) Texture2D<float4> emission : register(t5);
B(7) Texture2D<float4> occlusion : register(t6);
#ifdef __spirv__
B(8) SamplerState linearWrap : register(s0);
B(9) SamplerComparisonState compareDepth : register(s1);
#else
// wgpu-hal 30 の DX12 は t0〜t6 の後に、この組のサンプラー番号を渡す。
// 画面や別視点が先に作られると、番号は 0, 1 とは限らない。
StructuredBuffer<uint> samplerIndices : register(t7);
SamplerState filters[2048] : register(s0);
SamplerComparisonState comparisons[2048] : register(s2048);
#define linearWrap filters[samplerIndices[0]]
#define compareDepth comparisons[samplerIndices[1]]
#endif
struct Input {
 float3 p:LOC0; float3 n:LOC1; float2 uv:LOC2;
 float4 x:LOC3; float4 y:LOC4; float4 z:LOC5; float4 w:LOC6;
 float4 a:LOC7; float4 b:LOC8; float4 c:LOC9;
 float4 color:LOC10; float4 surface:LOC11; float4 repeatUV:LOC12; float4 glow:LOC13;
};
struct Pixel {
 float4 pos:SV_Position; float3 world:TEXCOORD0; float3 normal:TEXCOORD1;
 float2 uv:TEXCOORD2; float4 color:TEXCOORD3; float4 surface:TEXCOORD4; float4 glow:TEXCOORD5;
};
float3 world(Input i) {return i.x.xyz*i.p.x+i.y.xyz*i.p.y+i.z.xyz*i.p.z+i.w.xyz;}
float4 shadow(Input i):SV_Position {return mul(vp,float4(world(i),1));}
Pixel vs(Input i){
 Pixel o;
 o.world=world(i);
 o.pos=mul(vp,float4(o.world,1));
 o.normal=i.a.xyz*i.n.x+i.b.xyz*i.n.y+i.c.xyz*i.n.z;
 o.uv=i.uv*i.repeatUV.xy+i.repeatUV.zw; o.glow=i.glow; o.color=i.color; o.surface=i.surface;
 return o;
}

float3 skyColor(float y){float t=smoothstep(-.05,.36,y); if(settings.z>0)return pow(lerp(pow(horizon.rgb,1./2.2),pow(zenith.rgb,1./2.2),t),2.2); return lerp(horizon.rgb,zenith.rgb,t);}
float3 skyLevel(float2 uv,uint level){
 uint w,h,count;
 panorama.GetDimensions(level,w,h,count);
 float2 p=uv*float2(w,h)-.5;
 int2 a=int2(floor(p));
 int x=(a.x+int(w))%int(w), xx=(x+1)%int(w);
 int y=max(0,a.y), yy=min(int(h)-1,a.y+1);
 float2 f=frac(p);
 return lerp(lerp(panorama.Load(int3(x,y,level)).rgb,panorama.Load(int3(xx,y,level)).rgb,f.x),
             lerp(panorama.Load(int3(x,yy,level)).rgb,panorama.Load(int3(xx,yy,level)).rgb,f.x),f.y);
}
float3 skyImage(float3 d,float lod){
 float longitude=abs(d.x)+abs(d.z)>0 ? atan2(d.x,-d.z)/6.2831853 : 0;
 float2 uv=float2(frac(.5+longitude+environment.y),saturate(acos(clamp(d.y,-1.,1.))/3.14159265));
 uint level=(uint)lod;
 float3 c=skyLevel(uv,level);
 if(frac(lod)>0)c=lerp(c,skyLevel(uv,level+1),frac(lod));
 return c*environment.z;
}
float3 display(float3 c){
 float3 t=max(0,c-.65);
 return settings.y>0 ? min(c,.65)+.35*t/(.35+t) : c;
}
float visibility(int layer,float3 p,float3 n,float nl,float radius,out float edge){
 float2 scale=bias[layer].xy;
 float4 l=mul(maps[layer],float4(p+n*scale.x*(1.2+radius)*(1-nl),1));
 float3 ndc=l.xyz/l.w;
 edge=smoothstep(.86,.99,max(abs(ndc.x),abs(ndc.y)));
 if(l.w<=0 || any(abs(ndc.xy)>1) || ndc.z<0 || ndc.z>1)return 1;
 float2 uv=ndc.xy*float2(.5,-.5)+.5;
 float z=ndc.z-scale.y*(.45+1-nl);
 // 連続した重みで影の地図の画素境界をまたぐ。
 float sum=0;
 [unroll]for(int x=-1;x<=1;x++)[unroll]for(int y=-1;y<=1;y++){
 float weight=(x==0?2:1)*(y==0?2:1);
 sum+=weight*depthMap.SampleCmpLevelZero(compareDepth,float3(uv+float2(x,y)*radius*.85/2048,layer),z);
 }
 return sum/16;
}
// カメラ深度から近傍を復元し、接平面より上にある近い面だけを数える。
float contact(float3 p,float3 n){

 float occ=0;
 float3 tangent=normalize(cross(n,abs(n.y)<.9?float3(0,1,0):float3(1,0,0)));
 float3 bitangent=cross(n,tangent);
 [unroll]for(int j=0;j<8;j++){
 float angle=j*2.39996;
 float3 samplePos=p+(.04+.024*j)*(n*.48+tangent*cos(angle)+bitangent*sin(angle));
 float4 q=mul(vp,float4(samplePos,1));
 float2 tap=q.xy/q.w*float2(.5,-.5)+.5;
 if(all(tap>0)&&all(tap<1)){
 float4 front=mul(vp,float4(samplePos+normalize(eye.xyz-p)*.36,1));
 float nearVisible=depthMap.SampleCmpLevelZero(compareDepth,float3(tap,0),front.z/front.w);
 float visible=depthMap.SampleCmpLevelZero(compareDepth,float3(tap,0),q.z/q.w);
 occ+=saturate(nearVisible-visible);
 }
 }
 return 1-occ*.06;
}
float3 throughFrame(float3 world,float3 rgb){
 if(bright.w==0)return rgb;
 float3 origin=mul(frameInverse,float4(eye.xyz,1)).xyz;
 float3 dest=mul(frameInverse,float4(world,1)).xyz;
 if(origin.z*dest.z>=0)return rgb;
 float2 hit=lerp(origin.xy,dest.xy,origin.z/(origin.z-dest.z));
 if(any(abs(hit)>float2(3.115,3.37)))return rgb;
 float lum=dot(pow(saturate(rgb),1./2.2),float3(.28,.6,.12));
 return pow(lerp(pow(dark.rgb,1./2.2),pow(bright.rgb,1./2.2),lum),2.2);
}
float4 ps(Pixel i,bool face:SV_IsFrontFace):SV_Target {
 float4 base=i.color*paint.Sample(linearWrap,i.uv);
 float3 orm=material.Sample(linearWrap,i.uv).rgb;
 float ao=occlusion.Sample(linearWrap,i.uv).r;
 float3 glow=emission.Sample(linearWrap,i.uv).rgb*i.glow.xyz;
 float3 bump=normals.Sample(linearWrap,i.uv).xyz*2-1;
 float3 dx=ddx(i.world),dy=ddy(i.world);
 float2 u=ddx(i.uv),w=ddy(i.uv);
 float3 n=i.glow.w>0?normalize(cross(dy,dx)):normalize(i.normal)*(face?1:-1);
 float3 a=cross(dy,n),b=cross(n,dx);
 float3 t=a*u.x+b*w.x,bt=a*u.y+b*w.y;
 float scale=rsqrt(max(1e-20,max(dot(t,t),dot(bt,bt))));
 n=normalize(n*bump.z+(t*bump.x+bt*bump.y)*scale);
 clip(base.a-i.surface.w);
 float3 v=normalize(eye.xyz-i.world);
 float nv=max(.001,saturate(dot(n,v)));
 float r=clamp(i.surface.x*orm.g,.09,1),m=saturate(i.surface.y*orm.b),a2=r*r*r*r;
 float3 f0=lerp(.04,base.rgb,m);
 float3 env=lerp(skyColor(reflect(-v,n).y),ambient.rgb,r*r);
 float3 indirect=ambient.rgb;
 if(environment.x>0){
   env=skyImage(reflect(-v,n),r*r*environment.w);
   indirect=lerp(skyImage(n,max(0.,environment.w-2.)),skyImage(n,environment.w),.25);
 }
 if(settings.z==0)ao*=contact(i.world,n);
 float shade=1;
 float3 rgb=glow+ao*(base.rgb*(1-m)*indirect*(.82+.18*n.y)
 +env*(f0+(1-f0)*pow(1-nv,5))*(1-r*.85));
 [loop]for(int j=0;j<(int)settings.x;j++){
 Lamp light=lamps[j];
 float3 d=light.pos.xyz-i.world;
 float dist=max(.001,length(d));
 float3 l=light.dir.xyz;
 float att=1;
 if(light.dir.w>0){
 l=d/dist;
 att=pow(saturate(1-dist*dist/(light.pos.w*light.pos.w)),2)/(1+dist*dist);
 if(light.dir.w==2)att*=smoothstep(light.params.x,light.params.y,dot(l,light.dir.xyz));
 }
 float nl=saturate(dot(n,l));
 if(settings.z>0 && abs(n.x)>.9999)nl=saturate(dot(n*float3(-1,1,1),l));
 if(att*nl<=0)continue;
 float s=1;
 int layer=(int)light.power.w;
 if(layer>=0){
 if(light.dir.w==1){
 float3 q=abs(l);
 layer+=q.x>=max(q.y,q.z)?(l.x<0?0:1):q.y>=q.z?(l.y<0?2:3):(l.z<0?4:5);
 }
 float edge;
 s=visibility(layer,i.world,n,nl,light.params.z,edge);
 if(light.dir.w==0 && edge>0){
 float unused;
 s=lerp(s,visibility(layer+1,i.world,n,nl,light.params.z,unused),edge);
 }
 }
 if(light.dir.w==0)shade*=s;
 float3 h=normalize(v+l);
 float nh=saturate(dot(n,h));
 float q=nh*nh*(a2-1)+1,k=(r+1)*(r+1)/8;
 float3 f=f0+(1-f0)*pow(1-saturate(dot(v,h)),5);
 float3 spec=f*a2/(4*q*q*(nv*(1-k)+k)*(nl*(1-k)+k));
 rgb+=light.power.rgb*att*nl*s*((1-f)*(1-m)*base.rgb+spec)/3.14159265;
 }
 float distanceToEye=distance(eye.xyz,i.world);
 if(settings.z>0){
 float haze=1-exp(-ambient.w*max(0,distanceToEye-17));
 rgb=lerp(rgb,float3(.56,.79,.94),haze*.83);
 }else rgb=lerp(horizon.rgb,rgb,exp(-ambient.w*distanceToEye));
 if(i.surface.z<0)rgb=base.rgb*lerp(1,float3(2.8,.32,.8),smoothstep(16,82,distanceToEye))*(.49+.51*shade);
 rgb=throughFrame(i.world,display(rgb));
 if(settings.z>0){float4 projected=mul(vp,float4(i.world,1));float2 uv=projected.xy/projected.w*float2(.867,.488);rgb*=pow(saturate(1-.23*dot(uv,uv)),2.2);}
 return float4(rgb,base.a);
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
 float3 dir=normalize(i.dir);
 float3 rgb=throughFrame(eye.xyz+dir*10000,display(environment.x>0?skyImage(dir,0):skyColor(dir.y)));
 if(settings.z>0){float4 q=mul(vp,float4(dir,0));float2 uv=q.xy/max(.0001,q.w)*float2(.867,.488);rgb*=pow(saturate(1-.23*dot(uv,uv)),2.2);}
 return float4(rgb,1);
}
