struct Params { w:u32,h:u32,stride:u32,kind:u32,strength:f32,time:f32,masked:u32,spread:f32,origin:vec2u,end:vec2u,grade:vec4f,temperature:f32 }
@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(1) var<storage,read> src:array<u32>;
@group(0) @binding(2) var<storage,read_write> dst:array<u32>;
@group(0) @binding(3) var<storage,read> coverage:array<u32>;
@group(0) @binding(4) var<storage,read> aperture:array<u32>;
fn indexAt(q:vec2i)->u32 {
 let pos=vec2u(clamp(q,vec2i(0),vec2i(i32(p.w)-1,i32(p.h)-1)));
 return pos.y*p.stride+pos.x;
}
fn pixel(q:vec2i)->vec4f{return unpack4x8unorm(src[indexAt(q)]);}
fn maskAt(q:vec2i)->f32{
 if p.masked!=1u{return 1.;}
 return pow(unpack4x8unorm(coverage[indexAt(q)]).r,2.2);
}
fn lum(c:vec3f)->f32{return dot(c,vec3f(.28,.6,.12));}
fn toLinear(c:vec3f)->vec3f{return select(pow((c+.055)/1.055,vec3f(2.4)),c/12.92,c<=vec3f(.04045));}
fn encode(c:vec3f)->vec3f{return select(1.055*pow(c,vec3f(1./2.4))-.055,12.92*c,c<=vec3f(.0031308));}
fn noise(q:vec2f)->f32{return fract(sin(dot(q,vec2f(12.9898,78.233)))*43758.5453);}
// 集め終えた色。物の形で切る時は、形の面と別の口から読む。
fn gathered(q:vec2i)->vec4f{
 if p.masked==1u{return unpack4x8unorm(aperture[indexAt(q)]);}
 return unpack4x8unorm(coverage[indexAt(q)]);
}
// 光のにじみとぼかしの広がり。横と縦に分けて集め、端で滑らかに0になる重みを使う。
fn gather(q:vec2i)->vec4f{
 let n=clamp(ceil(p.spread),1.,64.);
 let axis=select(vec2f(1,0),vec2f(0,1),p.kind==42u)*p.spread/n;
 var sum=vec4f(0);var total=0.;
 for(var j=-n;j<=n;j+=1.){
 let pos=q+vec2i(round(axis*j));
 let s=pixel(pos);var v=vec4f(toLinear(s.rgb)*s.a,s.a);
 if p.kind!=42u{
 let rgb=toLinear(s.rgb);
 let gain=select(1.,smoothstep(.52,.94,dot(rgb,vec3f(.2126,.7152,.0722))),p.kind==40u);
 v=vec4f(rgb*gain,1.)*maskAt(pos)*s.a;
 }
 let r=j/(n+1.);let weight=(1.-r*r)*(1.-r*r);
 sum+=v*weight;total+=weight;
 }
 // 薄い所でも色が濁らないよう、色と濃さを分けて残す。
 return vec4f(encode(sum.rgb/max(sum.a,.00001)),sum.a/total);
}
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) local:vec3u){
 let gid=local+vec3u(p.origin,0u);
 if any(gid.xy>=p.end){return;}
 let q=vec2i(gid.xy);
 if p.kind>=40u{dst[indexAt(q)]=pack4x8unorm(gather(q));return;}
 var window=1.;
 if p.masked==2u{
   window=unpack4x8unorm(aperture[indexAt(q)]).a;
   if window==0.{dst[indexAt(q)]=src[indexAt(q)];return;}
 }
 let uv=vec2f(q)/vec2f(f32(p.w),f32(p.h));
 let t=p.time;
 let v=pixel(q);
 let c=v.rgb;
 let l=lum(c);
 var b=c;
 var amount=p.strength*maskAt(q);var alpha=v.a;
 let dx=vec2i(2,0);
 let dy=vec2i(0,2);
 let grad=vec2f(lum(pixel(q+dx).rgb)-lum(pixel(q-dx).rgb),lum(pixel(q+dy).rgb)-lum(pixel(q-dy).rgb));
 let edge=smoothstep(.02,.35,length(grad));
 switch p.kind {
 case 30u:{
   if v.a==0. {dst[indexAt(q)]=src[indexAt(q)];return;}
   let axis=vec3f(.577350269);
   let angle=radians(p.grade.z);
   let base=vec3f((c.r+c.g+c.b)/3.);
   let rotated=base+(c-base)*cos(angle)+cross(axis,c)*sin(angle);
   let vivid=mix(vec3f(lum(rotated)),rotated,1.+p.grade.w*.01);
   let toned=(vivid-.5)*(1.+p.grade.y*.01)+.5+p.grade.x*.01;
   b=toned+vec3f(1.,0.,-1.)*(p.temperature*.003);
 }
 case 1u:{b=c*select(select(.72,.87,l>.1),1.14,l>.58);}
 case 2u:{b=mix(c,vec3f(.65,.87,1),edge);}
 case 3u:{b=c/max(.15,max(c.r,max(c.g,c.b)))*.86;}
 case 4u:{b=vec3f(l);}
 case 5u:{b=c*select(.52,1.,fract((uv.y+.15*uv.x)*25.)>.5);}
 case 6u:{
 let shift=vec2i(i32((noise(floor(vec2f(uv.y*54.,t*14.)))-.5)*32.),0);
 b=vec3f(pixel(q+shift).r,c.g,pixel(q-shift).b);
 }
 case 7u:{
 let k=(1.-cos(6.283185*t))*.5;
 let a=(uv-.5)/mix(vec2f(1),vec2f(1.35,.64),k)+.5;
 b=pixel(vec2i((a+vec2f(.03*k*sin(uv.y*20.),0))*vec2f(f32(p.w),f32(p.h)))).rgb;
 }
 case 8u:{let old=unpack4x8unorm(coverage[gid.y*p.w+gid.x]);b=old.rgb;
 let weight=old.a*p.strength;
 alpha=v.a+weight*(1.-v.a);
 amount=weight/max(alpha,.00001);}
 case 9u:{b=mix(c,pixel(vec2i(q.x+i32(6.*sin(t*4.+uv.y*170.)),i32(p.h)-1-q.y)).rgb,.72);}
 case 10u:{
 var occlusion=0.;
 for(var j=0;j<20;j++){let a=f32(j)*2.4;occlusion+=max(0.,l-lum(pixel(q+vec2i(vec2f(cos(a),sin(a))*sqrt(f32(j))*3.)).rgb));}
 b=c*(1.-occlusion*.05);
 }
 case 11u:{b=mix(c,pixel(vec2i(q.x,i32(p.h)-1-q.y)+vec2i(grad*24.)).rgb,.82);}
 case 12u:{let r=uv*2.-1.;let n=vec3f(r,sqrt(max(0.,1.-dot(r,r))));let ray=reflect(vec3f(0,0,-1),n);b=pixel(vec2i((ray.xy*.5+.5)*vec2f(f32(p.w),f32(p.h)))).rgb;}
 case 13u:{b=c+edge*vec3f(1,.49,.1);}
 case 14u:{b=round(c*4.)*.25;}
 case 15u,28u:{b=mix(vec3f(.04,.09,.24),vec3f(1,.61,.24),l);}
 case 27u:{
 let shift=vec2i(round(vec2f(9.*sin(f32(q.y)*.17+t*3.+.8),3.*cos(f32(q.x)*.09+t*2.))));
 let s=pixel(q+shift);
 alpha=mix(v.a,s.a,amount);
 b=mix(c*v.a,s.rgb*s.a,amount)/max(alpha,.00001);
 amount=1.;
 }
 case 16u:{b=c*select(1.,.46,q.y%4==0);}
 case 17u:{b=(.5+.5*cos(6.283185*(vec3f(0,.33,.67)+uv.x+uv.y+t)))*(.4+l);}
 case 18u:{b=c*(1.+.42*sin(6.283185*t+2.*uv.y));}
 case 19u:{b=1.-c;}
 case 20u:{b=pixel(q/9*9+4).rgb;}
 case 21u:{
 let glow=gathered(q);let halo=toLinear(glow.rgb)*glow.a*p.strength;
 let gain=max(halo.x,max(halo.y,halo.z));
 if gain>0. {
 alpha=v.a+(1.-v.a)*gain;
 let lit=(toLinear(c)*v.a+halo)/max(alpha,.00001);
 b=encode(lit/max(1.,max(lit.x,max(lit.y,lit.z))));
 amount=1.;
 }
 }
 case 24u,26u:{
 var sum=vec3f(0);var opacity=0.;
 if p.kind==24u{
 let s=gathered(q);
 sum=toLinear(s.rgb)*s.a;opacity=s.a;
 }else{
 var total=0.;
 for(var j=-3;j<=3;j++){for(var k=-3;k<=3;k++){
 let s=pixel(q+vec2i(j,k));
 let weight=exp(-.18*f32(j*j+k*k));
 sum+=toLinear(s.rgb)*weight*s.a;opacity+=weight*s.a;total+=weight;
 }}
 sum/=total;opacity/=total;
 }
 if p.masked!=1u{
 let a=mix(v.a,opacity,amount);
 if a>0.{
 b=encode(mix(toLinear(c)*v.a,sum,amount)/a);
 alpha=a;amount=1.;
 }
 }else if opacity>0.{b=encode(sum/opacity);}
 }
 case 22u:{b=c*vec3f(1.14,.79,.69)+vec3f(.09,.01,.07);}
 case 23u:{b=vec3f(.035,.15,.32)+l*vec3f(.78,.85,.68);}
 case 25u:{b=c+(noise(vec2f(q)+floor(t*24.))-.5)*.16;}
 default:{}
 }
 var rgb=mix(c,clamp(b,vec3f(0),vec3f(1)),amount);
 if window<1.{
 let opacity=mix(v.a,alpha,window);
 rgb=mix(c*v.a,rgb*alpha,window)/max(opacity,.00001);
 alpha=opacity;
 }
 dst[indexAt(q)]=pack4x8unorm(vec4f(rgb,alpha));
}
