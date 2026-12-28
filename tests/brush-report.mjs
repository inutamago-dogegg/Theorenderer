import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';

export function cpu(){
 try {
  const cores=os.cpus();
  return cores.length ? cores.reduce(({idle,total},{times})=>({
   idle:idle+times.idle,total:total+Object.values(times).reduce((a,b)=>a+b,0)
  }),{idle:0,total:0}) : null;
 } catch { return null; }
}

export function stats(values){
 const a=values.filter(Number.isFinite).sort((x,y)=>x-y);
 const n=a.length;
 if(!n) return {n};
 const over=t=>100*a.filter(v=>v>t).length/n;
 return {n,median:(a[Math.floor((n-1)/2)]+a[Math.floor(n/2)])/2,
  p95:a[Math.ceil(n*.95)-1],max:a[n-1],over16:over(16.7),over33:over(33)};
}

// 合成が筆の処理より先なら、同じコマの present はまだ前の絵。
export function observations(run){
 const rows=[];
 let previous=run.previous,firstPending=0,lastShown=0;
 for(const [i,f] of run.frames.entries()){
  if(f.present==null || f.hidden || f.status===2) continue;
  const interval=previous==null?null:f.present-previous;
  previous=f.present;
  for(;firstPending<f.shown;firstPending++){
   const source=run.frames[firstPending];
   if(source.phase==='after'||source.accepted===false) continue;
   rows.push({phase:source.phase,half:source.input<1000?'early':'late',
    inputIndex:firstPending,displayIndex:i,display:f.present-source.input,
    gpu:f.gpu==null?null:f.gpu-source.input,pen:source.pen,
    compose:f.compose,panes:source.panes,
    composeTotal:run.frames.slice(firstPending,i+1).reduce((sum,x)=>sum+x.compose,0)});
  }
  // 間隔は入力数にかかわらず一つの表示につき一度だけ数える。
  const phase=f.shown?run.frames[f.shown-1].phase:null;
  if(f.shown===lastShown && f.phase==='after'){
   rows.push({phase:'after',interval,panes:f.panes,compose:f.compose});
  } else if(phase) rows.push({phase,interval});
  lastShown=f.shown;
 }
 const release=run.frames.find(f=>f.phase==='release').input;
 rows.push({phase:'release',save:run.saved-release,thumbnail:run.thumbnail-release});
 return rows;
}

const labels={display:'入力→表示指示',gpu:'入力→GPU完了通知',interval:'表示間隔',
 pen:'筆・履歴',compose:'合成・転送',composeTotal:'待ち時間中の合成・転送',panes:'欄',save:'自動保存完了',thumbnail:'縮小図更新'};
const phases={first:'最初の点',move:'描画中',early:'前半',late:'後半',release:'離した時',after:'離した後'};
const fmt=x=>Number.isFinite(x)?x.toFixed(2):'—';

export const conditionCount=20;
const totalRuns=conditionCount*3;
const branches={reuse:'そのまま使う',tiles:'変わったタイルだけ',full:'全部'};

