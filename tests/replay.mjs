import fs from 'node:fs';
import path from 'node:path';
import {spawn,execFileSync} from 'node:child_process';
import {setTimeout as sleep} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {brushBuild} from './brush-hook.mjs';
import {series,names} from './brush-series.mjs';
import {runWalk} from './replay-walk.mjs';
import {research,photoPath} from './replay-research.mjs';
process.chdir(fileURLToPath(new URL('..',import.meta.url)));

const features=['p0','scene','drawing','motion','craft','piece','nodes','references','compare'];
const args=process.argv.slice(2);
const name=args[0]?.toLowerCase();
const selected=/^f[1-6]$/.test(name)?features[Number(name[1])]:name;
const brush=selected==='brush';
const walk=selected==='walk';
const deadline=performance.now()+295000;
const play=selected==='play';
const work=play && args[1] && fs.existsSync(args[1]) && fs.statSync(args[1]).isDirectory() ? path.resolve(args[1]) : null;
const live=selected==='research';
const photo=live?photoPath(args.slice(1)):null;
const requested=args.slice(1).filter(a=>names.includes(a));
if(brush&&args[1]==='list'){console.log(names.join('\n'));process.exit(0)}
const mode=args.slice(1).filter(a=>!names.includes(a)).join(' ');
const short=mode.startsWith('short');
const plain=mode.endsWith('plain');
if(!live&&(walk ? args.length>2 || (args.length===2 && args[1]!=='--keep-failure') :
 play ? args.length>2 || (args.length===2 && args[1]!=='build' && !work) :
 selected==='input' ? args.length>2 || (args.length===2 && args[1]!=='text') :
 (brush?!['','build','plain','short','short plain','short poll'].includes(mode):args.length>1) || (args.length && !brush && !play && selected!=='input' && selected!=='ask' && !features.includes(selected)))){
 throw Error('機能を一つ指定してください。'+features.join(', ')+', input [text], brush, play [build または作品のフォルダ], research, ask, walk [--keep-failure] または F1〜F6');
}
if((walk||selected==='input') && process.platform!=='win32') throw Error('入力試験には Windows が必要です');
fs.mkdirSync('target/replay',{recursive:true});
const root=fs.mkdtempSync(path.resolve('target/replay/run-'));
const measured=brush||walk||play||selected==='input';
const exe=path.join(root,'theorenderer.exe');
const buildDir=path.resolve('target/replay/build');
let start;
try {
 if(!measured&&!live) console.log(root);
 fs.mkdirSync(buildDir,{recursive:true});
 const optLevel=compile(!live&&plain);
 if(mode!=='build') await replay(optLevel);
}catch(error){
 if(walk && !start) console.log('組み立て',Math.round(performance.now()-deadline+295000),'ms 失敗',error.code==='ETIMEDOUT'?'時間切れ':'起動前');
 throw error;
}finally{
 if(measured||live) fs.rmSync(root,{recursive:true,force:true,maxRetries:5});
}

function compile(bare){
 // Cargo に渡す場所を、実行ごとに変わる保存先から切り離す。
 const env={...process.env,TEMP:buildDir,TMP:buildDir,APPDATA:buildDir,LOCALAPPDATA:buildDir};
 const output=execFileSync('cargo',['build','--release','--offline','--locked','--features',bare?'brush-plain':'replay',
  '--message-format=json-render-diagnostics',...((measured||process.platform==='win32')&&!bare?brushBuild(buildDir):[])], // Windowsでは設定をそろえ、組み立てを一度で済ませる。
  {env,stdio:['ignore','pipe','inherit'],encoding:'utf8',maxBuffer:32*1024*1024,windowsHide:true,
   ...(walk?{timeout:Math.max(1,Math.floor(deadline-performance.now()))}:{})});
 const artifact=output.trim().split('\n').map(line=>JSON.parse(line))
  .find(m=>m.reason==='compiler-artifact' && m.target.name==='theorenderer' && m.executable);
 if(!artifact) throw Error('実行ファイルが見つかりません');
 fs.copyFileSync(artifact.executable,exe);
 // 手書きの式は、配布版と同じく実行ファイルの隣のDXCで変換する。
 if(fs.existsSync('target/dxc')) copy('target/dxc',path.join(root,'dxc'));
 return artifact.profile.opt_level;
}

