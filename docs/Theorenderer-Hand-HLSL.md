# 今の絵で自分の関数を試す（D05、実装途中）

色の境目をにじませたらどう見えるか。数式ノードの「今の絵で HLSL を試す」を開き、「ぼかし」を選んで「この関数で試し描き」を押す。ノードの入力 x が画素の間隔になる。元の作品には書き込まない。別の見え方を試すとき、書きかけの関数に戻れるか。提案として作例ごとに下書きと最後に描けた絵を分けた。切り替えは従来と同じ1操作で、元の作例を押すと続きから書ける。アプリを閉じると下書きは残らない。

float4 paint(float2 uv) で左上を原点とする 0～1 の位置から RGBA を返す。seconds は秒。imageAt、behind、depthAt は画像、背後、深度を読み、端の外では端の値を使う。現状の編集欄では画像と背後が同じ完成画面で、深度は 0.5 固定。「透ける文字」は文字だけの透明度を渡した時に文字の中だけをずらす。hand_images 試験では HI のマスクを別に渡す。出力先は target/hand-material.png、hand-blur.png、hand-glass.png。

## 作品に採る前に残ること

材質・層・文字・全画面への反映、実際の深度、複数の入力、原文と変換結果の作品保存、受け取った原文を確認して採る操作は未接続。試し描きの下書きはメモリ内だけにある。既存の単一式は従来のまま。変換の待ち時間は8秒。GPUの停止を回復する仕組みは未完成。信頼できないコードを貼り付けない。

## DXC の配布確認

[Microsoft の v1.10.2611](https://github.com/microsoft/DirectXShaderCompiler/releases/tag/v1.10.2611) を tests/dxc.mjs が dxc_2026_11_26.zip の SHA-256 c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113 で固定している。開発時は target/dxc/bin/x64/dxc.exe を探す。Windows は cs_6_0 の DXIL、それ以外は SPIR-V を wgpu に渡す。製品では実行ファイルの隣の dxc/bin/x64/dxc.exe または dxc/bin/dxc を探す。

[ソースのライセンス](https://github.com/microsoft/DirectXShaderCompiler/blob/v1.10.2611/LICENSE.TXT) と Windows 配布物の条件を区別する。手元の target/dxc には LICENCE-MIT.txt、LICENSE-LLVM.txt、LICENSE-MS.txt がある。MIT の著作権・許諾表示、LLVM の著作権・条件・免責表示を保持する。LICENSE-MS.txt の INSTALLATION AND USE RIGHTS は Windows 限定。DISTRIBUTABLE CODE は一覧にあるオブジェクトコードに限定し、配布者・利用者への同等以上の保護条件、補償、商標やソース公開に関する制限を定める。単体配布も不可。展開先に再配布対象一覧が見当たらず、dxc.exe、dxcompiler.dll、dxil.dll のどれにどの条件が及ぶか未確認。製品へのコピーは保留。現行の release.yml は tests/dist.mjs の前に DXC を用意していない。オフライン梱包を維持するには事前の取得工程も必要。
