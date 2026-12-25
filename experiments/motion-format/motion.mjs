import fs from 'node:fs'
import {isDeepStrictEqual as same} from 'node:util'
export const read = p => JSON.parse(fs.readFileSync(p,'utf8'))
export const rules = read('criteria.json')
export const frames = Array.from({length:rules.frames[1]+1},(_,i)=>i)
const num=Number.isFinite
const str=x=>typeof x==='string' && x.trim().length
function check(ok,msg){if(!ok) throw Error(msg)}
function fields(x,names){
  check(x && typeof x==='object' && !Array.isArray(x) && Object.keys(x).every(k=>names.split(' ').includes(k)),'欄が不正 '+names)
}
function curve(x,[a,b,c,d]){
  const bez=(t,p,q)=>3*t*(1-t)*((1-t)*p+t*q)+t**3
  let l=0,h=1
  for(let i=0;i<48;i++){
    const m=(l+h)/2
    if(bez(m,a,c)<x) l=m
    else h=m
  }
  return bez((l+h)/2,b,d)
}
export function compile(doc,base){
  const flat=doc.format==='keys/0'
  check(flat||doc.format==='theo.motion/0','format が不正')
  fields(doc,'format id name fps units '+(flat?'tracks notes':'beats blocks corrections'))
  check(doc.fps===30 && str(doc.name),'fps または名前が不正')
  if(base) for(const k of ['format','id','fps','units']) check(same(doc[k],base[k]),k+' を維持してください')
  const ids=new Set(), targets=new Map(), fixes=new Map(), times=new Map()
  function id(x){check(str(x)&&!ids.has(x),'ID が重複または不正');ids.add(x)}
  id(doc.id)
  const beats=flat?{}:doc.beats
  check(beats && typeof beats==='object'&&!Array.isArray(beats),'beats が不正')
  function beat(k){
    check(str(k)&&Object.hasOwn(beats,k),'節目がありません')
    if(!times.has(k)){
      times.set(k,null)
      times.set(k,time(beats[k].at))
    }
    check(num(times.get(k)),'節目が循環または非有限')
    return times.get(k)
  }
  function time(t){
    if(num(t)) return t
    check(!flat&&Array.isArray(t)&&num(t.at(-1)),'時刻が不正')
    if(t.length===2) return beat(t[0])+t[1]
    check(t.length===3&&t[2]>=0&&t[2]<=1,'割合が不正')
    return beat(t[0])+(beat(t[1])-beat(t[0]))*t[2]
  }
  for(const [k,v] of Object.entries(beats)){
    id(k);fields(v,'name at');check(str(v.name),'節目名が不正');beat(k)
  }
  const tracks=[]
  if(flat){
    check(Array.isArray(doc.notes)&&doc.notes.every(str)&&Array.isArray(doc.tracks),'notes または tracks が不正')
    tracks.push(...doc.tracks)
  }else{
    check(Array.isArray(doc.blocks)&&Array.isArray(doc.corrections),'blocks または corrections が不正')
    for(const b of doc.blocks){
      fields(b,'id name intent tracks');id(b.id)
      check(str(b.name)&&(b.intent===undefined||str(b.intent))&&Array.isArray(b.tracks)&&b.tracks.length,'まとまりが不正')
      tracks.push(...b.tracks)
    }
  }
  function keys(t){
    check(Array.isArray(t.keys)&&t.keys.length,'キーが必要')
    let prev=-Infinity
    const list=t.keys.map((k,i)=>{
      fields(k,'id at value to_next');id(k.id)
      const at=time(k.at)
      check(num(at)&&at>prev&&num(k.value),'キー時刻の昇順または値が不正')
      prev=at
      const s=k.to_next
      if(s!==undefined){
        if(s?.ease){
          fields(s,'ease')
          check(i<t.keys.length-1&&Array.isArray(s.ease)&&s.ease.length===4&&s.ease.every(num)&&[s.ease[0],s.ease[2]].every(x=>x>=0&&x<=1),'ease が不正')
        }else{
          fields(s,'shape amount swings frames')
          check(!flat&&i===t.keys.length-1&&s.shape==='settle'&&num(s.amount)&&Number.isInteger(s.swings)&&s.swings>0&&num(s.frames)&&s.frames>0,'settle が不正')
        }
      }
      return {...k,at}
    })
    return list
  }
  for(const t of [...tracks,...(flat?[]:doc.corrections)]){
    fields(t,flat?'id target keys by':'id target keys follow by');id(t.id)
    check(str(t.target),'対象が不正')
    if(t.by!==undefined||(!flat&&doc.corrections.includes(t))){
      check(t.by==='hand'&&!t.follow&&!fixes.has(t.target)&&(flat||doc.corrections.includes(t)),'手直しが不正')
      fixes.set(t.target,keys(t))
    }else{
      check(!targets.has(t.target),'対象が重複')
      if('follow' in t){
        const f=t.follow
        fields(f,'source delay scale')
        check(!('keys' in t)&&str(f.source)&&num(f.delay)&&num(f.scale),'追従が不正')
        targets.set(t.target,f)
      }else targets.set(t.target,keys(t))
    }
  }
  const names=[...targets.keys()]
  check(names.length&&[...fixes.keys()].every(k=>targets.has(k)),'対象がありません')
  if(doc.units!==undefined) check(Object.keys(doc.units).length===names.length&&names.every(k=>Object.hasOwn(doc.units,k)&&str(doc.units[k])),'対象と単位が不一致')
  for(let k of names){
    const seen=new Set()
    while(!Array.isArray(targets.get(k))){
      check(targets.has(k)&&!seen.has(k),'追従先がないか循環')
      seen.add(k);k=targets.get(k).source
    }
  }
  function sample(list,t){
    let i=0
    while(i+1<list.length&&list[i+1].at<=t)i++
    const a=list[i],b=list[i+1],s=a.to_next
    if(t<=a.at)return a.value
    if(!b){
      if(!s||t>=a.at+s.frames)return a.value
      const u=(t-a.at)/s.frames
      return a.value+s.amount*(1-u)*Math.sin(2*Math.PI*s.swings*u)
    }
    const u=(t-a.at)/(b.at-a.at)
    return a.value+(b.value-a.value)*(s?curve(u,s.ease):u)
  }
  function value(k,t,hand=true){
    const a=targets.get(k)
    const v=Array.isArray(a)?sample(a,t):value(a.source,t-a.delay)*a.scale
    const result=v+(hand&&fixes.has(k)?sample(fixes.get(k),t):0)
    check(num(result),'計算結果が非有限')
    return result
  }
  const data=Object.fromEntries(names.map(k=>[k,frames.map(t=>value(k,t))]))
  return {data,targets,fixes,value,times}
}
