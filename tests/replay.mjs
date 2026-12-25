import fs from 'node:fs';
import path from 'node:path';
import {spawn,execFileSync} from 'node:child_process';
import {setTimeout as sleep} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
process.chdir(fileURLToPath(new URL('..',import.meta.url)));
fs.mkdirSync('target/replay',{recursive:true});
const root=fs.mkdtempSync(path.resolve('target/replay/run-'));
console.log(root);
const env={...process.env,TEMP:root,TMP:root,APPDATA:root,LOCALAPPDATA:root,
 THEORENDERER_CONFIG:path.join(root,'config'),THEORENDERER_PROJECTS:'projects'};
delete env.THEORENDERER_WARP;
delete env.THEORENDERER_REPLAY_PENDING;
execFileSync('cargo',['build','--release','--offline','--locked','--features','replay'],{env,stdio:'inherit',windowsHide:true});
const exe=path.join(root,'theorenderer.exe');
fs.copyFileSync('target/release/theorenderer.exe',exe);
if(!fs.readFileSync(exe).includes('THEORENDERER_REPLAY'))throw Error('replay feature missing');
const start=Date.now();
for(const phase of ['edit','saved','pending','final']){
 const file=s=>path.join(root,phase+'-'+s);
 const kill=['saved','pending'].includes(phase);
 const child=spawn(exe,[],{cwd:root,env:{...env,THEORENDERER_REPLAY:root,REPLAY_PHASE:phase,
 ...(phase==='pending'?{THEORENDERER_REPLAY_PENDING:path.join(root,'publishing')}:{})},stdio:['ignore','inherit','inherit']});
 const exit=new Promise((resolve,reject)=>{child.once('error',reject);child.once('exit',resolve)});
 let step='',deadline=Date.now()+15000,killed=false;
 while(child.exitCode===null&&child.signalCode===null){
  if(fs.existsSync(file('step'))){
   const next=fs.readFileSync(file('step'),'utf8');
   if(next&&step!==next){step=next;deadline=Date.now()+12000;console.log(phase,step)}
  }
  if(kill&&fs.existsSync(file('kill'))){killed=child.kill();break}
  if(Date.now()>deadline){child.kill();await exit;throw Error(phase+' timeout '+step)}
  await sleep(20);
 }
 const code=await exit;
 if(kill?!killed:code!==0||!fs.existsSync(file('close')))throw Error(phase+' '+step+' exit '+code);
 console.log(phase,fs.readFileSync(file('gpu'),'utf8'),Date.now()-start,'ms');
}
for(const shot of ['edit-brush','edit-erase','edit-settings','edit-create','edit-work-100','edit-work-150','final-list','saved-opened']){
 if(!fs.existsSync(path.join(root,shot+'.png'))) throw Error('missing '+shot);
}
fs.writeFileSync(path.join(root,'elapsed-ms'),String(Date.now()-start));
