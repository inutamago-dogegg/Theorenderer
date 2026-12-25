import fs from 'node:fs';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
import assert from 'node:assert/strict';
process.chdir(fileURLToPath(new URL('..',import.meta.url)));
const dir='crates/render/shaders', manifest=dir+'/sha256.json';
const update=process.argv.includes('--update');
const exe='target/dxc/bin/x64/dxc.exe';
const compile=process.platform==='win32' && fs.existsSync(exe);
if(!compile){
 console.warn('SKIP: Microsoft DXC がないため再変換は未検証。保存済みファイルの SHA-256 のみ照合します。');
 assert(!update && !process.argv.includes('--require-dxc') && process.env.RUNNER_OS!=='Windows');
}
const sha=b=>createHash('sha256').update(b).digest('hex');
if(compile){
 const zip=fs.readFileSync('target/dxc.zip');
 assert.equal(sha(zip),fs.readFileSync('tests/dxc.mjs','utf8').match(/const sha = '([a-f0-9]+)'/)[1]);
 for(const name of ['dxc.exe','dxcompiler.dll','dxil.dll']){
  const file='bin/x64/'+name;
  const original=execFileSync(path.join(process.env.SystemRoot,'System32/tar.exe'),['-xOf','target/dxc.zip',file],{maxBuffer:64<<20});
  assert.deepEqual(sha(original),sha(fs.readFileSync('target/dxc/'+file)));
 }
}
if(update)fs.mkdirSync(dir,{recursive:true});
const tmp=compile?fs.mkdtempSync('target/verify-'):null;
const hashes={};
for(const entry of ['blend','vs','ps','cs']){
 const main=entry==='blend';
 const src=main?'crates/render/src/blend.hlsl':'crates/render/tests/probe.hlsl';
 for(const ext of main?['dxil','spv']:['spv']){
  const name=entry+'.'+ext, dest=dir+'/'+name;
  if(compile){
   const file=tmp+'/'+name;
   const flags=ext==='spv'?['-spirv','-fvk-t-shift','1','0','-fvk-u-shift','2','0']:[];
   execFileSync(exe,['-T',(main?'cs':entry)+'_6_0','-E',entry,src,...flags,'-Fo',file]);
   if(update)fs.copyFileSync(file,dest);
   assert(fs.readFileSync(file).equals(fs.readFileSync(dest)),name+' が HLSL と不一致');
  }
  hashes[name]=sha(fs.readFileSync(dest));
 }
}
if(update)fs.writeFileSync(manifest,JSON.stringify(hashes,null,2)+'\n');
assert.deepEqual(hashes,JSON.parse(fs.readFileSync(manifest)));
console.log('SHA-256 OK',hashes);
