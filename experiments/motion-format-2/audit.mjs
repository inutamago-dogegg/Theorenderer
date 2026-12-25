// 保存された今回の返答専用。初期データだけを共有し、適用・展開・正解・判定は独立に計算する。
import {scene} from './motion.mjs'
import fs from 'node:fs'
import assert from 'node:assert/strict'
const read=name=>fs.readFileSync(new URL(name,import.meta.url),'utf8')
const {lastFrame,tolerance}=JSON.parse(read('criteria.json'))
const ids=o=>Object.keys(o).sort()
const same=(a,b)=>a.every((v,i)=>Math.abs(v-b[i])<=tolerance)
function render(points){
  const result={}
  for(const [k,list] of Object.entries(points)){
    list.sort((a,b)=>a[0]-b[0])
    let t=0
    const values=[]
    for(const [i,[end,y]] of list.entries()){
      const [start,x]=list[i-1]??[-1,y]
      assert(end>start&&end<=lastFrame&&end>=0&&Number.isFinite(y))
      for(;t<=end;t++) values.push(x+(y-x)*(t-start)/(end-start))
    }
    while(t++<=lastFrame) values.push(list.at(-1)[1])
    assert.equal(values.length,lastFrame+1)
    result[k]=values
  }
  return result
}
function actual(rows){
  function time(v){
    if(typeof v==='number') return v
    if(typeof v==='string') return time(rows[v])
    const [a,b,p]=v
    return p===undefined?time(a)+b:time(a)*(1-p)+time(b)*p
  }
  const points={}
  for(const [id,row] of Object.entries(rows)){
    const [k,type]=id.split('.')
    if(!type||type==='follow'||type==='base') continue
    const [t,v,d,n]=row, x=time(t)
    const list=points[k]??=[]
    if(type==='pre') list.push([x,0],[x+v,-d])
    else if(type==='wave'||type==='shake'){
      let amp=v
      list.push([x,0])
      for(let i=1;i<=n;i++){
        list.push([x+i*d,amp])
        amp*=type==='wave'?-.5:-1
      }
      list.push([x+(n+1)*d,0])
    }else list.push([x,v==='full'?rows.full:v])
  }
  for(const id of ids(rows).filter(k=>k.endsWith('.follow'))){
    const [src,lag,scale]=rows[id]
    points[id.split('.')[0]]=points[src].map(([x,y])=>[x+lag,y*scale])
  }
  return {frames:render(points),hand:[time(rows['h.1'][0]),rows['h.1'][1]]}
}

// 作品の時刻表から直接作図。前段の実測値を起点にし、最終比較だけは完成時刻を指定する。
function expected(board,start,gap,delay,flag,amp){
  const base=board?start+8*gap:start
  const ramp=(t,d)=>[[t,0],[t+d,100]]
  const door=i=>[[48+i,0],[(48+start)/2+i,35],[start+i,100]]
  const p={flag:ramp(flag,24),h:[[base+4,0],[base+7,3],[base+10,0]],
    w:[[base,0],[base+6,amp],[base+12,-amp/2],[base+18,amp/4],[base+24,0]]}
  if(!board) p.a=door(0)
  for(let i=0;i<9;i++) p['c'+i]=board?ramp(start+i*gap,8):door(i+1)
  for(let i=0;i<8;i++) p['e'+i]=ramp(base+3*i,24)
  for(let i=0;i<5;i++) p['s'+i]=ramp(base+delay+4*i,96)
  for(let i=0;i<7;i++) p['z'+i]=ramp(48+5*i,528-5*i)
  p.z0.unshift([24,0],[36,-5])
  p.z1.splice(1,0,[480,0],[484,2],[488,-2],[492,2],[496,-2],[500,0])
  return {frames:render(p),hand:[base+7,3]}
}
function goal(board,v,j){
  const first=k=>v[k].findIndex(x=>x>0)-1
  const start=board?first('c0'):v.a.indexOf(100)
  const base=board?first('c8'):start
  const gap=board?first('c1')-start:0
  const move=[0,board?0:24,0,0,12,0,-24][j]
  return expected(board,start+move,gap+(board&&j===1?6:0),
    first('s0')-base-(j===2?12:0),j===1?base+(board?48:24):first('flag'),
    Math.max(...v.w)*(j===3?.5:j===5?2:1))
}
function compare(before,after,want,board,j){
  const direct=[],missed=[],extra=[]
  assert.deepEqual(ids(after.frames),ids(want.frames))
  for(const k of ids(want.frames)){
    const values=want.frames[k]
    if(same(values,after.frames[k])) continue
    const primary=j===7|| (j===2?k==='s0':j===3||j===5?k==='w':board?(j===1?/^c[1-8]$/.test(k):k==='c0'):k==='a')
    if(primary) direct.push(k)
    else if(same(values,before.frames[k])) extra.push(k)
    else missed.push(k)
  }
  const kept=same(after.hand,want.hand)
  return {valid:true,requested:direct.length===0,direct,missed,extra,kept,pass:kept&&!(direct.length+missed.length+extra.length)}
}
const sorted=g=>({...g,direct:g.direct.toSorted(),missed:g.missed.toSorted(),extra:g.extra.toSorted()})
for(const phase of ['pilot','main']) for(const f of 'KPB'){
  let passed=0,finals=0,changes=0,chars=0,total=0
  for(const board of phase==='pilot'?[false]:[false,true]) for(let rep=1;rep<=(phase==='pilot'?1:4);rep++){
    const {rows}=scene(board,f)
    let before=actual(rows)
    assert(compare(before,before,expected(board,144,12,board?48:72,board?240:144,16),board,7).pass)
    for(let j=1;j<=6;j++){
      const file='results/'+phase+'/'+(board?'board':'port')+'-'+f+'-'+rep+'-'+j+'.json'
      const {attempts,grade}=JSON.parse(read(file))
      assert.equal(attempts.length,1)
      const [{raw,ms}]=attempts
      const ops=JSON.parse(raw)
      for(const op of ops){
        const [action,id,value]=op
        assert(action==='直す'&&op.length===3&&Object.hasOwn(rows,id))
        rows[id]=value
      }
      const after=actual(rows)
      const want=goal(board,before.frames,j)
      const check=compare(before,after,want,board,j)
      const {final,...saved}=grade
      assert.deepEqual({...check,changes:ops.length,chars:[...raw].length,ms},sorted(saved),file)
      if(!check.pass) console.log(file,ops.length,'手直し 実測/期待',after.hand,want.hand)
      // 次の依頼へ持ち越される失敗は初回の無変更だけ。
      assert(check.pass||j===6||(j===1&&!ops.length))
      if(j===6){
        const finish=expected(board,board?132:156,18,board?36:60,board?288:168,16)
        const result=compare(before,after,finish,board,7)
        assert.deepEqual(result,sorted(final),file)
        finals+=Number(result.pass)
      }
      before=after
      total++;passed+=Number(check.pass);changes+=ops.length;chars+=[...raw].length
    }
  }
  console.log(phase,f,{total,passed,finals,changes,chars})
}
