import fs from 'node:fs'
import assert from 'node:assert/strict'
export const rules=JSON.parse(fs.readFileSync(new URL('./criteria.json',import.meta.url)))
const frames=Array.from({length:rules.lastFrame+1},(_,i)=>i)
const check=(ok,msg)=>{if(!ok) throw Error(msg)}
const number=x=>Number.isFinite(x)&&Math.abs(x)<=100000
const keys=o=>Object.keys(o)
const formats=['K','P','B']

export function scene(board,f){
  const B=f==='B', K=f==='K', rows={}, names={}, groups={}
  const main=board?'先頭文字':'扉', flag=board?'星印':'旗', ship=board?'字幕':'船'
  const requests=[
    board?'点灯の間隔を各文字間で6コマ広げて':'扉が止まるのを1秒遅くして',
    ship+'の出始めを12コマ早めて',
    '着地の揺れ幅を半分にして',
    (board?'先頭文字の点灯':'扉の停止')+'を12コマ遅くして。'+flag+'だけは今の時刻のままにして',
    '手で付けたところは残して、着地の揺れ幅を2倍にして',
    board?'先頭文字の点灯を1秒早めて':'扉が止まるのを1秒早くして'
  ]
  const beats={start:48,end:144,exit:board?288:216}
  if(B) Object.assign(rows,{start:48,end:board?144:['start',96],exit:['end',board?144:72],full:100})
  function track(id,name,group,points){
    names[id]=name
    ;(groups[group]??=[]).push(id)
    points.forEach(([t,v],i)=>rows[id+'.'+i]=[B?t:resolve(t,beats),B&&v===100?'full':v])
  }
  const ramp=(id,name,g,t,d=24)=>track(id,name,g,[[t,0],[[t[0],t[1]+d],100]])
  if(!board) track('a',main,'開門',[['start',0],[['start','end',0.5],35],['end',100]])
  for(let i=0;i<9;i++){
    const id='c'+i, name=board?(i+1)+'文字目の輝度':['左歯車','右歯車','鎖','滑車','扉の影','反射','油圧計','橋','重り'][i]
    if(board){
      if(B&&i) rows['beat'+i]=[i===1?'end':'beat'+(i-1),12]
      beats['beat'+i]=144+12*i
      ramp(id,name,'点灯',[i?'beat'+i:'end',0],8)
    }else if(K) track(id,name,'追従',[[48+i+1,0],[96+i+1,35],[144+i+1,100]])
    else {track(id,name,'追従',[]); rows[id+'.follow']=['a',i+1,1]}
  }
  const last=board?'beat8':'end'
  if(board&&B) rows.exit=['beat8',48]
  ramp('flag',flag,'合図',[last,0])
  const cues=board?'枠光 背景光 音の合図 紙吹雪 ロゴ 文字影 カメラ 寄り光':'水しぶき 光 音の合図 白波 文字 灯台 カメラ 水面'
  cues.split(' ').forEach((n,i)=>ramp('e'+i,n,'合図',[last,i*3]))
  const wave=[0,16,-8,4,0]
  track('w','着地の揺れ','合図',K?wave.map((v,i)=>[[last,6*i],v]):[])
  if(!K) rows['w.wave']=[[last,0],16,6,3]
  if(f==='P') rows['w.wave'][0]=beats[last]
  // KとPでは手直しを含む独立した値。Bではゼロの基準に加算する。
  track('h','手描きの光量補正','合図',[ [[last,4],0],[[last,7],3],[[last,10],0] ])
  if(B) rows['h.base']=[0,0]
  const tail=board?'字幕 下線 英訳 縁取り 反射':'船 船影 航跡 帆 波紋'
  tail.split(' ').forEach((n,i)=>ramp('s'+i,n,'出発',['exit',i*4],96))
  const ambient=board?'時計 秒針 雲 通行人 車 街灯 空':'雲 鳥 霧 潮位 太陽 遠景 ブイ'
  ambient.split(' ').forEach((n,i)=>ramp('z'+i,n,'背景',[ 'start',i*5],528-i*5))
  if(B){
    // 溜めと一定の震えも同じ折れ線に展開する。
    rows['z0.pre']=[24,12,5]
    rows['z1.shake']=[480,2,4,4]
  }else{
    rows['z0.p']=[24,0];rows['z0.q']=[36,-5]
    for(let j=0;j<=5;j++) rows['z1.v'+j]=[480+4*j,j===0||j===5?0:j%2?2:-2]
  }
  const intent=(board?'一文字ずつ看板を灯す。c0が先頭、c1〜8は順に12コマ間隔。間隔変更時は先頭固定。各点灯は開始から8コマ。基準は最後の文字の点灯開始。':
    '重い門が開いて航路が通じる。aの開始固定、中間は常に時間の50%。c0〜8は順に1〜9コマ遅れてaの全軌道を等倍で追う。基準は扉の停止。')+
    '基準からflagは同時、e0〜7は順に0,3,…21コマ後、wは同時に始まる減衰、hは4,7,10コマ後の手描き補正。s0は基準の'+(board?48:72)+'コマ後、s1〜4はs0から順に4,8,12,16コマ後。明示変更した間隔や遅れは以後も維持。時刻を残す指定は以後も独立。各動作の長さ・形と背景zは指定がなければ維持。揺れ幅はwの全振幅だけ。'
  return {board,f,rows,names,groups,intent,requests}
}

