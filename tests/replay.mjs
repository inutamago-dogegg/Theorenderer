import fs from 'node:fs';
import path from 'node:path';
import {spawn,execFileSync} from 'node:child_process';
import {setTimeout as sleep} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {brushBuild} from './brush-hook.mjs';
import {series,names} from './brush-series.mjs';
process.chdir(fileURLToPath(new URL('..',import.meta.url)));

const features=['p0','scene','drawing','motion','nodes','references','compare'];
const args=process.argv.slice(2);
const name=args[0]?.toLowerCase();
const selected=/^f[1-6]$/.test(name)?features[Number(name[1])]:name;
const brush=selected==='brush';
const requested=args.slice(1).filter(a=>names.includes(a));
if(brush&&args[1]==='list'){console.log(names.join('\n'));process.exit(0)}
const mode=args.slice(1).filter(a=>!names.includes(a)).join(' ');
const short=mode.startsWith('short');
const plain=mode.endsWith('plain');
if((brush?!['','build','plain','short','short plain','short poll'].includes(mode):args.length>1) || (args.length && !brush && selected!=='input' && !features.includes(selected))){
 throw Error('機能を一つ指定してください。'+features.join(', ')+', input, brush または F1〜F6');
}
if(selected==='input' && process.platform!=='win32') throw Error('入力試験には Windows が必要です');
fs.mkdirSync('target/replay',{recursive:true});
const root=fs.mkdtempSync(path.resolve('target/replay/run-'));
console.log(brush?path.relative(process.cwd(),root):root);
const buildEnv={...process.env,TEMP:root,TMP:root,APPDATA:root,LOCALAPPDATA:root,
 THEORENDERER_SHELF:path.join(root,'clips'),THEORENDERER_KEYS:path.join(root,'Theo'),THEORENDERER_CONFIG:path.join(root,'config'),THEORENDERER_PROJECTS:path.join(root,'projects')};
delete buildEnv.THEORENDERER_WARP;
delete buildEnv.THEORENDERER_REPLAY_PENDING;
const exe=path.join(root,'theorenderer.exe');
const commit=brush?execFileSync('git',['rev-parse','HEAD'],{encoding:'utf8',windowsHide:true}).trim():'';
const cache=path.resolve('target/replay',commit+'-timing-v2');
function compile(bare){
 const output=execFileSync('cargo',['build','--release','--offline','--locked','--features',bare?'brush-plain':'replay',
  '--message-format=json-render-diagnostics',...(brush&&!bare?brushBuild(root):[])],
  {env:buildEnv,stdio:['ignore','pipe','inherit'],encoding:'utf8',maxBuffer:32*1024*1024,windowsHide:true});
 const artifact=output.trim().split('\n').map(line=>JSON.parse(line))
  .find(m=>m.reason==='compiler-artifact' && m.target.name==='theorenderer' && m.executable);
 if(!artifact) throw Error('実行ファイルが見つかりません');
 const dest=brush?path.join(cache,bare?'plain.exe':'hook.exe'):exe;
 fs.copyFileSync(artifact.executable,dest);
 if(brush) fs.writeFileSync(dest+'.json',JSON.stringify(artifact.profile));
}
let optLevel;
if(brush){
 fs.mkdirSync(cache,{recursive:true});
 if(mode==='build'){
  compile(false);
  compile(true);
  process.exit(0);
 }
 const source=path.join(cache,plain?'plain.exe':'hook.exe');
 if(!fs.existsSync(source)||!fs.existsSync(source+'.json')) compile(plain);
 fs.copyFileSync(source,exe);
 optLevel=JSON.parse(fs.readFileSync(source+'.json','utf8')).opt_level;
 delete buildEnv.BRUSH_POLL;
 if(mode==='short poll') buildEnv.BRUSH_POLL='1';
}else compile(false);
if(!fs.readFileSync(exe).includes('THEORENDERER_REPLAY'))throw Error('replay feature missing');
const start=Date.now();
if(brush){
 const ids=requested.length?[...new Set(requested.map(n=>names.indexOf(n)))]:short?[1,4,3,2,19,20]:names.map((_,i)=>i);
 const failed=await series(root,ids,async id=>{
  const dir=path.join(root,names[id]);
  fs.mkdirSync(path.join(dir,'projects'),{recursive:true});
  await run(dir,{...environment(dir),BRUSH_CONDITION:String(id)},'brush');
  const trial=JSON.parse(fs.readFileSync(path.join(dir,'trial-0.json'),'utf8'));
  trial.warp=fs.readFileSync(path.join(dir,'brush-warp'),'utf8')==='true';
  return trial;
 },{commit,optLevel,plain,mode});
 if(failed.length){console.error('未完了',failed.join(', '));process.exitCode=1}
}else for(const feature of selected?[selected]:features){
 const dir=feature==='p0'?root:path.join(root,feature);
 fs.mkdirSync(dir,{recursive:true});
 await run(dir,environment(dir),feature);
}
function environment(dir){
 return {...buildEnv,THEORENDERER_SHELF:path.join(dir,'clips'),THEORENDERER_KEYS:path.join(dir,'Theo'),
  THEORENDERER_CONFIG:path.join(dir,'config'),THEORENDERER_PROJECTS:path.join(dir,'projects')};
}
fs.writeFileSync(path.join(root,'elapsed-ms'),String(Date.now()-start));

