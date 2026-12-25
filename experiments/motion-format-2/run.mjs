import fs from 'node:fs'
import path from 'node:path'
import os from 'node:os'
import {spawn} from 'node:child_process'
import {fileURLToPath} from 'node:url'
import {createHash} from 'node:crypto'
import assert from 'node:assert/strict'
import {scene,expand,apply,prompt,score,verify,rules} from './motion.mjs'

const root=path.dirname(fileURLToPath(import.meta.url))
const output=path.join(root,'results')
const json=JSON.stringify
const read=file=>JSON.parse(fs.readFileSync(file,'utf8'))
function save(file,value){
  fs.writeFileSync(file+'.tmp',typeof value==='string'?value:json(value,null,2))
  fs.renameSync(file+'.tmp',file)
}
const formats=['K','P','B']
const boards=[false,true]
const label=b=>b?'掲示板':'港'
const fingerprint=createHash('sha256').update(json([rules,boards.flatMap(b=>formats.map(f=>{const s=scene(b,f);return [s,prompt(s,0)]}))])).digest('hex')
function clean(s){
  return s.replace(/(?:[a-z]:[\\/]+|\/(?:home|Users)\/)[^"\r\n]*/gi,'[パス]')
    .replace(/[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}|sk-[\w-]+|Bearer\s+\S+|(?:session[_ -]?id|api[_ -]?key|token)["' :=]+[\w.-]+/gi,'[非公開]')
}
async function ask(input){
  const cwd=fs.mkdtempSync(path.join(os.tmpdir(),'motion2-'))
  const start=Date.now()
  try{
    const args=['exec','--sandbox','read-only','--ephemeral','--skip-git-repo-check','--color','never','-']
    const shim=process.platform==='win32'&&!process.env.PATH.split(';').some(p=>p&&fs.existsSync(path.join(p,'codex.exe')))
    return await new Promise((resolve,reject)=>{
      const child=spawn(shim?'cmd.exe':'codex',shim?['/d','/c','codex.cmd',...args]:args,{cwd,windowsHide:true,stdio:['pipe','pipe','ignore']})
      let raw=''
      child.stdout.setEncoding('utf8').on('data',chunk=>raw+=chunk)
      child.on('error',()=>reject(Error('Codex CLI を起動できません')))
      child.stdin.on('error',()=>{})
      child.stdin.end(input)
      child.on('close',code=>{
        if(code!==0||!raw.trim()) return reject(Error('Codex実行失敗。PATH、ログインと利用枠を確認し、同じコマンドで再開してください'))
        resolve({raw:clean(raw),chars:[...raw].length,ms:Date.now()-start})
      })
    })
  }finally{fs.rmdirSync(cwd)}
}

async function series(dir,board,f,rep,call){
  const initial=scene(board,f)
  let s=initial
  const steps=[]
  for(let j=0;j<6;j++){
    const file=path.join(dir,(board?'board':'port')+'-'+f+'-'+rep+'-'+(j+1)+'.json')
    const record=fs.existsSync(file)?read(file):{attempts:[]}
    const before=expand(s)
    let valid=false,changes=0,feedback=''
    for(let i=0;i<2;i++){
      if(!record.attempts[i]){
        record.attempts.push(await call(prompt(s,j)+feedback))
        save(file,record)
      }
      const attempt=record.attempts[i]
      try{
        const next=apply(s,attempt.raw)
        changes=JSON.parse(attempt.raw).length
        s=next
        valid=true
        break
      }catch(e){
        attempt.error=e.message
        feedback='\n前の提出：'+attempt.raw+'\n適用エラー：'+e.message+'。元の状態から変更一覧を一度だけ再提出。'
        save(file,record)
      }
    }
    const sum=k=>record.attempts.reduce((n,a)=>n+a[k],0)
    const grade={...score(before,expand(s),board,j,valid),changes,chars:sum('chars'),ms:sum('ms')}
    if(j===5) grade.final=score(expand(initial),expand(s),board,6)
    save(file,{attempts:record.attempts,grade})
    steps.push({board,f,rep,j,...grade})
  }
  return steps
}

async function phase(dir,pilot,call){
  fs.mkdirSync(dir,{recursive:true})
  const queue=[]
  for(const board of pilot?[false]:boards)
    for(let rep=1;rep<=(pilot?1:4);rep++)
      for(const f of formats) queue.push([board,f,rep])
  const result=[]
  let failure
  async function worker(){
    while(queue.length&&!failure){
      const task=queue.shift()
      try{result.push(...await series(dir,...task,call))}
      catch(e){failure=e}
    }
  }
  await Promise.all([worker(),worker(),worker()])
  if(failure) throw failure
  return result.sort((a,b)=>a.board-b.board||a.rep-b.rep||a.j-b.j||a.f.localeCompare(b.f))
}

function report(rows){
  const count=a=>a.filter(r=>r.pass).length
  const lines=['# 動きの形式比較（本試験のみ）','|題材・形式|合格/24|連動漏れ|依頼外|手直し保持|最終一致/4|平均変更数・文字数・秒|','|---|---:|---:|---:|---:|---:|---|']
  for(const b of boards) for(const f of formats){
    const a=rows.filter(r=>r.board===b&&r.f===f)
    const sum=fn=>a.reduce((n,r)=>n+fn(r),0)
    lines.push('|'+label(b)+f+'|'+[count(a),sum(r=>r.missed.length),sum(r=>r.extra.length),sum(r=>+r.kept),sum(r=>+!!r.final?.pass),['changes','chars','ms'].map(k=>(sum(r=>r[k])/24/(k==='ms'?1000:1)).toFixed(1)).join('・')].join('|')+'|')
  }
  lines.push('','|各順の合格/8|1|2|3|4|5|6|','|---|---|---|---|---|---|---|')
  for(const f of formats) lines.push('|'+f+'|'+Array.from({length:6},(_,j)=>count(rows.filter(r=>r.f===f&&r.j===j))).join('|')+'|')
  const failures=rows.filter(r=>!r.pass)
  lines.push('',failures.length?'失敗例　'+failures.slice(0,2).map(r=>{
    const s=scene(r.board,r.f)
    return label(r.board)+r.f+'第'+r.rep+'組'+(r.j+1)+'件目「'+s.requests[r.j]+'」'+(!r.valid?'再提出も適用不可':!r.kept?'手直し消失・変化':(r.direct.length?'主対象':r.missed.length?'連動漏れ':'依頼外')+' '+s.names[[...r.direct,...r.missed,...r.extra][0]])
  }).join('。'):'依頼単位の失敗なし。')
  const comparisons=[]
  for(const [a,b,what] of [['K','P','部品追加'],['P','B','節目などの一括追加']]){
    const delta=count(rows.filter(r=>r.f===b))-count(rows.filter(r=>r.f===a))
    comparisons.push(a+'→'+b+'（'+what+'）の合格数は48件中'+(delta===0?'同じ':Math.abs(delta)+'件'+(delta>0?'増':'減'))+'。')
  }
  lines.push('- '+comparisons.join(' '))
  lines.push('- 2題材の連続編集での観測。個々の機能の因果効果、別作品での優劣や見た目は判断できない。')
  lines.push('- 初期説明に船・字幕の間隔変更や旗・星印の固定が反映されず、依頼履歴も欠けていたため中断。旧予備18件、本試験9件を無効として集計から除外。全形式に古い順の依頼原文と後の依頼を優先する指示を追加し、予備だけで停止できるようにした。採点条件は変更なし。')
  return lines.join('\n')
}

async function run(dir,call,pilotOnly=false){
  fs.mkdirSync(dir,{recursive:true})
  const lock=path.join(dir,'running')
  if(fs.existsSync(lock)){
    try{process.kill(Number(fs.readFileSync(lock,'utf8')),0);throw Error('既に実行中')}
    catch(e){if(e.code!=='ESRCH') throw e}
    fs.unlinkSync(lock)
  }
  fs.writeFileSync(lock,String(process.pid),{flag:'wx'})
  try{
    const stamp=path.join(dir,'conditions.json')
    if(fs.existsSync(stamp)) assert.equal(read(stamp).fingerprint,fingerprint,'題材・条件の変更を検出')
    else save(stamp,{fingerprint,rules})
    console.log('予備18件')
    const pilot=path.join(dir,'pilot')
    const first=await phase(pilot,true,call)
    assert.equal(first.length,18)
    assert.deepEqual(await phase(pilot,true,()=>{throw Error('予備記録不足')}),first)
    if(pilotOnly){
      console.log('予備18件の再採点一致。予備のみで終了します')
      return
    }
    console.log('予備再採点一致。本試験144件')
    const rows=await phase(path.join(dir,'main'),false,call)
    assert.equal(rows.length,144)
    return report(rows)
  }finally{fs.unlinkSync(lock)}
}

verify()
if(process.argv[2]==='--check'){
  for(const b of boards) for(const f of formats){
    const s=scene(b,f)
    for(let j=0;j<6;j++){
      assert.deepEqual(prompt(s,j).split('\n').slice(2),[
        'これまでに済んだ依頼(古い順。説明文と食い違うときは、後の依頼を優先する)',
        ...s.requests.slice(0,j),'依頼：'+s.requests[j]
      ])
    }
  }
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'motion-check-'))
  try{
    let active=0,peak=0,calls=0
    const mock=async input=>{
      calls++
      peak=Math.max(peak,++active)
      await new Promise(resolve=>setImmediate(resolve))
      active--
      return {raw:input.includes('適用エラー')?'[]':'?',chars:1,ms:1}
    }
    assert.equal(await run(tmp,mock,true),undefined)
    assert.equal(calls,36)
    assert(!fs.existsSync(path.join(tmp,'main')))
    assert.equal(peak,3)
    peak=0
    const result=await run(tmp,mock)
    assert.match(result,/旧予備18件、本試験9件を無効/)
    assert.equal(peak,3)
    assert.equal(calls,324)
    assert(result.split('\n').length<=20)
    assert.equal(await run(tmp,()=>{throw Error('再開時の重複')}),result)
    console.log('模擬検証合格')
  }finally{fs.rmSync(tmp,{recursive:true,force:true})}
}else if(process.argv.length===3&&process.argv[2]==='--pilot'){
  await run(output,ask,true)
}else if(process.argv.length===2){
  const summary=await run(output,ask)
  const file=path.join(root,'REPORT.md')
  if(fs.existsSync(file)) console.log('集計完了。既存の REPORT.md は保持しました')
  else save(file,summary)
}else throw Error('引数は --pilot または --check のみ')
