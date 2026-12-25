import {compile,read,rules,frames} from './motion.mjs'
import assert from 'node:assert/strict'
const gate=read('../../docs/examples/motion-gate.json')
gate.units={'gate_01.progress':'扉の開度（比率）','gear_42.rotation':'歯車（度）'}
const line=(target,points)=>({id:'t'+target,target,keys:points.map(([at,value],i)=>({id:target+i,at,value}))})
const span=values=>values.map((v,i)=>[['start','stop',i/(values.length-1)],v])
function scene(id,name,intent,tracks,beats={start:{name:'開始',at:15},stop:{name:'停止',at:['start',60]}}){
  return {format:gate.format,id,name,fps:30,beats,blocks:[{id:'group',name,intent,tracks}],corrections:[],
    units:Object.fromEntries(tracks.map(t=>[t.target,id==='letters'?'不透明度（比率）':id==='walk'&&t.target!=='腰'?'高さ（px）':'横位置（px）']))}
}
const chars=[...'アイウエ']
export const scenes={gate,
  walk:scene('walk','歩いて止まる','腰が進み両足が交互に上がる',[
    line('腰',span([0,160])),line('左足',span([0,25,0,0,0,25,0,0,0])),line('右足',span([0,0,0,25,0,0,0,25,0]))]),
  letters:scene('letters','順に現れる文字','等間隔に一文字ずつ現れる',chars.map((c,i)=>line(c,[[['b'+i,0],0],[['b'+i,10],1]])),
    Object.fromEntries(chars.map((c,i)=>['b'+i,{name:c+'登場',at:i?['b'+(i-1),9]:15}]))),
  camera:scene('camera','カメラの移動','注視点が少し遅れて同じ道を通る',[line('カメラ',span([0,30,150,180])),{id:'aim',target:'注視点',follow:{source:'カメラ',scale:1,delay:6}}])
}
export function flatten(doc){
  const m=compile(doc),{id,name,fps,units}=doc
  const tracks=Array.from(m.targets,([target,a])=>{
    if(!Array.isArray(a)){
      const source=m.targets.get(a.source)
      const points=source.map(k=>[k.at+a.delay,k.value*a.scale])
      const last=source.at(-1)
      if(last.to_next?.shape) for(let i=1;i<=last.to_next.frames;i++){
        const t=last.at+a.delay+i
        points.push([t,+m.value(target,t).toFixed(8)])
      }
      const track=line(target,points)
      source.forEach((k,i)=>{if(k.to_next?.ease)track.keys[i].to_next=k.to_next})
      return track
    }
    const keys=structuredClone(a),last=keys.at(-1)
    if(last.to_next?.shape){
      for(let i=1;i<=last.to_next.frames;i++)keys.push({id:'s'+i,at:last.at+i,value:+m.value(target,last.at+i,false).toFixed(8)})
      delete last.to_next
    }
    return {id:'t'+target,target,keys}
  })
  for(const [target,keys] of m.fixes)tracks.push({id:'fix_1',target,keys,by:'hand'})
  return {format:'keys/0',id,name,fps,units,notes:doc.blocks.flatMap(b=>[b.name,b.intent].filter(Boolean)),tracks}
}
export function reference(original,r){
  const d=structuredClone(original),tracks=d.blocks.flatMap(b=>b.tracks)
  const t=tracks.find(t=>t.target===r.main[0])
  if(r.beat)d.beats[r.beat].at[1]=r.offset
  if(r.delay)t.follow.delay=r.delay
  if(r.scale)for(const k of t.keys)k.value*=r.scale
  if(r.interval)for(const b of Object.values(d.beats).slice(1))b.at[1]=r.interval
  if(r.duration)t.keys[1].at[1]=r.duration
  return d
}
const far=(a,b)=>Math.abs(a-b)>rules.epsilon
export function score(original,r,edited){
  const before=compile(original),after=compile(edited),goal=compile(reference(original,r))
  const changes={},miss=[],link=[],outside={}
  for(const [k,values] of Object.entries(before.data)){
    const requested=r.main.includes(k)||r.linked?.includes(k)
    let total=0,count=0
    for(const i of frames){
      const x=values[i],y=after.data[k][i],z=goal.data[k][i]
      total+=Math.abs(y-x)
      if(far(x,y)&&(!requested||(!r.open&&!far(x,z))))count++
      if(!r.open&&requested&&far(y,z)){
        const errors=r.main.includes(k)?miss:link
        if(!errors.some(e=>e.target===k))errors.push({target:k,frame:i,expected:z,actual:y})
      }
    }
    changes[k]=total/frames.length
    if(count)outside[k]=count
  }
  if(r.open)return {changes,outside}
  const hand=r.hand?[...goal.fixes].every(([k,list])=>{
    const a=after.fixes.get(k)
    return a?.length===list.length&&list.every((v,i)=>!far(v.at,a[i].at)&&!far(v.value,a[i].value))
  }):undefined
  return {changes,outside,miss,link,hand,pass:!miss.length&&!link.length&&!Object.keys(outside).length&&hand!==false}
}
export function test(){
  for(const [name,d] of Object.entries(scenes)){
    const a=compile(d),b=compile(flatten(d))
    for(const k in a.data)for(const i of frames)assert(!far(a.data[k][i],b.data[k][i]),name+k+i)
    for(const r of rules[name]){
      assert.equal(score(d,r,d).pass,r.open?undefined:false)
      const goal=reference(d,r)
      for(const x of [goal,flatten(goal)])assert.equal(score(d,r,x).pass,r.open?undefined:true)
    }
  }
  for(const [d,mid,end] of [[gate,62.4,84],[reference(gate,rules.gate[0]),73.2,102]]){
    const m=compile(d)
    assert(Math.abs(m.targets.get('gate_01.progress')[1].at-mid)<1e-10)
    assert.equal(m.times.get('stop'),end)
  }
  for(const mutate of [d=>d.beats.start.at=['stop',1],d=>delete d.beats.stop,d=>d.blocks.pop(),
    d=>d.blocks[1].tracks[0].follow.source='?',d=>d.blocks[0].id='k1',d=>d.format='?',d=>d.corrections[0].target='?']){
    const d=structuredClone(gate);mutate(d);assert.throws(()=>compile(d))
  }
  const r=rules.gate[0],d=reference(gate,r)
  d.blocks[1].tracks[0].follow.delay++
  assert.equal(score(gate,r,d).link.length,1)
  d.corrections=[]
  assert.equal(score(gate,r,d).hand,false)
  console.log('4題材の全151コマ、時刻、異常入力、採点を確認')
}
