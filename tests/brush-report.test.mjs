import test from 'node:test';
import assert from 'node:assert/strict';
import {observations,stats} from './brush-report.mjs';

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
