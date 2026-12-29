import test from 'node:test';
import assert from 'node:assert/strict';
import {report} from './play-series.mjs';

test('隠れたコマと同じ絵の再提示を除き、先頭と末尾の落ちも数える',()=>{
 const r=report({setup:500,fps:30,expected:7,frames:[
  {index:1,at:70},{index:1,at:90},{index:2,at:null},{index:3,at:130},{index:5,at:210}
 ]});
 assert.match(r.summary,/提示 3 \/ 7　落ち 4/);
 assert.equal(r.rows[1],'| 提示の間隔 | 2 | 70.00 | 80.00 | 80.00 |');
});
