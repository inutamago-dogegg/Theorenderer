import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {spawn} from 'node:child_process'
import {createHash} from 'node:crypto'
import {compile,read,rules} from './motion.mjs'
import {scenes,flatten,score,test} from './cases.mjs'
import {publish} from './publish.mjs'

test()
const cli=process.argv[2]
const common='外部参照やツールを使わず、変更後のJSON全体だけを返す。形式・ID・対象・単位・fpsを維持。キーは時刻昇順、区間外は端値、既定は線形、to_next.easeは正規化三次ベジェ。by:handは対象に足す手の差分。'
const guide={
  beat:common+'beatsのatとキーatはコマ数、[節目ID,差]か[始,終,割合]も可。blocksはまとまり、correctionsは差分。followは差分込みのsourceをdelayコマ遅らせscale倍。末尾settleはframesの間にswings周期、amountから線形減衰する正弦波を加算。',
  keys:common+'tracksは各対象のキー列と手の差分列。notesは狙い。atは先頭からの絶対コマ数（小数可）、valueは対象の単位での値。時刻や値は各列に独立して記録し、他の列には自動反映されない。揺れや追従も通常のキー列で表す。必要なら一意のIDでキーを増やせる。'
}
function save(file,value){
  fs.writeFileSync(file+'.tmp',JSON.stringify(value,null,2))
  fs.renameSync(file+'.tmp',file)
}
fs.mkdirSync('results',{recursive:true})
const lock='results/inputs.json'
const input={criteria:rules,guide,scenes,keys:Object.values(scenes).map(flatten)}
const digest=createHash('sha256').update(JSON.stringify(input)).digest('hex')
if(fs.existsSync(lock)){
  if(read(lock).digest!==digest)throw Error('試験条件が保存時と異なります')
}else save(lock,{digest,...input})

async function ask(prompt){
  const cwd=fs.mkdtempSync(path.join(os.tmpdir(),'motion-'))
  const start=Date.now()
  try{
    const args=['exec','--sandbox','read-only','--ephemeral','--skip-git-repo-check','--color','never','-']
    const cmd=cli.toLowerCase().endsWith('.cmd')
    const child=spawn(cmd?'cmd.exe':cli,cmd?['/d','/c','codex.cmd',...args]:args,{cwd,windowsHide:true})
    let raw='',err=''
    child.stdout.setEncoding('utf8').on('data',s=>raw+=s)
    child.stderr.setEncoding('utf8').on('data',s=>err+=s)
    child.stdin.on('error',()=>{})
    child.stdin.end(prompt)
    const code=await new Promise((resolve,reject)=>{child.on('error',reject);child.on('close',resolve)})
    if(code!==0||!raw.trim())throw Error(/quota|usage limit|rate limit/i.test(err)?'利用枠で停止':'Codexの実行に失敗')
    const model=err.match(/^model:\s*([\w.-]+)\s*$/mi)?.[1]??'不明'
    const chars=[...raw].length
    raw=raw.replace(/(?:[a-z]:[\\/]|\/(?:Users|home)\/)[^"\r\n]*/gi,'[パス削除]')
      .replace(/(?:sk-[\w-]{10,}|Bearer\s+\S+|[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12})/gi,'[削除]')
      .replace(/((?:session[_ -]?id|api[_ -]?key|access_token|password)["' ]*[:=]["' ]*)[^"\s,}]+/gi,'$1[削除]')
    return {date:new Date().toISOString(),model,ms:Date.now()-start,chars,raw}
  }finally{fs.rmdirSync(cwd)}
}
function parse(raw,base){
  let d
  try{d=JSON.parse(raw)}catch{throw Error('JSON全体だけを返してください')}
  compile(d,base)
  return d
}
const rows=[]
function jobs(pilot){
  const all=[]
  for(let n=1;n<=(pilot?1:3);n++)for(const name of pilot?['gate']:Object.keys(scenes))
    for(const [i,r] of rules[name].entries())for(const format of (n+i)%2?['beat','keys']:['keys','beat']){
      const id=[pilot?'pilot':'main',name,i+1,format,n].join('-')
      all.push({id,name,i,r,format,n,pilot})
    }
  return all
}
const plan=[...jobs(true),...jobs(false)]
for(const j of plan){
  const file='results/'+j.id+'.json'
  if(fs.existsSync(file))rows.push(read(file))
}
function update(){
  publish(rows)
  console.log('予備 '+rows.filter(x=>x.pilot).length+'/6、本試験 '+rows.filter(x=>!x.pilot).length+'/72')
}
update()
async function execute(j){
  const {id,name,r,format}=j,original=scenes[name],base=format==='beat'?original:flatten(original)
  const prompt=[guide[format],JSON.stringify(base),r.ask].join('\n')
  const attempts=[]
  let edited,error
  for(let a=0;a<2;a++){
    const file='results/'+id+'-reply'+a+'.json'
    if(!fs.existsSync(file))save(file,await ask(a?prompt+'\n直前の返答と形式エラー\n'+attempts[0].raw+'\n'+error:prompt))
    const reply=read(file)
    attempts.push(reply)
    try{edited=parse(reply.raw,base);break}
    catch(e){error=e instanceof TypeError||e instanceof RangeError?'構造が不正':e.message;reply.error=error}
  }
  const result=edited?score(original,r,edited):{error,pass:r.open?undefined:false}
  const row={...j,...result,attempts:attempts.map(({raw,...meta})=>meta)}
  save('results/'+id+'.json',row)
  rows.push(row)
  console.log(id,JSON.stringify(result))
  update()
}
async function runPhase(pilot){
  const pending=plan.filter(j=>j.pilot===pilot&&!rows.some(x=>x.id===j.id))
  if(pending.length&&!cli)throw Error('codex.exe または codex.cmd が PATH にありません')
  let failure
  async function worker(){
    while(!failure && pending.length){
      try{await execute(pending.shift())}
      catch(e){failure??=e}
    }
  }
  await Promise.all(Array.from({length:3},worker))
  if(failure)throw failure
}
try{
  await runPhase(true)
  test()
  for(const x of rows.filter(x=>x.pilot)){
    if(!x.error && (x.r.open?x.pass!==undefined:x.pass!==(!x.miss.length&&!x.link.length&&!Object.keys(x.outside).length&&x.hand!==false)))throw Error('予備採点を要確認')
  }
  await runPhase(false)
}catch(e){
  console.error(e.message)
  process.exitCode=1
}
