import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {series,summarize,names} from './brush-series.mjs';

test('入力を含む提示までの中央値と最大を求め、測れないGPU時間を除く',()=>{
 const run={frames:[
  {phase:'first',input:0,present:5,shown:0,compositions:[{gpuDraw:null}]},
  {phase:'move',input:10,present:30,shown:2,compositions:[{gpuDraw:2},{gpuDraw:3}]},
  {phase:'release',input:35,present:40,shown:3,compositions:[]},
  {phase:'after',input:45,present:100,shown:3,compositions:[{gpuDraw:80}]}
 ]};
 const {display,gpuDraw}=summarize(run);
 assert.deepEqual([display.median,display.max],[20,30]);
 assert.deepEqual([gpuDraw.n,gpuDraw.median,gpuDraw.max],[1,5,5]);
 assert.equal(run.frames[0].displayIndex,1);
});

test('時間切れの前に保存した結果を読めて、次の条件も測れる',async t=>{
 fs.mkdirSync('target',{recursive:true});
 const dir=fs.mkdtempSync('target/brush-series-');
 t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
 const read=()=>JSON.parse(fs.readFileSync(path.join(dir,'brush.json'),'utf8')).conditions;
 const failed=await series(dir,[0,1,2],async id=>{
  if(id===1) throw Object.assign(Error(),{code:'TIMEOUT'});
  if(id===2) assert.deepEqual(read().map(c=>c.status),['完了','時間切れ','未実行']);
  return {condition:id,frames:[{interval:id+2},{interval:id+6}]};
 },{plain:true});
 assert.deepEqual(failed,[names[1]]);
 assert.deepEqual(read().map(c=>c.summary?.interval.median),[4,undefined,6]);
 assert.match(fs.readFileSync(path.join(dir,'brush.md'),'utf8'),/時間切れ/);
});

test('短い測定の表で遅いコマの95%点と最大を区別できる',async t=>{
 fs.mkdirSync('target',{recursive:true});
 const dir=fs.mkdtempSync('target/brush-series-');
 t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
 const frames=Array.from({length:20},(_,i)=>({interval:20-i}));
 await series(dir,[1],async condition=>({condition,frames}),{mode:'short'});
 const table=fs.readFileSync(path.join(dir,'brush.md'),'utf8');
 assert.ok(table.includes('|中央値|95%点|最大|'));
 assert.ok(table.includes('|コマ間隔|20|10.50|19.00|20.00|'));
});
