import fs from 'node:fs';
import path from 'node:path';
import {observations,stats} from './brush-report.mjs';

export const names=Array.from({length:21},(_,i)=>i===20?'surface':i===19?'mask':i===18?'batch8':
 [ ['4k-8','4k-1','1080-8'][Math.floor(i/6)],i%6>=3?'actual':'fit',[12,200,500][i%3] ].join('-'));

const labels={interval:'コマ間隔',threadCpu:'コマ CPU',wake:'入力から筆処理開始',wakeCpu:'開始まで CPU',
 pen:'線',penCpu:'線 CPU',region:'重ね直し',regionCpu:'重ね直し CPU',send:'送信',sendCpu:'送信 CPU',
 gpuDraw:'GPU 合成',read:'読み戻し',readCpu:'読み戻し CPU',readCalls:'読み戻し回数',
 presentMs:'提示',presentCpu:'提示 CPU',display:'入力から提示',lifted:'離してから提示',
 penCalls:'筆の呼び出し',composeCalls:'合成の呼び出し',rebuilt:'重ね直したタイル',changed:'変更位置',
 uploads:'転送回数',dispatches:'dispatch',uploadBytes:'タイル送信 B',readBytes:'画像読み戻し B'};

export function summarize(run){
 const frames=run.frames;
 if(frames[0]?.compositions){
  for(const f of frames){
   for(const key of ['region','regionCpu','send','sendCpu','gpuDraw','uploadBytes']){
    const values=f.compositions.map(c=>c[key]);
    f[key]=(!values.length&&key==='gpuDraw')||values.some(v=>!Number.isFinite(v))
     ?null:values.reduce((a,b)=>a+b,0);
   }
  }
  for(const row of observations(run)){
   if(row.display!=null) Object.assign(frames[row.inputIndex],{display:row.display,displayIndex:row.displayIndex});
  }
 }
 // 面に描く線は、離した後に絵へ入る。離したコマだけを別に出す。
 for(const f of frames) if(f.phase==='release') f.lifted=f.display;
 const stroke=frames.filter(f=>f.phase!=='after');
 return Object.fromEntries(Object.keys(labels).map(key=>[key,stats(stroke.map(f=>f[key]))]));
}

export async function series(root,ids,execute,metadata={}){
 const conditions=ids.map(id=>({id,name:names[id],status:'未実行'}));
 function save(){
  const lines=['時間は ms。押してから離すまでの各コマを集計。CPU は描画スレッドの使用時間。',
   '入力はアプリへの引き渡し、提示はその点を含む最初の表示指示の戻り。送信は命令作成と submit を含む。','',
   '|条件|状態|項目|件数|中央値|95%点|最大|','|---|---|---|---:|---:|---:|---:|'];
  for(const c of conditions){
   if(!c.summary) lines.push('|'+c.name+'|'+c.status+'|—|—|—|—|—|');
   else for(const [key,s] of Object.entries(c.summary)){
    if(metadata.plain&&key!=='interval') continue;
    lines.push('|'+[c.name,c.status,labels[key],s.n,...[s.median,s.p95,s.max].map(v=>v?.toFixed(2)??'測れない')].join('|')+'|');
   }
  }
  for(const [file,data] of [['brush.json',JSON.stringify({...metadata,conditions})],['brush.md',lines.join('\n')+'\n']]){
   const dest=path.join(root,file);
   fs.writeFileSync(dest+'.tmp',data);
   fs.renameSync(dest+'.tmp',dest);
  }
 }
 save();
 for(const c of conditions){
  try{
   const run=await execute(c.id);
   const summary=summarize(run);
   if(run.condition!==c.id||!summary.interval.n) throw Error();
   Object.assign(c,{run,summary,status:metadata.plain||summary.display.n?'完了':'提示未確認'});
  }catch(e){
   c.status=e.code==='TIMEOUT'?'時間切れ':'失敗';
   if(e.message) console.error(c.name,e.message);
  }
  save();
 }
 return conditions.filter(c=>c.status!=='完了').map(c=>c.name);
}
