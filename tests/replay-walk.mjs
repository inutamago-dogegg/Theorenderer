import fs from 'node:fs';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {setTimeout as sleep} from 'node:timers/promises';

export async function runWalk(exe, root, env, deadline, keep) {
 const file = name => path.join(root, name);
 const read = name => fs.existsSync(file(name)) ? fs.readFileSync(file(name),'utf8') : '';
 const started = performance.now();
 let stage = '起動', since = started, wait = '窓とGPU', offset = 0;
 function progress() {
  const lines = read('walk-log').split('\n');
  while (offset < lines.length-1) {
   const [name,ms] = lines[offset++].split('\t');
   console.log(stage, (stage==='起動'?Math.round(performance.now()-started):ms)+' ms', '成功');
   stage = name;
   since = performance.now();
  }
  wait = read('walk-step') || wait;
 }
 delete env.BRUSH_SOFT;
 const child = spawn(exe,[],{cwd:root,env:{...env,THEORENDERER_REPLAY:root,REPLAY_PHASE:'walk'},
  stdio:['ignore','pipe','pipe']});
 let stderr = '';
 child.stdout.pipe(process.stdout,{end:false});
 child.stderr.setEncoding('utf8').on('data',text=>{stderr=(stderr+text).slice(-4096)});

 const exit = new Promise(resolve=>{
  child.once('error',e=>resolve(e.message));
  child.once('close',resolve);
 });
 try {
  while(child.pid && child.exitCode===null && child.signalCode===null) {
   progress();
   if(performance.now()>=deadline) throw Error('時間切れ');
   if(performance.now()>=deadline-4000 && !fs.existsSync(file('walk-timeout')))
    fs.writeFileSync(file('walk-timeout'),'');
   await sleep(80);
  }
  const code = await exit;
  progress();
  const panic = read('panic.txt');
  if(panic || code!==0 || !fs.existsSync(file('walk-close')) || stage!=='終了')
   throw Error(panic || stderr || '終了コード '+code);
  console.log(stage,Math.round(performance.now()-since)+' ms','成功');
 } catch(error) {
  if(child.pid && child.exitCode===null && child.signalCode===null) {
   child.kill();
   await exit;
  }
  let photo = '未撮影';
  if(fs.existsSync(file('walk-failure.ok'))) {
   photo = file('walk-failure.png');
   if(keep) {
    const dest = root+'-failure.png';
    fs.copyFileSync(photo,dest,fs.constants.COPYFILE_EXCL);
    photo = dest;
   } else photo += '（終了時に削除）';
  }
  const reason = wait.includes('前面になる') ? '前面に出せません' :
   /adapter|device request|GPUがありません|No suitable graphics|描画に必要なドライバー/i.test(error.message) ? 'GPUがありません' :
   /timeout/.test(error.message) ? '時間切れ' : error.message;
  console.log(stage,Math.round(performance.now()-since)+' ms','失敗',reason,'待機',wait,'写真',photo);
  throw error;
 }
}
