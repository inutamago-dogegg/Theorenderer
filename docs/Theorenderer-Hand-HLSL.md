# 気に入った式を別の絵でも使う（D05、動作確認待ち）

色や模様の位置だけを変えて、別の絵にも合うか試したい。数式ノードの「今の絵で HLSL を試す」を開き、作例か「式を開く」で選んだ関数を直す。入力が止まると試し描きを更新する。誤りがあれば直前の絵を残し、行番号を示す。下書きはアプリを閉じると消える。

1. float4 paint(float2 uv) で左上からの位置（0～1）に対する色と不透明度を返す。秒は seconds、数は x、色は paintColor、点は paintPoint。点の初期位置は中央、色は白。式で使った入力を設定で変えられる。
2. 試し描きができたら「式の名前」を入力し「棚に入れる」。同名でも別の項目として残る。
3. 別の作品で、物の「材質」か「効果」の「レイヤー」「絵全体」を開き、「棚の式」から選ぶ。物では表面の画像、レイヤーでは元の不透明度を掛けた絵になる。取り出した式と値は作品に残り、棚から消しても変わらない。掛ける操作は一度で取り消せる。
4. 数、色、点の X と Y を設定で変える。値の名前を右クリックして計算をつなぐ。

## 同じ色を別の絵で試す

掛け先を選んだら「棚の式」から式名を選ぶ（2クリック）。組は組のレイヤーを選ぶ。子を重ねた絵にまとめて掛かる。

今の値や動きごと使うときは「効果を写す」を押し、別の作品で掛け先を選んで「効果を貼る」。絵全体では「効果」の「絵全体」に両方のボタンがある。写しはアプリを閉じるまでの間だけ使える。貼った式、計算、数、キーは作品に残る。貼り付けは一度で取り消せる。

線の点に付けた数を単独で移すには、同じ順番の点がある線を選ぶ。その点に同じ名前がある場合は、追加した数の名前に番号が付く。写しに含まれない別の画像やマスクが必要なときは別作品に貼れない。

[After Effects](https://helpx.adobe.com/after-effects/desktop/apply-effects-and-animation-presets/effects-and-animation-presets/effects-animation-presets-overview.html)ではタイムラインかエフェクトコントロールで写す効果を選び、コピー、貼り先の選択、貼り付けの4操作。こちらは写し元の欄から、写す、貼り先の選択、貼るの3操作で一式を移す。欄の開閉と作品の切り替えを除いて数えた。実画面は確認待ち。

## 確認の範囲

imageAt と behind は同じ入力画像を読み、位置が外なら端の値を使う。depthAt は 0.5 固定。変換の待ち時間は8秒。信頼できない関数や作品を開かない。GPU停止からの復帰と各OSでの動作は未確認。

## DXC の配布確認

[Microsoft の v1.10.2611](https://github.com/microsoft/DirectXShaderCompiler/releases/tag/v1.10.2611) を tests/dxc.mjs が dxc_2026_11_26.zip の SHA-256 c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113 で固定している。開発時は target/dxc/bin/x64/dxc.exe を探す。Windows は cs_6_0 の DXIL、それ以外は SPIR-V を wgpu に渡す。製品では実行ファイルの隣の dxc/bin/x64/dxc.exe または dxc/bin/dxc を探す。

[ソースのライセンス](https://github.com/microsoft/DirectXShaderCompiler/blob/v1.10.2611/LICENSE.TXT) と Windows 配布物の条件を区別する。手元の target/dxc には LICENCE-MIT.txt、LICENSE-LLVM.txt、LICENSE-MS.txt がある。MIT の著作権・許諾表示、LLVM の著作権・条件・免責表示を保持する。LICENSE-MS.txt の INSTALLATION AND USE RIGHTS は Windows 限定。DISTRIBUTABLE CODE は一覧にあるオブジェクトコードに限定し、配布者・利用者への同等以上の保護条件、補償、商標やソース公開に関する制限を定める。単体配布も不可。展開先に再配布対象一覧が見当たらず、dxc.exe、dxcompiler.dll、dxil.dll のどれにどの条件が及ぶか未確認。製品へのコピーは保留。現行の release.yml は tests/dist.mjs の前に DXC を用意していない。オフライン梱包を維持するには事前の取得工程も必要。