function resolve(t,r,seen=[]){
  if(number(t)) return t
  const ref=id=>{
    check(typeof id==='string'&&/^(start|end|exit|beat[1-8])$/.test(id)&&!seen.includes(id),'節目の参照先または循環')
    return resolve(r[id],r,[...seen,id])
  }
  if(typeof t==='string') return ref(t)
  check(Array.isArray(t),'時刻の形式')
  if(t.length===2&&number(t[1])) return ref(t[0])+t[1]
  check(t.length===3&&number(t[2])&&t[2]>=0&&t[2]<=1,'節目間の割合')
  return ref(t[0])*(1-t[2])+ref(t[1])*t[2]
}
export function expand(s){
  const {rows:r,names,f}=s, out=Object.fromEntries(keys(names).map(id=>[id,[]]))
  const time=t=>{check(f==='B'||number(t),'絶対時刻が必要');return resolve(t,r)}
  for(const [id,row] of Object.entries(r)){
    const [k,i]=id.split('.')
    if(!i){check(number(k==='full'?row:time(k)),id+'の値');continue}
    check(Array.isArray(row),id+'は配列')
    const [t,v,d,n]=row
    const put=(x,y,label=id)=>{check(number(x)&&number(y),id+'の数値');out[k].push({x,y,id:label})}
    if(i==='follow'){
      check(t==='a'&&number(v)&&number(d)&&row.length===3,id+'の追従')
      continue
    }
    const x=time(t)
    if(i==='wave'||i==='shake'||i==='pre'){
      check(number(v)&&number(d)&&row.length===(i==='pre'?3:4),id+'の部品')
      if(i==='pre'){check(v>0,id+'の間隔');put(x,0);put(x+v,-d);continue}
      check(d>0&&Number.isInteger(n)&&n>=1&&n<=32,id+'の間隔か回数')
      for(let j=0;j<=n+1;j++) put(x+j*d,j===0||j===n+1?0:v*(i==='wave'?-.5:-1)**(j-1))
    }else{
      check(row.length===2,id+'のキー長')
      if(i==='base'){check(x===0&&v===0,'補正の基準は固定');continue}
      put(x,f==='B'&&v==='full'?r.full:v)
    }
  }
  for(const k of keys(out)){
    const follow=r[k+'.follow']
    if(follow) out[k]=out.a.map(p=>({...p,x:p.x+follow[1],y:p.y*follow[2]}))
    out[k].sort((a,b)=>a.x-b.x)
    check(out[k].length&&out[k].every(({x,y},i)=>Number.isFinite(y)&&x>=0&&x<=576&&(!i||x>out[k][i-1].x)),k+'の空列、時刻重複または範囲外')
  }
  return out
}

export function apply(s,raw){
  let ops
  try{ops=JSON.parse(raw)}catch{throw Error('JSON配列だけを返す')}
  check(Array.isArray(ops),'操作一覧は配列')
  const rows={...s.rows}
  for(const op of ops){
    check(Array.isArray(op),'各操作は配列')
    const [action,id,value]=op
    check(typeof id==='string'&&op.length===(action==='消す'?2:3),'操作の長さかID')
    const exists=Object.hasOwn(rows,id)
    if(action==='直す') check(exists,'未知のID')
    else{
      check(/^(?:flag|[a-z]\d*)\.(\d+|[pq]|v\d+)$/.test(id)&&Object.hasOwn(s.names,id.split('.')[0])&&!s.rows[id.split('.')[0]+'.follow']&&!s.rows[id.split('.')[0]+'.wave'],'通常キーのIDが必要')
      check(action==='足す'?!exists:action==='消す'&&exists,'操作名またはIDの有無')
    }
    if(action==='消す') delete rows[id]
    else rows[id]=value
  }
  const next={...s,rows}
  expand(next)
  return next
}

