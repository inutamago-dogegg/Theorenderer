import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {spawn,execFileSync} from 'node:child_process';

export function photoPath(args){
 if(!args.length) return null;
 if(args.length!==2||args[0]!=='--photo'||!args[1]) throw Error('research [--photo 保存先.png]');
 return path.resolve(args[1]);
}

function report(root){
 const file=path.join(root,'metrics');
 const counts=new Map(),missing=new Map();
 const stages=['検索','返答','公式','画像','棚','保存','再読込'];
 let previous=0;
 for(const line of (fs.existsSync(file)?fs.readFileSync(file,'utf8'):'').split('\n')){
  const [time,key,n]=line.split(' ');
  if(!/^\d+$/.test(time)||!/^\d+$/.test(n)) continue;
  if(stages.includes(key)){
   console.log(key,Number(time)-previous,'ms');
   previous=Number(time);
   counts.set(key,Number(n));
  }else if(['期限','ページ取得','ページ形式','画像指定なし','画像URL','画像取得','画像形式'].includes(key)){
   missing.set(key,(missing.get(key)??0)+Number(n));
  }
 }
 const unaccounted=counts.get('公式')-counts.get('画像')-[...missing.values()].reduce((a,b)=>a+b,0);
 if(unaccounted>0) missing.set('未取得',unaccounted);
 for(const key of ['返答','公式','画像']) console.log(key,counts.get(key)??'未確認','件');
 const reasons=[...missing].map(([key,n])=>key+' '+n+'件');
 console.log('画像がない理由',reasons.join('、')||(counts.has('画像')?'該当なし':'未確認'));
 for(const key of ['棚','再読込']) console.log(key,counts.get(key)===1?'あり':'未確認');
 return counts.get('再読込')===1;
}

export async function research(exe,root,env,photo){
 const file=name=>path.join(root,name);
 const home=file('codex');
 fs.mkdirSync(home,{mode:0o700});
 const auth=path.join(env.CODEX_HOME||path.join(os.homedir(),'.codex'),'auth.json');
 if(fs.existsSync(auth)) fs.copyFileSync(auth,path.join(home,'auth.json'));
 fs.mkdirSync(env.THEORENDERER_PROJECTS,{recursive:true});
 delete env.RESEARCH_PHOTO;
 if(photo) env.RESEARCH_PHOTO='1';
 const start=performance.now();
 const child=spawn(exe,[],{cwd:root,stdio:'ignore',detached:process.platform!=='win32',
  env:{...env,TMPDIR:root,CODEX_HOME:home,THEORENDERER_REPLAY:root,REPLAY_PHASE:'research'}});
 let expired=false;
 const timer=setTimeout(()=>{
  if(!child.pid||child.exitCode!==null||child.signalCode!==null) return;
  expired=true;
  try{
   if(process.platform==='win32'){
    execFileSync(path.join(process.env.SystemRoot,'System32','taskkill.exe'),['/PID',String(child.pid),'/T','/F'],{stdio:'ignore',windowsHide:true,timeout:5000});
   }else process.kill(-child.pid,'SIGKILL');
  }catch{child.kill('SIGKILL')}
 },240000);
 const code=await new Promise(resolve=>{
  child.once('error',()=>resolve(-1));
  child.once('exit',resolve);
 });
 clearTimeout(timer);
 const kept=report(root);
 console.log('合計',Math.round(performance.now()-start),'ms');
 if(photo&&fs.existsSync(file('research-results.ok'))){
  fs.mkdirSync(path.dirname(photo),{recursive:true});
  fs.copyFileSync(file('research-results.png'),photo,fs.constants.COPYFILE_EXCL);
 }
 if(expired||code!==0||!kept||!fs.existsSync(file('research-close'))){
  throw Error(expired?'検索試験が4分を超えました':'検索試験を完了できませんでした');
 }
}