// WindowsのNode.jsのcpSyncは、日本語を含む作品の場所で落ちる。
function copy(from,to){
 fs.mkdirSync(to,{recursive:true});
 for(const e of fs.readdirSync(from,{withFileTypes:true})){
  const a=path.join(from,e.name),b=path.join(to,e.name);
  if(e.isDirectory()) copy(a,b); else fs.copyFileSync(a,b);
 }
}

async function replay(optLevel){
 const buildEnv={...process.env,TEMP:root,TMP:root,APPDATA:root,LOCALAPPDATA:root};
 delete buildEnv.THEORENDERER_WARP;
 delete buildEnv.THEORENDERER_REPLAY_PENDING;
 delete buildEnv.BRUSH_POLL;
 delete buildEnv.BRUSH_SHORT;
 if(short) buildEnv.BRUSH_SHORT='1';
 if(mode==='short poll') buildEnv.BRUSH_POLL='1';
 if(!fs.readFileSync(exe).includes('THEORENDERER_REPLAY'))throw Error('replay feature missing');
 start=Date.now();
 if(live) return research(exe,root,environment(root),photo);
 if(walk){
  fs.mkdirSync(path.join(root,'projects'));
  await runWalk(exe,root,environment(root),deadline,mode==='--keep-failure');
 }else if(play){
  const {playSeries}=await import('./play-series.mjs');
  const failed=await playSeries(async id=>{
   const dir=path.join(root,id);
   fs.mkdirSync(path.join(dir,'projects'),{recursive:true});
   if(work) copy(work,path.join(dir,'projects','grid'));
   await run(dir,{...environment(dir),PLAY_CONDITION:id},'play');
   return JSON.parse(fs.readFileSync(path.join(dir,'play.json'),'utf8'));
  },work);
  if(failed) process.exitCode=1;
 }else if(brush){
  const ids=requested.length?[...new Set(requested.map(n=>names.indexOf(n)))]:short?[1,4,3,2,19,20]:names.map((_,i)=>i);
  const failed=await series(root,ids,async id=>{
   const dir=path.join(root,names[id]);
   fs.mkdirSync(path.join(dir,'projects'),{recursive:true});
   await run(dir,{...environment(dir),BRUSH_CONDITION:String(id)},'brush');
   const trial=JSON.parse(fs.readFileSync(path.join(dir,'trial-0.json'),'utf8'));
   trial.warp=fs.readFileSync(path.join(dir,'brush-warp'),'utf8')==='true';
   return trial;
  },{optLevel,plain,mode});
  console.log(fs.readFileSync(path.join(root,'brush.md'),'utf8'));
  if(failed.length){console.error('未完了',failed.join(', '));process.exitCode=1}
 }else for(const feature of selected?[selected]:features){
  const dir=feature==='p0'?root:path.join(root,feature);
  fs.mkdirSync(dir,{recursive:true});
  await run(dir,{...environment(dir),...(feature==='input'&&args[1]==='text'?{INPUT_TEXT:'1'}:{})},feature);
 }
 function environment(dir){
  return {...buildEnv,THEORENDERER_SHELF:path.join(dir,'clips'),THEORENDERER_KEYS:path.join(dir,'Theo'),
   THEORENDERER_CONFIG:path.join(dir,'config'),THEORENDERER_PROJECTS:path.join(dir,'projects')};
 }
 if(measured) console.log('合計',Date.now()-start,'ms');
 else fs.writeFileSync(path.join(root,'elapsed-ms'),String(Date.now()-start));
}