export function report(dir,begin,reason,commit,optLevel){
 const end=cpu();
 const cpuPercent=begin&&end&&end.total>begin.total?100*(1-(end.idle-begin.idle)/(end.total-begin.total)):null;
 const runs=[];
 for(let i=0;i<totalRuns;i++){
  const file=path.join(dir,'trial-'+i+'.json');
  if(!fs.existsSync(file)) break;
  try { runs.push(JSON.parse(fs.readFileSync(file,'utf8'))); }
  catch(e){ if(!reason) throw e; break; }
 }
 const gpuFile=path.join(dir,'brush-gpu');
 const gpu=fs.existsSync(gpuFile)?fs.readFileSync(gpuFile,'utf8'):'不明';
 const warpFile=path.join(dir,'brush-warp');
 const warp=fs.existsSync(warpFile)?JSON.parse(fs.readFileSync(warpFile,'utf8')):null;
 const optimization=optLevel==null?'不明':optLevel==='0'?'なし':'あり';
 const conditions=[];
 const lines=['# 大きな作品での筆の追従','',
  '装置 '+gpu+' ／ WARP '+(warp==null?'不明':warp?'はい':'いいえ')+' ／ 最適化'+optimization+'（release、opt-level '+(optLevel??'不明')+'） ／ commit '+commit,
  'CPU全体 '+(cpuPercent==null?'取得不可':fmt(cpuPercent)+'%')+'（準備と保存を含む実行中の平均）',
  '', '記録した線 '+runs.length+' / '+totalRuns+' 本。'+(reason||''),'',
  '単位は ms。超過率は %。各回の欄は中央値。前半と後半の境は押してから1秒。空欄は観測なし。',
  '入力はアプリへの引き渡しから、線を含む最初の表示指示の戻りとGPU完了通知まで。通知にはコールバックの遅れを含む。機器の待ちと実際の発光は対象外。',
  '筆と欄は入力コマ、合成・転送は表示コマでの経過時間。待ち時間中の合計は入力コマから表示コマまで。欄は作品以外のタブの描画処理。自動保存と縮小図は離してから完了を確認するまで。',
  '最小化・遮蔽の通知がある間は次の表示まで待ち時間に含める。通知のない重なりは不明。',
  '8点は同じコマに渡し、筆は最後の座標を使う。非表示はGPU面の遮蔽通知、指示なしは原因不明。'];
 lines.push('重ね直しは region の更新、送信はタイル転送と命令作成、合成GPUは合成命令の送信直前から完了通知まで（キュー待ちを含む）。変更数は送り直したタイルの位置数。合成なしは空欄。');
 for(const group of Map.groupBy(runs,r=>r.condition).values()){
  const r=group[0];
  const name=r.width+'×'+r.height+' ／ '+r.layers+'層 ／ '+r.diameter+'px ／ '+(r.actual?'等倍':'全体')+' ／ '+r.batch+'点'+(r.masked?' ／ 切り抜き・マスクあり':'');
  const rows=group.map(observations);
  const frames=group.flatMap(g=>g.frames);
  const occluded=frames.filter(f=>f.status===2||f.hidden).length;
  const missing=frames.filter(f=>f.status>2&&!f.hidden).length;
  const unobserved=frames.filter(f=>f.phase!=='after').length-rows.flat().filter(x=>x.display!=null).length;
  const hz=r.refreshMilliHz/1000;
  const summary=[];
  lines.push('','## '+name,'',
   (hz?fmt(hz)+' Hz（'+fmt(1000/hz)+' ms）':'更新周期不明')+' ／ 垂直同期 '+(r.vsync==='AutoVsync'?'あり（AutoVsync）':r.vsync)+' ／ 非表示 '+occluded+' ／ 指示なし '+missing+' ／ 表示を追えなかった入力 '+unobserved,'',
   '|区間|測定|回数|中央値|95%|最大|>16.7|>33|1回目|2回目|3回目|中央値の幅|',
   '|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|');
  for(const [phase,title] of Object.entries(phases)){
   const half=phase==='early'||phase==='late';
   const parts=rows.map(list=>list.filter(x=>half?x.phase==='move'&&x.half===phase:x.phase===phase));
   for(const [key,label] of Object.entries(labels)){
    if(half&&!['display','gpu'].includes(key)) continue;
    const values=parts.map(list=>list.map(x=>x[key]));
    const total=stats(values.flat());
    if(!total.n) continue;
    const trials=values.map(stats),medians=trials.map(t=>t.median).filter(Number.isFinite);
    const spread=Math.max(...medians)-Math.min(...medians);
    summary.push({phase,key,total,trials,spread});
    lines.push('|'+[title,label,total.n,...[total.median,total.p95,total.max,total.over16,total.over33,
     trials[0]?.median,trials[1]?.median,trials[2]?.median,spread].map(fmt)].join('|')+'|');
   }
  }
  lines.push('','|回|コマ|区間|重ね直し|送信|合成GPU|変更数|合成方法|',
   '|---:|---:|---|---:|---:|---:|---:|---|');
  for(const run of group){
   for(const [index,frame] of run.frames.entries()){
    for(const c of frame.compositions.length?frame.compositions:[{}]){
     lines.push('|'+[run.repeat,index+1,phases[frame.phase],fmt(c.region),fmt(c.send),fmt(c.gpu),
      c.tiles??'—',branches[c.branch]??'—'].join('|')+'|');
    }
   }
  }
  conditions.push({name,occluded,missing,unobserved,summary});
 }
 const windowFile=path.join(dir,'brush-window');
 const windowState=fs.existsSync(windowFile)?fs.readFileSync(windowFile,'utf8'):'最小化・遮蔽の通知なし';
 lines.splice(4,0,'窓の最終通知　'+windowState,'');
 const result={gpu,warp,commit,profile:"release",optLevel,cpuPercent,reason,windowState,conditions,runs};
 fs.writeFileSync(path.join(dir,'brush.json'),JSON.stringify(result));
 fs.writeFileSync(path.join(dir,'brush.md'),lines.join('\n')+'\n');
 if(!reason && (runs.length!==totalRuns || !runs.some(r=>r.frames.some(f=>f.gpu!=null&&f.present!=null))))
  throw Error('表示指示とGPU完了を記録できませんでした。brush.md を確認してください');
}