async function run(root,env,feature){
 // 入力キューの処理中は step が変わらない。Run::tick の60秒判定と終了処理を待つ。
 const stepTimeoutMs=60_000+5_000;
 const p0=feature==='p0';
 for(const phase of p0?['edit','saved','pending','final']:[feature]){
  const file=s=>path.join(root,phase+'-'+s);
  const kill=['saved','pending'].includes(phase);
  if(phase==='input') console.log(Date.now(),'ms UTC 起動');
  const child=spawn(exe,[],{cwd:root,env:{...env,THEORENDERER_REPLAY:root,REPLAY_PHASE:phase,
  ...(phase==='pending'?{THEORENDERER_REPLAY_PENDING:path.join(root,'publishing')}:{})},stdio:['ignore','inherit','inherit']});
  const exit=new Promise(resolve=>{child.once('error',()=>resolve(-1));child.once('exit',resolve)});
  try {
   const startupTimeoutMs=phase==='input'?180_000:60_000;
   // ドラッグ中は入力を送り終えるまで操作記録が変わらない。
   // Run::tick の60秒の判定とエラー記録を待ち、応答がない場合だけ外から止める。
   let step='',deadline=performance.now()+startupTimeoutMs,killed=false;
   while(child.pid&&child.exitCode===null&&child.signalCode===null){
    if((!brush||!step.includes(' / '))&&fs.existsSync(file('step'))){
     const next=fs.readFileSync(file('step'),'utf8');
     if(next&&step!==next){
      step=next;
      const waiting=phase==='input' && step==='試験窓が前面になるのを待機中';
      deadline=performance.now()+(waiting?startupTimeoutMs:brush?60000:stepTimeoutMs);
      console.log(phase,step);
     }
    }
    if(kill&&fs.existsSync(file('kill'))){killed=child.kill();break}
    if(brush&&performance.now()>deadline){
     child.kill();await exit;
     throw Object.assign(Error('timeout'),{code:'TIMEOUT'});
    }
    if(!brush&&performance.now()>deadline){child.kill();await exit;throw Error(phase+' timeout '+(step||'最初の操作記録を待機中'))}
    await sleep(20);
   }
   const code=await exit;
   if(kill?!killed:code!==0||!fs.existsSync(file('close')))throw Error(phase+' '+step+' exit '+code);
   console.log(phase,fs.readFileSync(file('gpu'),'utf8'),Date.now()-start,'ms');
  } finally {
   if(child.pid && child.exitCode===null && child.signalCode===null){
    child.kill();
    await exit;
   }
  }
 }
 if(feature==='input'){
  console.log(fs.readFileSync(path.join(root,'input-results.txt'),'utf8'));
  return;
 }
 if(brush) return;
 const required=p0?['edit-brush','edit-erase','edit-settings','edit-create','edit-work-100','edit-work-150','final-list','saved-opened']:[feature+'-start'];
 if(feature==='compare'){
  for(const name of ['ask-before','ask','ask-narrow','ask-wait','ask-wait-narrow','ask-reply','ask-reply-narrow','ask-pair-narrow']) required.push('compare-'+name);
 }
 if(feature==='scene'||feature==='drawing'){
  for(const name of ['before-pair','pair','discarded','picture','gallery','reopened']) required.push(feature+'-'+name);
  required.push(...(feature==='scene'?['scene-20-sphere','scene-21-orbit','scene-27-turn','scene-32-return','scene-33-night','scene-35-stars']:
   ['drawing-23-sunset','drawing-24-reeds','drawing-28-leaves','drawing-31-bank','drawing-34-birds','drawing-36-ripples']));
 }
 for(const shot of required){
  if(!fs.existsSync(path.join(root,shot+'.png'))) throw Error('missing '+shot);
 }
}