async function run(root,env,feature){
 // 入力キューの処理中は step が変わらない。Run::tick の60秒判定と終了処理を待つ。
 const stepTimeoutMs=process.env.REPLAY_FOLLOW?86_400_000:Math.max(['ask','craft','piece'].includes(feature)?300_000:60_000,(Number(process.env.REPLAY_LIMIT)||0)*1000)+5_000;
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
      deadline=performance.now()+(brush?60000:stepTimeoutMs);
      console.log(phase,step);
     }
    }
    if(kill&&fs.existsSync(file('kill'))){killed=child.kill();break}
    if(brush&&performance.now()>deadline){
     child.kill();await exit;
     if(fs.existsSync(file('waiting'))) console.log('止まった所',fs.readFileSync(file('waiting'),'utf8'));
     throw Object.assign(Error('timeout'),{code:'TIMEOUT'});
    }
    if(phase==='input'&&step==='試験窓が前面になるのを待機中'&&performance.now()>deadline){
     throw Error('試験窓を前面に出せませんでした。ほかの窓が前にないか確認してください。');
    }
    if(!brush&&performance.now()>deadline){child.kill();await exit;throw Error(phase+' timeout '+(step||'最初の操作記録を待機中'))}
    await sleep(20);
   }
   const code=await exit;
   if(measured&&fs.existsSync(path.join(root,'panic.txt'))){
    throw Error(phase+' '+fs.readFileSync(path.join(root,'panic.txt'),'utf8'));
   }
   // 再生の測定は作品を閉じてから終わるので、結果の有無で確かめる。
   if(kill?!killed:code!==0||!fs.existsSync(play?path.join(root,'play.json'):file('close')))throw Error(phase+' '+step+' exit '+code);
   console.log(phase,fs.readFileSync(file('gpu'),'utf8'),Date.now()-start,'ms');
  } finally {
   if(child.pid && child.exitCode===null && child.signalCode===null){
    child.kill();
    await exit;
   }
   if(phase==='ask'&&fs.existsSync(path.join(root,'ask.txt'))) console.log(fs.readFileSync(path.join(root,'ask.txt'),'utf8'));
   if(phase==='input'&&fs.existsSync(file('results.txt'))) console.log(fs.readFileSync(file('results.txt'),'utf8'));
  }
 }
 if(feature==='input'){
  if(!fs.existsSync(path.join(root,'input-results.txt'))) throw Error('入力試験の記録がありません');
  return;
 }
 if(brush||play) return;
 const required=p0?['edit-brush','edit-erase','edit-settings','edit-create','edit-work-100','edit-work-150','final-list','saved-opened']:feature==='ask'?['ask-contour','ask-line','ask-ball','ask-steps','ask-steps-pair','ask-done']:[feature+'-start'];
 if(feature==='motion') required.push(...['svg','grade','hdr','gloss','mark','reopened'].map(n=>'motion-'+n));
 if(feature==='compare'){
  for(const name of ['ask-before','ask','ask-narrow','ask-wait','ask-wait-narrow','ask-reply','ask-reply-narrow','ask-pair-narrow']) required.push('compare-'+name);
 }
 if(feature==='scene'||feature==='drawing'){
  for(const name of ['before-pair','pair','discarded','picture','gallery','reopened']) required.push(feature+'-'+name);
  required.push(...(feature==='scene'?['scene-20-sphere','scene-21-orbit','scene-27-turn','scene-32-return','scene-33-night','scene-35-stars']:
   ['drawing-23-sunset','drawing-24-reeds','drawing-28-leaves','drawing-31-bank','drawing-34-birds','drawing-36-ripples']));
 }
 if(feature==='motion') console.log(fs.readFileSync(path.join(root,'motion-pace'),'utf8'));
 // 台本を渡した時は、その台本が撮る写真を確かめる。
 const steps=feature==='piece'&&process.env.REPLAY_STEPS;
 if(steps) required.splice(0,required.length,...[...fs.readFileSync(steps,'utf8').matchAll(/^撮る (.+?)\r?$/gm)].map(m=>'piece-'+m[1]));
 for(const shot of required){
  if(!fs.existsSync(path.join(root,shot+'.png'))) throw Error('missing '+shot);
 }
}
