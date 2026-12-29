import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {observations,stats,report} from './brush-report.mjs';

test('隠れた窓への表示指示を飛ばし、筆先が再表示されるまでの合成を含める',()=>{
 const rows=observations({previous:-3,saved:65,thumbnail:64,frames:[
  {input:0,phase:'first',shown:1,present:5,gpu:6,compose:2},
  {input:7,phase:'move',shown:2,present:25,gpu:28,hidden:true,compose:15},
  {input:30,phase:'release',shown:3,present:48,gpu:51,compose:12},
  {input:52,phase:'after',shown:3,present:60,gpu:61,compose:0}
 ]});
 const move=rows.find(x=>x.phase==='move');
 assert.deepEqual([move.display,move.gpu,move.composeTotal],[41,44,27]);
 assert.deepEqual(rows.filter(x=>x.interval!=null).map(x=>x.interval),[8,43,12]);
});

test('線が見える前の表示や隠れたコマで入力の待ち時間を打ち切らない',()=>{
 const rows=observations({previous:-10,saved:70,thumbnail:60,frames:[
  {input:0,phase:'first',shown:0,present:5,gpu:7},
  {input:10,phase:'move',shown:1,present:null,gpu:null},
  {input:20,phase:'release',shown:2,present:34,gpu:38},
  {input:40,phase:'after',shown:3,present:50,gpu:54}
 ]});
 const points=rows.filter(x=>x.display!=null);
 assert.deepEqual(points.map(x=>[x.display,x.gpu]),[[34,38],[24,28],[30,34]]);
 assert.deepEqual(stats(points.map(x=>x.display)),{
  n:3,median:30,p95:34,max:34,over16:100,over33:100/3
 });
});

test('途中で止まっても切り抜きの有無を分け、各回の合成時間とタイル数を読める',t=>{
 const root=new URL('../target/',import.meta.url);
 fs.mkdirSync(root,{recursive:true});
 const dir=fs.mkdtempSync(new URL('brush-report-',root));
 t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
 const write=(name,data)=>fs.writeFileSync(path.join(dir,name),data);
 write('brush-gpu','テスト装置');
 write('brush-warp','false');
 for(const [i,condition] of [1,19,1].entries()){
  write('trial-'+i+'.json',JSON.stringify({
   condition,masked:condition===19,surface:condition===20,repeat:i===2?2:1,width:3840,height:2160,layers:8,diameter:200,batch:1,
   saved:20,thumbnail:21,frames:[{phase:'release',input:0,present:10,shown:1,compose:5,
    compositions:[{region:2,send:3,gpu:4,tiles:i+1,branch:'tiles'}]}]
  }));
 }
 report(dir,null,'時間上限','abc123','3');
 const md=fs.readFileSync(path.join(dir,'brush.md'),'utf8');
 const result=JSON.parse(fs.readFileSync(path.join(dir,'brush.json'),'utf8'));
 assert.match(md,/テスト装置.*WARP いいえ.*release.*abc123/);
 const sections=md.split('\n## ');
 assert.equal(sections.length,3);
 assert.ok(sections[1].includes('|2|1|離した時|2.00|3.00|4.00|3|変わったタイルだけ|'));
 assert.match(sections[2],/切り抜き・マスクあり/);
 assert.equal(result.runs[1].frames[0].compositions[0].tiles,2);
 assert.deepEqual(result.conditions.map(c=>c.summary.find(s=>s.key==='display').total.n),[2,1]);
});

test('短い通常描画の測定で、表示通知がなくても6本のコマ間隔を比較できる',t=>{
 const root=new URL('../target/',import.meta.url);
 fs.mkdirSync(root,{recursive:true});
 const dir=fs.mkdtempSync(new URL('brush-plain-',root));
 t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
 for(const [i,condition] of [1,4,3,2,19,20].entries()){
  fs.writeFileSync(path.join(dir,'trial-'+i+'.json'),JSON.stringify({
   condition,masked:condition===19,surface:condition===20,actual:condition===3||condition===4,repeat:1,
   width:3840,height:2160,layers:8,diameter:[200,200,12,500,200,12][i],batch:1,
   frames:[{phase:'first',input:0,interval:10},{phase:'move',input:10,interval:23+i}]
  }));
 }
 report(dir,null,null,'abc','3',{short:true,plain:true,mode:'short plain'});
 const result=JSON.parse(fs.readFileSync(path.join(dir,'brush.json'),'utf8'));
 assert.deepEqual(result.conditions.map(c=>c.summary.find(s=>s.phase==='move'&&s.key==='frameInterval').total.median),[23,24,25,26,27,28]);
 const md=fs.readFileSync(path.join(dir,'brush.md'),'utf8');
 assert.match(md,/6 \/ 6 本/);
 assert.doesNotMatch(md,/GPU完了|表示指示/);
});

test('1本目の途中で止まっても最後に書けたコマを残し、未完の行は集計しない',t=>{
 const root=new URL('../target/',import.meta.url);
 fs.mkdirSync(root,{recursive:true});
 const dir=fs.mkdtempSync(new URL('brush-partial-',root));
 t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
 const frame={phase:'first',input:0,interval:39,uploads:7,changed:5,repeats:1,dispatches:12};
 fs.writeFileSync(path.join(dir,'frames.jsonl'),JSON.stringify([0,frame])+'\n[0,{"phase":');
 report(dir,null,'時間上限','abc','3',{short:true,mode:'short'});
 const result=JSON.parse(fs.readFileSync(path.join(dir,'brush.json'),'utf8'));
 assert.deepEqual(result.partial,[frame]);
 assert.deepEqual(result.conditions,[]);
});