export function prompt(s,j){
  const common='ツール不要。変更だけをJSON配列で返す。例 [["直す","z2.1",[576,90]],["足す","z2.9",[300,40]],["消す","z2.0"]]。直すは既存行を丸ごと置換。足す・消すは通常キーのみ、IDは対象ID.数字（既存のp,q,v数字も可）、追加は新ID。各対象1キー以上、同時刻不可。キーは[時刻,値]、直線補間、外側は端値。通常キーは最終状態で検査。全数値は有限で絶対値10万以下、節目も展開後絶対値10万以下、時刻は小数可、展開後0〜576、毎秒24コマ。h.1は手で付けた。'
  const parts='follow=[元a,遅れ,倍率]、wave=[開始,振幅,間隔,山数]は0から交互に-0.5倍ずつ減衰し最後に0。followとwaveにキー追加不可。間隔は正、山数は整数1〜32。'
  const desc={
    K:'全て絶対コマと数値。部品なし。追従は元の各キーに遅れを加えた独立キー。揺れも0から交互に-0.5倍ずつ減衰し最後に0となる独立キー。時刻や振幅の変更時は必要な各点を個別に指定。値だけの変更では時刻を、時刻だけの変更では値を保つ。キーはID順によらず時刻で並ぶ。省略した行はそのまま残る。複数行は一つの配列に列挙する。背景の溜めと震えも普通のキーで表現。',
    P:'全て絶対コマと数値。'+parts+'追従先は元の動きに自動連動。他の時刻は独立で必要な各点を個別に指定。キーは時刻順。省略行はそのまま。複数行は一つの配列に列挙。背景の溜めと震えは普通のキー。',
    B:parts+'時刻は数値、節目ID、[節目ID,差]、[節目ID,節目ID,割合0〜1]。節目も同様、循環不可。fullは数値状態。hは固定baseに加算。pre=[開始,正間隔,深さ]で0→負、shakeはwave同形で等振幅。'
  }
  const history=['これまでに済んだ依頼(古い順。説明文と食い違うときは、後の依頼を優先する)',...s.requests.slice(0,j)]
  return [common+desc[s.f],JSON.stringify({狙い:s.intent,まとまり:s.groups,対象:s.names,行:s.rows}),...history,'依頼：'+s.requests[j]].join('\n')
}

// 形式別の参照をすべて解いた後で、今回必要な移動量だけを加える。
export function target(before,board,j){
  const out=structuredClone(before)
  for(const [k,points] of Object.entries(out)){
    if(k.startsWith('z')) continue
    for(const p of points){
      if(j===1){if(k.startsWith('s')) p.x-=12;continue}
      if(j===2||j===4){if(k==='w') p.y*=j===2?.5:2;continue}
      if(k==='flag'&&j>=3) continue
      const delta=j===0?24:j===3?12:-24
      if(board) p.x+=j===0?6*(k.startsWith('c')?Number(k[1]):8):delta
      else if(k==='a'||k.startsWith('c')){
        const first=before[k][0].x, span=before[k].at(-1).x-first
        p.x+=span?delta*(p.x-first)/span:0
      }else p.x+=delta
    }
  }
  return out
}
function sample(points){
  let i=0
  return frames.map(t=>{
    while(i+1<points.length&&points[i+1].x<=t)i++
    const a=points[i],b=points[i+1]
    return !b||t<=a.x?a.y:a.y+(b.y-a.y)*(t-a.x)/(b.x-a.x)
  })
}
const same=(a,b)=>a.every((v,i)=>Math.abs(v-b[i])<=rules.tolerance)
export function score(before,after,board,j,valid=true){
  const final=j===6
  const expected=final?[0,1,2,3,4,5].reduce((v,i)=>target(v,board,i),before):target(before,board,j)
  const missed=[],extra=[],direct=[]
  for(const k of keys(before)){
    const goal=sample(expected[k])
    if(same(goal,sample(after[k]))) continue
    const main=final|| (j===1?k==='s0':j===2||j===4?k==='w':board?(j===0?/^c[1-8]$/.test(k):k==='c0'):k==='a')
    ;(main?direct:same(goal,sample(before[k]))?extra:missed).push(k)
  }
  const hand=v=>v.h.find(p=>p.id==='h.1')
  const a=hand(expected), b=hand(after)
  const kept=!a||!!b&&same([a.x,a.y],[b.x,b.y])
  return {valid,requested:!direct.length,direct,missed,extra,kept,pass:valid&&kept&&!direct.length&&!missed.length&&!extra.length}
}
export function verify(){
  for(const board of [false,true]){
    // 正解計算とは独立に節目と部品を編集し、例外の固定も次の操作まで確認する。
    let edited=scene(board,'B')
    const original=expand(edited)
    const changes=[
      board?Object.fromEntries(Array.from({length:8},(_,i)=>['beat'+(i+1),[i?'beat'+i:'end',18]])):{end:['start',120]},
      {exit:board?['beat8',36]:['end',60]},
      {'w.wave':[[board?'beat8':'end',0],8,6,3]},
      {end:board?156:['start',132],'flag.0':[board?288:168,0],'flag.1':[board?312:192,'full']},
      {'w.wave':[[board?'beat8':'end',0],16,6,3]},
      {end:board?132:['start',108]}
    ]
    for(const [j,rows] of changes.entries()){
      const before=expand(edited)
      edited=apply(edited,JSON.stringify(Object.entries(rows).map(([id,row])=>['直す',id,row])))
      const grade=score(before,expand(edited),board,j)
      assert(grade.pass,JSON.stringify(grade))
    }
    assert(score(original,expand(edited),board,6).pass)
    const base=expand(scene(board,'K'))
    assert(keys(base).length>=30)
    for(const f of formats){
      const s=scene(board,f), data=expand(s)
      for(const k of keys(base)) assert(same(sample(base[k]),sample(data[k])),k)
      let v=data
      for(let j=0;j<6;j++){
        const next=target(v,board,j)
        assert(score(v,next,board,j).pass)
        assert(!score(v,v,board,j).pass)
        v=next
      }
      assert(score(data,v,board,6).pass)
      assert.throws(()=>apply(s,'[["直す","未知",1]]'))
    }
  }
}
