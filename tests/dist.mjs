import fs from 'node:fs';
import path from 'node:path';
import {execFileSync,spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
process.chdir(fileURLToPath(new URL('..',import.meta.url)));
const out=process.argv[2];
assert(process.argv.length===3 && /^[a-zA-Z0-9_-]+$/.test(out) && !fs.existsSync(out),'未使用の出力先を指定してください。例 node tests/dist.mjs dist-next');
const tmp=path.resolve('target/tmp');
fs.mkdirSync(tmp,{recursive:true});
// C++の部品(meshopt)も実行部品を内蔵するよう、全体に同じ指定を渡す。
const env={...process.env,TEMP:tmp,TMP:tmp,RUSTFLAGS:'-Ctarget-feature=+crt-static'};
const messages=execFileSync('cargo',['build','-p','theorenderer','--release','--locked','--offline','--message-format=json-render-diagnostics'],
 {env,windowsHide:true,encoding:'utf8',maxBuffer:32<<20,stdio:['ignore','pipe','inherit']});
const exe='target/release/theorenderer.exe';
const b=fs.readFileSync(exe);
assert(!b.includes('REPLAY_FOLLOW'),'replay feature present');
// PE32+ optional header and import / delay-import descriptors.
const u=i=>b.readUInt32LE(i),h=i=>b.readUInt16LE(i);
const pe=u(60),opt=pe+24;
assert.equal(u(pe),0x4550);
assert.equal(h(opt),0x20b);
assert.equal(h(opt+68),2,'expected Windows GUI subsystem');
function offset(rva){
 for(let i=0;i<h(pe+6);i++){
  const section=opt+h(pe+20)+40*i;
  const delta=rva-u(section+12);
  if(delta>=0&&delta<u(section+16))return u(section+20)+delta;
 }
 throw Error('invalid RVA '+rva);
}
const dlls=[];
for(const [index,size,name] of [[1,20,12],[13,32,4]]){
 const rva=u(opt+112+8*index);
 if(!rva)continue;
 for(let i=offset(rva);u(i+name);i+=size){
  const start=offset(u(i+name));
  const dll=b.toString('ascii',start,b.indexOf(0,start));
  dlls.push(dll);
  assert(!/^(dxcompiler|dxil|vcruntime|msvcp\d)/i.test(dll),dll);
  assert(/^(api|ext)-ms-/i.test(dll)||fs.existsSync(path.join(process.env.SystemRoot,'System32',dll)),dll);
 }
}
console.log('Windows GUI',dlls.join(', '));
const result=spawnSync(exe,['render'],{env,encoding:'utf8',windowsHide:true});
assert.equal(result.status,1);
assert.match(result.stderr,/使い方/);
console.log(result.status,result.stderr);
const manifests=new Map();
for(const line of messages.trim().split(/\r?\n/)){
 const a=JSON.parse(line);
 if(a.reason==='compiler-artifact'&&a.package_id.startsWith('registry+'))manifests.set(a.package_id,path.dirname(a.manifest_path));
}
assert(manifests.size>0);
const stage=fs.mkdtempSync(path.resolve('target/package-'));
// Some workspace crates publish only SPDX metadata. Use the same standard
// license texts from dependencies in this locked build.
function standard(prefix,file,pattern){
 const dir=[...manifests.values()].find(p=>path.basename(p).startsWith(prefix));
 const src=path.join(dir,file);
 assert.match(fs.readFileSync(src,'utf8'),pattern);
 return src;
}
const apache=standard('ahash-','LICENSE-APACHE',/Apache License/);
const boost=standard('error-code-','LICENSE',/Boost Software License/);
// MPL-2.0の部品は、同じ版のソースの入手先も案内する。
const entry=(name,license,id)=>[name,license,id,...(license==='MPL-2.0'?[name.replace(/^(.*)-(\d.*)$/,'https://crates.io/api/v1/crates/$1/$2/download')]:[])].join(' ');
const index=[];
for(const [id,dir] of manifests){
 const name=path.basename(dir);
 const files=fs.readdirSync(dir,{withFileTypes:true}).filter(f=>f.isFile()&&/^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f.name));
 const license=fs.readFileSync(path.join(dir,'Cargo.toml'),'utf8').match(/^license = "(.*)"/m)?.[1];
 index.push(entry(name,license,id));

 const dest=path.join(stage,'licenses',name);
 fs.mkdirSync(dest,{recursive:true});
 if(!files.length){
  if(license==='BSL-1.0')fs.copyFileSync(boost,path.join(dest,'BSL-1.0.txt'));
  else if(license==='MPL-2.0')fs.copyFileSync('tests/licenses/MPL-2.0.txt',path.join(dest,'MPL-2.0.txt'));
  else{
   assert(license?.split(/ OR |\//).includes('Apache-2.0'),name+' '+license);
   fs.copyFileSync(apache,path.join(dest,'Apache-2.0.txt'));
  }
 }
 assert(!name.startsWith('epaint_default_fonts-'));
 for(const f of files)fs.copyFileSync(path.join(dir,f.name),path.join(dest,f.name));
}
fs.writeFileSync(path.join(stage,'licenses','index.txt'),index.sort().join('\n'));
fs.copyFileSync(exe,path.join(stage,'theorenderer.exe'));
// 手書きの式を変換する道具。DXC 1.9から検証も中で行うので、条件の違う dxil.dll は入れない。
const dxc=path.join(stage,'dxc/bin/x64');
fs.mkdirSync(dxc,{recursive:true});
for(const f of ['dxc.exe','dxcompiler.dll'])fs.copyFileSync('target/dxc/bin/x64/'+f,path.join(dxc,f));
const notices=path.join(stage,'licenses','DirectXShaderCompiler');
fs.mkdirSync(notices);
for(const f of ['LICENSE-LLVM.txt','LICENCE-MIT.txt'])fs.copyFileSync('target/dxc/'+f,path.join(notices,f));
fs.copyFileSync('tests/licenses/DXC-ThirdPartyNotices.txt',path.join(notices,'ThirdPartyNotices.txt'));
const sample=path.join(tmp,'dist-sample');
fs.writeFileSync(sample+'.hlsl','RWTexture2D<float4> o:register(u0);[numthreads(1,1,1)]void main(uint3 p:SV_DispatchThreadID){o[p.xy]=1;}');
execFileSync(path.join(dxc,'dxc.exe'),['-T','cs_6_0','-WX',sample+'.hlsl','-Fo',sample+'.dxil'],{env,windowsHide:true,stdio:'inherit'});
assert.equal(fs.readFileSync(sample+'.dxil').toString('ascii',0,4),'DXBC');
assert(fs.readFileSync(sample+'.dxil').subarray(4,20).some(x=>x),'DXILの署名なし');
fs.renameSync(stage,out);
console.log(out,index.length);
