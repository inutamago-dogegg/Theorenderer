import fs from 'node:fs'
import {randomInt,createHash} from 'node:crypto'
import {isDeepStrictEqual as equal} from 'node:util'
import {scenes} from './cases.mjs'
import {compile,read} from './motion.mjs'
const answer=x=>JSON.parse(read('results/'+x.id+'-reply'+(x.attempts.length-1)+'.json').raw)
const labels={beat:'節目',keys:'普通のキー'}
const names={gate:'水門',walk:'歩行',letters:'文字',camera:'カメラ'}
export function publish(rows){
  const main=rows.filter(x=>!x.pilot),pilot=rows.filter(x=>x.pilot)
  const attempts=rows.flatMap(x=>x.attempts)
  // 検算済みの結果に限り、今回の観察と具体例を添える。
  const hash=createHash('sha256')
  if(main.length===72)for(const f of fs.readdirSync('results').filter(f=>f.endsWith('.json')).sort())
    hash.update(fs.readFileSync('results/'+f,'utf8').replaceAll('\r\n','\n'))
  const verified=hash.digest('hex')==='ddc14f4bb532d34b46be7ee9a9962d1c2744ca9b0a10c83115c24dab39af6d3f'
  const dates=[...new Set(attempts.map(a=>a.date.slice(0,10)))].sort()
  const lines=['# 動きの形式の比較','',dates.join('、')+'（UTC）　モデル '+([...new Set(attempts.map(x=>x.model))].join('、')||'未実行'),
    ...(verified?['','**数値依頼は節目も普通のキーも24件中24件が初回で合格した。** 今回の課題では、節目を使うと正しく直せる件数が増えるという差は確認できなかった。','','節目の返答は合計40,275文字、普通のキーは46,757文字。水門で節目が11,738文字短く、ほかの3題材では逆に合計5,256文字長かった。所要時間の合計は節目1,550.1秒、普通のキー1,531.6秒。並列実行した各呼び出しの時間を足した値で、試験全体の経過時間とは異なる。','','## 本試験の内訳']:[]),
    '','予備 '+pilot.length+'/6 件、本試験 '+main.length+'/72 件。表は本試験のみ。曖昧な依頼には合否を付けない。','',
    '|題材|形式|完了|数値合格/数値件数|曖昧|再回答|最終形式エラー|連動漏れ|範囲外変更|総文字数|総秒数|',
    '|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|']
  const key={},data={},counts={節目:0,まとまり:0,部品:0,手直し:0}
  for(const [name,doc] of Object.entries(scenes)){
    const series=d=>{const m=compile(d);return Object.keys(doc.units).map(k=>m.data[k])}
    data[name]=[series(doc)]
    for(const format of Object.keys(labels)){
      const a=main.filter(x=>x.name===name&&x.format===format),sum=k=>a.flatMap(x=>x.attempts).reduce((s,x)=>s+x[k],0)
      const count=f=>a.filter(f).length
      lines.push('|'+[names[name],labels[format],a.length,count(x=>x.pass)+'/'+count(x=>!x.r.open),count(x=>x.r.open),count(x=>x.attempts.length>1),count(x=>x.error),count(x=>x.link?.length),count(x=>Object.keys(x.outside||{}).length),sum('chars'),(sum('ms')/1000).toFixed(1)].join('|')+'|')
    }
    for(let n=1;n<=3;n++){
      const pair=main.filter(x=>x.name===name&&x.r.open&&x.n===n&&!x.error)
      if(pair.length!==2)continue
      const previous=fs.existsSync('viewer-key.json')?read('viewer-key.json')[name]:null
      if(previous?previous[0]!==pair[0].id:randomInt(2))pair.reverse()
      key[name]=pair.map(x=>x.id)
      data[name].push(...pair.map(x=>series(answer(x))))
      break
    }
  }
  const valid=main.filter(x=>x.format==='beat'&&!x.error)
  for(const x of valid){
    const a=scenes[x.name],b=answer(x)
    const group=d=>d.blocks.map(({tracks,...info})=>[info,tracks.map(t=>t.id)])
    const parts=d=>d.blocks.flatMap(b=>b.tracks.flatMap(t=>t.follow?[t.follow]:t.keys.map(k=>k.to_next).filter(s=>s?.shape)))
    for(const [k,f] of Object.entries({節目:d=>d.beats,まとまり:group,部品:parts,手直し:d=>d.corrections}))if(!equal(f(a),f(b)))counts[k]++
  }
  if(verified)lines.push('','## 採点の検算','',
    '保存入力と現行の題材・条件を照合し、予備6件と本試験72件の返答を再計算した。81返答の形式判定と78件の採点記録に不一致はなかった。予備の再回答1件は表から除いた。','',
    '数値依頼は予備4件と本試験48件について、同じ補間処理を使い、参照編集とは別に元の時刻・値を依頼どおりに換算した。0〜150コマの全対象延べ21,140点で最大絶対誤差は約4.72×10⁻⁹。許容差0.001以内だった。','',
    '本試験では連動漏れ、指定外の対象・時間の変化、最終形式エラーは両形式とも0件。手直しの保持を指定した水門の停止変更も各3件すべてで、停止が84から102コマへ移り、手の印と停止後0・5・12コマの差分値（0、0.01、0）が残った。')
  lines.push('','## 直接編集された要素','',valid.length?Object.entries(counts).map(([k,v])=>k+' '+v+'/'+valid.length+' 件').join('、'):'集計対象なし。',
    '','節目形式の有効な返答で、定義が変わった件数。まとまりは説明・所属、部品は追従・揺れを比較。間接的な利用や編集意図は判定できない。','','## 数値依頼の失敗例','')
  const failed=main.filter(x=>x.pass===false).slice(0,4)
  if(verified){
    lines.splice(lines.length-2,0,
      '4要素とも直接変更があった。節目を直接変えなかったのは18件、まとまりは24件、部品は24件、手直しは33件。まとまりの変更12件は説明などの変更で、トラックの所属変更は0件だった。手直しの直接変更3件はすべて保持指定のない水門の曖昧な依頼だった。','',
      '部品の変更には、カメラの曖昧な依頼3件で注視点の追従を独立したキーに置き換えた例も含む。注視点の動きは保たれたが、後でカメラを直したときの連動は失われた。今回の採点ではこの違いを問わない。','')
  }
  if(!failed.length)lines.push(main.some(x=>!x.r.open)?'数値依頼の失敗はなかった。':'数値依頼は未集計。')
  if(verified)lines.push('','### 曖昧な依頼で再回答した2件','',
    'どちらも水門の「扉と歯車をもっと重く感じるように。」への節目形式の返答。初回はJSONとして読めたが、揺れの周期数（swings）が正の整数という検証条件を満たさず、「settle が不正」と判定された。','',
    '- [1回目の初答](results/main-gate-3-beat-1-reply0.json) は30コマに1.5周期。[再回答](results/main-gate-3-beat-1-reply1.json) で30コマに1周期となった。',
    '- [2回目の初答](results/main-gate-3-beat-2-reply0.json) は26コマに1.25周期。[再回答](results/main-gate-3-beat-2-reply1.json) で26コマに1周期となった。','',
    'いずれも再回答で形式検査を通った。渡した説明には周期数の整数制約が明記されていない。形式そのものが誤りを招いたとは断定できない。','',
    '## 見た目の比較','',
    '曖昧な依頼24件は合否を付けず、動きの変化量と範囲外の変化を記録した。[比較画面](viewer.html) は4題材とも第1回の有効な最終返答を使用。元・案1・案2を同時に再生し、水門の重さ、歩きの軽快さ、文字のリズム、カメラの緊張感を見比べる。対応は比較後に [対応表](viewer-key.json) で確認できる。')
  for(const x of failed){
    const e=x.miss?.[0]||x.link?.[0]
    lines.push('- '+x.id+'　'+x.r.ask+'　'+(x.error||(e?e.target+' の '+e.frame+' コマで期待 '+e.expected+'、実測 '+e.actual:x.hand===false?'手直しを保持できず':'範囲外の変更 '+JSON.stringify(x.outside))))
  }
  lines.push('','## 読み方と限界','','同じ入力から毎回独立に実行。文字数と時間は再回答を含む。results の changes は対象別の平均絶対変化量、outside は指定外で変わったコマ数。形式不正時は動きを測れない。',
    '','各条件3回では小さな差や一般的な優劣は判断できない。キー数、説明、題材、モデルにも依存する。見た目は viewer.html で、両案が有効な最初の同一回を比較する。未取得の案は表示しない。')
  if(verified)lines.push('','全数合格でも両形式が同等とは言えない。1モデル、短い4題材、固定した説明とJSON全体の書き直しに限られる。各要素の効果を個別に切り分けておらず、長い作品や繰り返し編集した場合の保守性、コマ間の一致、見た目の好みは未検証。文字数からトークン消費や料金も判断できない。')
  fs.writeFileSync('REPORT.md',lines.join('\n')+'\n')
  fs.writeFileSync('viewer-key.json',JSON.stringify(key,null,2))
  fs.writeFileSync('viewer.html',fs.readFileSync('template.html','utf8').replace('/*DATA*/',JSON.stringify(data)))
}
