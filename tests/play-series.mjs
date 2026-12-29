// 提示の時刻は同じ窓の単調時計。準備中の静止画を再生の間隔に混ぜない。
export function report({setup,fps,frames,expected,cpu,cores}) {
 const rows=[];
 const row=(label,values)=>{
  const a=values.filter(Number.isFinite).sort((x,y)=>x-y), n=a.length;
  const mid=(a[Math.floor((n-1)/2)]+a[Math.floor(n/2)])/2;
  const cells=n?[mid,a[Math.ceil(n*.95)-1],a[n-1]].map(x=>x.toFixed(2)):['—','—','—'];
  rows.push('| '+[label,n,...cells].join(' | ')+' |');
 };
 const shown=[];
 for(const f of frames){
  if(f.at!=null && f.index>=0 && f.index<expected && f.index>(shown.at(-1)?.index??-1)) shown.push(f);
 }
 row('初めの用意',[setup]);
 row('提示の間隔',shown.slice(1).map((f,i)=>f.at-shown[i].at));
 for(const [key,label] of Object.entries({clock:'時刻と値',prepare:'レイヤー・立体の用意',send:'送信',gpu:'GPU描画',present:'提示'})){
  row(label,shown.map(f=>f[key]));
 }
 // 混んだPCでも比べられるように、待ち時間を含まない計算の量を添える。
 const used=cpu>0&&shown.length?'　1コマのCPU時間 '+(cpu/shown.length).toFixed(1)+' ms('+cores+'スレッドの合計)':'';
 return {rows,summary:fps+' fps　提示 '+shown.length+' / '+expected+'　落ち '+(expected-shown.length)+used,ok:shown.length>=2};
}

export async function playSeries(run,work){
 let failed=false;
 for(const [id,name] of Object.entries(work?{work:work.split(/[\\/]/).pop()}:{layers:'4K 8枚中2枚',objects:'立体50個',copies:'格子状の複製1000個'})){
  console.log('\n### '+name);
  try{
   const {rows,summary,ok}=report(await run(id));
   console.log('| 項目 | 件数 | 中央値 ms | 95%点 ms | 最大 ms |\n|---|---:|---:|---:|---:|');
   console.log(rows.join('\n')+'\n'+summary);
   if(!ok) throw Error('提示されたコマが足りません');
  }catch(error){
   failed=true;
   console.error(name+' 未完了',error.message);
  }
 }
 return failed;
}
