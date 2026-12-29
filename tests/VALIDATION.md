# P0 検証記録

共通部品の確認には `cargo test --locked -p theocore --all-features` を使う。`crates/theocore` の試験が写しの照合を含めて成功することを確認する。ワークスペース追加後の実行結果は未検証。

[F0](base/VALIDATION.md) ・ [F1](scene/VALIDATION.md) ・ [F2](drawing/VALIDATION.md) ・ [F3](motion/VALIDATION.md) ・ [F4](nodes/VALIDATION.md) ・ [F5](references/VALIDATION.md) ・ [F6](compare/VALIDATION.md)

2026-12-26。要件と試験名の対応は [受け入れ項目](ACCEPTANCE.md)。画面の結果は特記しない限りウィンドウを開かない egui_kittest のもの。

## 制作中の操作（未実行）

作品名からの新規作成と複製、層の追加と取り消し、色選び、時間を開いたままの配置、波の接続と解除を画面試験で確認する。変更後のビルド、試験、画像の確認は未実施。

## 環境と再実行

Linux での再確認（未実行）。`migration_uses_only_retained_revisions` は自動保存後に二度保存し、古い版の削除と再開時の警告の有無を調べる。`final_picture_cat` と `final_picture_pearl` は再開後も描き進められること、`references_roundtrip` は並行実行中も二つの記録が別の保存先で開けることを確認する。

GitHub の全試験では `THEORENDERER_TEST_CLIPS` に `target/tmp` の絶対パスを指定する。子プロセスにも引き継ぎ、プロセスごとに資料棚と取り込み用の一時ファイルを同じ専用フォルダに置く。

Windows x64 10.0.26300、rustc 1.98.1、cargo 1.98.1、egui・eframe 0.38.1、egui_dock 0.23.0、wgpu 30.0.2、Direct3D 12。実機の NVIDIA GeForce RTX 4080 SUPER とソフトウェア描画の Microsoft Basic Render Driver を区別した。依存の版と検査値は Cargo.lock を使う。

リポジトリ直下で PowerShell から実行する。CARGO_HOME は既存の .cargo-home を維持。作品・設定は試験ごとに target/tmp 以下へ分ける。Windows で HLSL を再変換する場合は最初に `node tests/dxc.mjs` を実行する。同スクリプトは Microsoft の v1.10.2611 の ZIP を SHA-256 照合後に展開する。手元の target/dxc.zip の実測は `c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113`。通常ビルドには DXC 不要。crates/render/shaders 内の DXIL または SPIR-V を埋め込む。

```powershell
New-Item -ItemType Directory -Force target/tmp | Out-Null
$env:THEORENDERER_CONFIG = "$PWD\target\tmp\config"
$env:THEORENDERER_PROJECTS = "$PWD\target\tmp\projects"
$env:TEMP = $env:TMP = "$PWD\target\tmp"
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
$env:THEORENDERER_WARP = "1"
$env:RUST_TEST_THREADS = "4"
cargo test --workspace --locked
Remove-Item Env:THEORENDERER_WARP
cargo run --release --locked --example latency
cargo build --release --locked
.\target\release\theorenderer.exe
```

手元では依存取得後の Cargo に `--offline` も指定できる。起動前に `THEORENDERER_CONFIG` と `THEORENDERER_PROJECTS` に別々の絶対パスを設定すれば、設定・一覧と新規作品の既定の場所を変更できる。

## 段階5・6 の実測

事前に `cargo test --workspace --locked --offline --no-run` でビルドし、上の通しだけを Stopwatch で測った。ログに装置名を出すため `RUST_TEST_NOCAPTURE=1` を追加した。書式、Clippy（警告禁止）、git diff --check は終了値0。試験は WARP 限定、4並列で41件合格、失敗・除外とも0件。各試験バイナリの報告時間の和は28.64秒、Cargo の起動から終了まで34.29秒。初回ビルドと依存取得は含まない。

| 試験群 | 件数 | 秒 | 確認した結果 |
|---|---:|---:|---|
| render | 2 | 1.78 | 差分と全転送、背景の画面と PNG が一致 |
| probe | 4 | 1.84 | DXIL の結果が一致。再コンパイルで赤成分 17,18 → 29,30。誤記は input.hlsl の3行目を指した。egui と PNG の差は 0/8、0/9,916 バイト |
| core | 18 | 2.29 | 連続した筆、取り消し、保存故障、強制終了、参照の保持と破損、キーの往復・拒否の各表明が成立 |
| app | 15 | 20.52 | 一覧、作成、描画、移動、再開、保存失敗、画素と読み上げの検査、Ctrl+K から消しゴムを実行 |
| CLI | 2 | 2.21 | PNG 全9,916バイト一致、失敗時は理由を出して非ゼロ終了 |

描画基盤、egui、CLI のログは Microsoft Basic Render Driver。指定時は Direct3D 12 の同名の CPU 装置だけを選び、見つからなければ失敗させる。CLI の子プロセスは SDK の環境を消去した上で WARP 指定を引き継ぐ。通常の実行は実 GPU を優先する。

[自動試験](../.github/workflows/test.yml) はコード変更のプルリクエストと手動実行を対象にし、文書のみのプルリクエストを対象外とする。Windows で書式、Clippy、試験を別のステップに分け、DXC の取得と照合が成功すれば先の検査が失敗しても次の検査を行う。GitHub 上の発火、キャンセル、キャッシュ、ホスト環境のフォントと実行結果は未検証。

## 描画・読み上げ・保存の期待値と観測

- `canvas_physical_pixels`。64×64 の白地に黒の1画素幅の縦線を1列おきに描き、位置を 0.25、0.5 ポイントずらす。OS 相当の倍率を 100% と 150% に設定し、倍率ごとに独立した描画状態を作る。100% 表示は合成結果の全4,096画素の RGBA と一致、50% は全1,024画素の RGB が各127または128で透過なし、200% は各画素が同じ色の2×2になり全16,384画素が一致。両倍率で合格。画面の左上を物理画素に合わせ、縮小は線形、拡大は最近傍。作品と PNG の合成方式は変えていない。
- `shots`。空の一覧、作品のある一覧、新規作成、制作、Ctrl+K、続きの保存失敗の6画面で、名前のない入力部品が0件であることを検査。両倍率とも合格。見出し「最近開いた作品」と「まだ作品はありません」の左端はいずれも x=104 ポイント。target/shots に 1280×800 と 1920×1200 の計12枚を出力。制作画面の境界は道具の幅、作品の幅、設定の高さを明示する。実際の音声読み上げは未検証。
- R7・R9　閉じた作品をすぐ開き直す。Linux では子に記述子の写しが残ると、親が閉じるだけでは排他が続くため、編集と保存の終了時に明示的に解除する。reopen_with_cloned_descriptors で両方の記述子を複製し、使用中は二重取得できず、終了直後は写しを残して再取得できることを調べる。未実行。
- R7〜R9 は保存版を変えずに続きから開くことを期待する。書き込み失敗はファイルロックで再現。強制終了は試験が起動した子だけを対象とし、記録完了後と次の公開直前に実行する。後者では直前の公開済み状態が残ることを照合する。書き込み完了前の一筆まで残る保証はしていない。
- R10 は `theorenderer render <作品フォルダ> --time <秒> --out <png>`。67×37 の PNG を復号し、共通の合成結果と全9,916バイトを比較する。不正な引数、非数、存在しない作品では理由、非ゼロ終了、出力なしを検査する。

## A3 続きの記録が占める量

`cargo run --release --offline --locked -p theo-core --example retention`。前回の実測。1536×64、1層、64×64 RGBA の24タイル。左端のタイル中央から横に描き、更新するタイル数を24から1まで毎回1つ減らしながら色を変え、15周する。毎筆、続きの書き込み完了を待つ。古いファイルに1タイルずつ参照が残る条件で、周回に比例してファイルが増えないことを調べる。フォルダ内の全ファイルの長さの合計であり、SSD の物理書き込み量ではない。

| 筆数 | 使用中の画素量（バイト） | フォルダ（バイト） | tiles ファイル | revision フォルダ |
|---:|---:|---:|---:|---:|
|1|393,216|394,395|1|2|
|24|393,216|4,917,014|24|2|
|120|393,216|4,917,051|24|2|
|240|393,216|4,917,049|24|2|
|360|393,216|4,917,062|24|2|

全360筆での最大は4,917,062バイト、使用中の画素量の約12.5倍。各周の終端では24+23+…+1=300タイル分が残る。次の周の先頭で全タイルを更新すると旧ファイルが不要になる。各測定点で開き直した内容も一致した。1タイルでも参照があるファイルは全体を保持する。**全作品に共通する上限は未検証**。今回の指定に従い保存方式は変更していない。

## release 版の確認

`cargo build --release --locked` は1分42秒で成功。上の cli_matches_screen が作成した一時フォルダを作業場所とし、SystemRoot、TEMP、TMP だけを子プロセスに渡して release 版を絶対パスで起動した。PATH と SDK の環境変数を渡さず `render 作品 --time 1 --out release.png` が終了値0で完了し、WARP 試験が生成した 絵.png とファイル全417バイトが一致した。これは同じPCでの CLI 起動と書き出しの確認に限る。

## レビュー3件の再現と修正後の測定

上記の Windows 環境で `cargo test --offline --locked -p theorenderer --bin theorenderer review_ -- --nocapture` を使った。修正前は review_exclusive、review_external、review_cards、review_opacity の4件が失敗した。修正後の `cargo test --workspace --offline --locked` は52件成功、失敗・無視0、各試験バイナリの所要時間の合計27.82秒。書式と通常・replay の Clippy も成功した。

### 同じ作品を開いたとき

先に描いた画素 (160, 100) のアルファ値が、古い画面でレイヤーを追加した後に255から0に変わった。外から project.json に加えた空白も保存で消えた。修正後は255を維持し、外部変更後は元のバイト列を保持した。review_changed_recovery では外から書き換えた有効な recovery.json を維持し、review_external では画面の絵を別の場所に保存できた。

編集用の .edit.lock はファイルの有無で判定しない。crash_and_recover では子が保持中の親の編集開始が WouldBlock になり、子の強制終了後に続きから開けた。review_paths_and_copy で大文字、相対パス、末尾の区切り、ディレクトリジャンクションを試し、いずれも二重編集を拒否した。コピーは同時に編集でき、使用中の元作品を選んでもコピーの絵を保持した。前面表示の確実性を保証できないため通知を採用。cli_matches_screen は編集中に実行し、続く書き込みも成功した。破損時の既存試験では記録を壊して開き直す前に、最初の画面を明示的に閉じるようにした。

入口3ファイルの有無と内容を、書き込み開始時と公開直前に照合する。ロックを守らない外部プログラムが最終照合と置換の間に書き込む競合は未検証。

### 一覧に並べた4K作品

修正前は18件中18枚を保持。3840×2160の RGBA8 画像だけで計597,196,800バイト相当。修正後の review_cards は斜線入りの3840×2160作品36件を1280×800ポイントの一覧に並べ、先頭・中間・末尾で egui の GPU テクスチャを調べた。先頭の ID がスクロール後に解放されたことも確認した。

|表示倍率|1枚の物理画素|枚数（先頭・中間・末尾）|実測最大の画像データ量|この画面での試験上限（12枚）|
|---|---|---|---:|---:|
|100%|344×194|9・9・6|2,402,496 B|3,203,328 B|
|150%|516×291|9・9・6|5,405,616 B|7,207,488 B|

上限はこの表示領域で最大4行×3列。各テクスチャの幅×高さ×4の合計で、ドライバーの割り当てや全体の VRAM は含まない。画面の高さを変えると行数も変わる。縮小は背景スレッドで1件ずつ行い、作品フォルダにはキャッシュを書かない。review_card_edges は64×64の赤い斜線を8×8に縮小し、対角8画素に中間の透明度と赤が残ることを確認した。再生の一覧撮影は2件の準備完了を待つようにした。

### 不透明度の履歴

修正前は8回に分けてドラッグし、Ctrl+Z 一回で元の255まで戻らず59になった。修正後は255に戻り、Ctrl+Y で確定値に戻った。途中の Esc、元の位置まで戻すドラッグ、同じ値の編集で段は増えなかった。数値の「3」「5」は Enter で初めて35%（89）になった。矢印キー1回、名前の確定、順序変更、表示切り替えは各1段。太さと色は履歴に入らなかった。

## 実際のウィンドウ

Windows x64 10.0.26300、NVIDIA GeForce RTX 4080 SUPER、Direct3D 12、eframe 0.38.1、Node.js 24.11.1。リポジトリのルートで Cargo の依存を用意した状態から `node tests/replay.mjs`。通常試験には含めない。release に replay を付けてビルドし、毎回新しい `target/replay/run-*` に実行ファイル、設定、作品、画像、照合結果を置く。実行中は実ウィンドウが開く。ハードウェアのアダプターを検査する。

- 今回は `target/replay/run-aJkDHy`。ビルドを除き、最初の起動から最後の終了まで **52.648 秒**。4起動、うち親が起動した2プロセスを強制終了。画面28枚と CLI 3枚。egui の request_screenshot で一覧と制作の100%と150%を含む画像を取得した。Windows の倍率は変更していない。
- raw_input_hook で端末由来の入力イベントを置き換え、閉じる要求は保持する。ボタンや入力欄の Response と作品の表示領域から位置を求める。各段階の待ち上限は6秒。親も進行を監視し、停止箇所を各段階の step ファイル、異常を panic.txt に残す。
- edit で作成から時点への復帰の取り消しまでを確認した。最後の一筆の解放直後に作品の参照を保持し、次の入力で閉じる要求を渡した。照合用の GPU 読み戻しは要求を渡した後に行った。saved の起動後、一覧から開いた絵、選択 ID 4、ブラシ #FFF2BC 8 px、不透明度255、最近の6色、倍率約0.52336、移動量約 (25.90, 17.93)、配置が一致。右欄の幅は346ポイント。
- saved で一筆加えて書き込み完了後に強制終了。pending でその絵を確認し、さらに描いた。検証済みの pending.json を recovery.json に入れ替える直前に書き込みスレッドを止めて強制終了。final で最後に公開した状態と一致し、未公開の絵とは異なることを確認した。復旧の選択画面は出なかった。
- 3回とも画面と同じ Renderer で時刻0の合成を取り出し、終了前の確定状態と CLI 出力を照合。1920×1080、RGBA 8,294,400 バイトすべて一致。確認にスクリーンショットは使用していない。
- OS の入力処理の途中から流すため、OS のクリックがアプリに届くことは確かめていない。OS のマウスとの結び付き、日本語入力の変換、ペンの筆圧、Windows のフォルダを選ぶ画面、別PCでの SDK なし・GPU なしの起動、実際の容量不足、使い心地は未検証。以前の通常 release での手動確認は起動、一覧表示、閉じる操作のみ。

## 配布用の検査

`node tests/dist.mjs dist-next` で通常 feature の Windows release を未使用の出力先に作る。引数なし、既存の出力先は拒否する。

通常リンクで VCRUNTIME140.dll を参照していたため配布時に CRT を静的リンクした。PE ヘッダーは Windows GUI、通常と遅延のインポートは Windows 標準のみ。DXC は同梱しない。再生用環境変数名は再生版にあり配布版になかった。依存153パッケージの一覧とライセンスを収録。epaint_default_fonts とその書体のライセンスを除外し、ttf と ttc の同梱なし。アプリ本体の利用許諾は別途未設定。

引数不足の render で標準エラーに日本語の使い方、終了値1。配布版で「夕映えの湖」を時刻0で描画すると終了値0、final-cli.png とファイル全体が一致。配布版のダブルクリックと対話端末での目視は未検証。通常の `cargo test --workspace --offline --locked` は77件成功、失敗と無視は0件。各試験本体の時間の合計は40.32秒。書式と通常・replay 両方の Clippy も成功。

## 前回の R2・D81 作成と改名

上記の Windows で通常試験を並列実行した。試験本体は render 4.81秒、試作4.32秒、core 2.94秒、画面35.29秒、CLI 9.67秒。追加分は new_ から始まる7件と near_yellows。いずれも成功。

- 作品1と作品3を用意すると作品2が入り、Enter で1920×1080・白の作品が開き、最初の一筆を取り消せた。全選択からの打ち替え、保存先を変えたときの再採番と手入力の保持、選択の取消、設定の再読込、CON が _CON に保存されることを確認した。
- 同名、消えた場所、保存先がファイルになった場合、幅99999で欄ごとのエラーを検査した。検査後に同名フォルダを作ってから Enter を押しても中の keep は変化せず、作品名も保持した。実際の権限拒否やディスク満杯は未検証。
- 1080×1920を選択して幅と高さを確認し、高さ1210で「指定した大きさ」、1080で正方形に戻った。Tab は作品名から保存先、大きさ、幅、高さ、白、透明、作成、キャンセルの順。変換中と確定直後の Enter による作成を防いだ。
- 制作画面と一覧での改名を試験した。フォルダ内の title.json を編集ロックの下で照合して入れ替える。改名の前後で project.json と recovery.json はバイト単位で一致。Ctrl+Z は直前の筆を戻す。別の編集者がいる場合の拒否とフォルダ名変更後の再開も確認した。
- 再生は試験用の作業ディレクトリを run-yDNcQv とし、保存先の表示は projects。初期値のまま Enter、一筆、上の作品名から「夕映えの湖」に改名、一覧と再起動後の名前を確認した。edit-create.png、final-list.png、edit-work-100.png、edit-work-150.png、saved-opened.png を目視した。長い作品名とパスは target/shots の new-100.png と new-150.png で省略位置とボタンの収まりを確認した。
- 前回の run-8IbwoP の edit-state.json は先頭 #FFF2BC、4番目 #FFF2BB。太陽と反射に別々に指定された値で、edit-rgba の (1280,366) は FF F2 BC FF。Alt 取得値との各成分の差は0。near_yellows で青188、187、188の順に描くと履歴は188、187の2色になった。

## 描画画面の変更後

上記の通常試験と実ウィンドウ再生で確認した。再生では目の切り替え、行のドラッグ、ダブルクリックでの改名、Alt の色取り、[ ]、スライダーのドラッグと一回の Ctrl+Z を実行。作品名とレイヤー名は文字イベントで渡した。実機の Alt キーと Windows メニューの干渉は未検証。

- 100%で道具欄の境界を106から66ポイント、150%で105.34375から66ポイントへ動かした。どちらも横スクロールバーなし。run-p0biGx 内の final-list.png、edit-work-100.png、edit-work-150.png、saved-opened.png を目視し、行の文字、入力欄、ボタンの上下位置と重なりを確認。制作画面は両倍率で4行とも見える。
- Yu Gothic UI の通常と太字はそれぞれ YuGothM.ttc と YuGothB.ttc の番号1、太さ400と700。候補を順に除いた試験では Meiryo の番号0、MS UI Gothic の番号1で日本語と英数字を確認。日本語書体が全くない別環境での表示は未検証。
- 色取りは赤に青を不透明度128で重ねて RGB (127, 0, 128)。完全透明では変更なし。131×89の合成と画素ごとの色取りも照合した。描画中と無関係な層の縮小画が更新されないことを確認。速度差の定量測定はしていない。

## 筆の入力から描画指示まで

大きな絵で線が筆先についてくるか、測る処理が遅れを増やすかを比べる。窓を隠さず、ほかの負荷と表示条件をそろえる。通常の通し試験には含めない。

1. `node tests/replay.mjs brush build` で表示の記録を入れた版と入れない版を順に作る。起動はしない。同じcommitの実行ファイルは再利用する。未コミットの変更後は build をやり直す。測定時に必要な版がなければ起動前に作る。
2. `node tests/replay.mjs brush short`、`brush short plain`、`brush short poll` で同じ6本を比べる。3840×2160の8層で200px全体、200px等倍、12px等倍、500px全体、切り抜きとマスクありの200px全体、1920×1080の箱に12pxで描く順。上限10分。`brush` と `brush plain` は21条件を3巡し、上限25分。
3. `target/replay/run-*` の brush.md と brush.json で、入力を受けるコマから次のコマまでの間隔を比べる。plain は入力時刻と間隔だけを測る。通常はコマごとに一度、poll は別スレッドで1msごとに、待たずに完了を確認する。GPU完了は通知までの時間で、画面が光った時刻は測れない。途中で止まった線は partial に分け、未着の通知は空欄とする。

全体と等倍では、入力の間隔、中心からの筆先の位置（作品の画素）、その入力を含む合成の変更位置数を見比べる。変更位置は層をまたいで一度、転送は write_texture ごとに数える。重ね直しは region で合成した延べ枚数で、同じコマで同じ位置を再度重ねた分も別に数える。dispatch は画面合成の計算命令の回数。命令作成には転送と submit 以外の差分判定や bind group 作成も含む。Windows ではコマ間隔から描画スレッドのCPU時間を引くと、実行されていなかった時間の目安になる。プロセスのCPU時間は全スレッドの合計で、間隔を超えることがある。

初回　CPU 100%、60本中6本、参考

### 表示指示までの別試験

実GPUで THEORENDERER_WARP を指定せず `cargo run --release --offline --locked --example latency` を実行。各条件で43回、最初の3回を除き40回を計測。x=200 から232までの一筆を y=200 から毎回8画素ずらし、Editor::begin の直前から line、finish、Renderer::screen が描画をキューに送って戻るまでを測る。中央値は昇順の20・21番目の平均、p95 は38番目。画面提示、GPU の完了、ペン機器の入力待ち、保存は含まない。

| 作品 | 太さ | 中央値 (ms) | p95 (ms) |
|---|---:|---:|---:|
|1920×1080|12 px|0.511|0.806|
|1920×1080|200 px|3.967|5.198|
|3840×2160|12 px|0.524|0.713|
|3840×2160|200 px|4.288|5.738|

RTX 4080 SUPER での今回の測定。3840×2160、200 px の中央値は先の目安16 ms以内だった。

## 道具の帯と画面点検の再試験

- 1280×800、アプリ倍率100%と150%。run-aJkDHy の edit-work-100.png と edit-work-150.png で、太さ、不透明度の数値、色の面、作品サイズ、背景に欠けや重なりなし。edit-create.png の入力枠、final-list.png の作品名と日時の左端、saved-opened.png の配置も目視した。
- node tests/replay.mjs で下のレイヤーを隠して選択を変えずに描画し、Ctrl+K で Undo を検索してキーで実行。道具欄だけを閉じて開き直した。再開後の道具欄は65、右欄は346ポイント。最近の6色に同値はなく、黄色は #FFF2BC と #FFF2BB。
- node tests/dist.mjs の後、配布版で projects/作品1 を時刻0で描画。dist.png と final-cli.png のバイト列が一致した。端末の時間帯変更や任意の複雑な欄配置は未検証。


## 上の帯の再点検

- Windows、RTX 4080 SUPER。cargo test --workspace --offline --locked は77件成功、失敗・無視0件。本体の合計64.24秒。cargo fmt --all -- --check と cargo clippy --offline --locked --workspace --all-targets --features replay -- -D warnings も成功。
- shots の100%・150%でスライダー中央の線と8ポイント上の背景を採取。sRGB を線形化し相対輝度に0.05を加えた比を求め、各組3対1以上を合格条件とした。帯 #E4E1DA と赤 #CE311D は3.94、帯と残り #161616 は13.86、赤と残りは3.52、レイヤー欄 #D4D0C8 と赤は3.35。両倍率で同値。
- 画面点検表第2・4節。描きながら幅や濃さを確認し、その場で調整する。太さと不透明度は変更前後とも表示中のつまみを1回ドラッグ。Krita のツールバーと CLIP STUDIO PAINT のツールスライダーも直接調整できる。太さは道具の区別を明示し、不透明度は画面では短く読み上げ名には対象を残した。実際の読み上げ音声、使い心地は未検証。
- node tests/replay.mjs は1回実行。target/replay/run-vSxLxt の edit-erase.png で消しゴムの表示を確認。後の山の描画で消しゴムの太さ180pxを待って6秒で失敗（実値12px、終了値101）。ブラシの位置を使い続けていた再生処理を修正した。
- 修正後の cargo test --offline --locked -p theorenderer --features replay --bin theorenderer diameter_input_target は1件成功（0.89秒）。ブラシ14px、消しゴム180px、ブラシ320pxの順で再生用の座標から数値を入力。Clippyも再度成功。その後 node tests/replay.mjs をもう一度実行し、RTX 4080 SUPER の実ウィンドウで最後まで通った（23.7秒、target/replay/run-OyqzYk）。
- 今回変更しなかった点検項目。最近の作品の日付は開いた日時。太さと道具の不透明度はドラッグ中のEscで元の値に戻らない。白紙には描き始めの案内がなく、保存失敗時の案内には絵が画面に残る旨がない。復帰ボタンに「状態」の語が残る。

## OS 別の描画と作品の交換

- Windows x64、RTX 4080 SUPER。RUST_TEST_THREADS=4、cargo test --workspace --offline --locked で80件成功、失敗・無視0件。各本体合計55.32秒。THEORENDERER_WARP=1 でも80件成功、失敗・無視0件、71.37秒。書式、通常・replay の Clippy も成功。
- node tests/shaders.mjs --update で HLSL から生成。shader_hashes で DXC の ZIP、実行ファイル・DLL、生成済み5本の SHA-256 と再生成結果を照合。validate_spirv で4本を Naga で読み取り検証した。DXC がなければ再変換は SKIP と出る。Windows CI では --require-dxc で必須。
- Windows の通常と WARP の CROSS_OUTPUT に別々のフォルダを指定。portable_project で131×79、時刻1秒。両出力を CI と同じ入力構成に並べて CROSS_INPUT で比較した。差0/10,349画素、最大0、RGBAの平均絶対差0。もう一方の作品を開き直した結果も同じ。ここで用いた両出力は Windows のもの。
- node tests/replay.mjs は1回。target/replay/run-BPR1vu、elapsed-ms は96,807。前回停止した消しゴムの数値入力を含め完走。node tests/dist.mjs dist-next は Windows GUI、ライセンス153件。引数なしは終了値1。
- GitHub の公式タグを API で照合。checkout v6.0.2、cache v5.0.3、upload-artifact v4.6.2、download-artifact v4.3.0。PRでは Windows と Linux、手動では単独・両方・Mac を含む全OSを選択。Mac は手動だけ。Linux は lavapipe、Mac は Metal を指定。Mac の window は起動したアプリ自身の画像に swift tests/mac-window.swift で文字認識を行う。
- 2026-12-28、GitHub の Mac(Apple シリコン、Metal)で全試験とClippyに合格。拡張子のない動画をOSの機能で開くこと、書き出した動画の色を含む。本物の Mac での操作、日本語入力、筆圧、macOS 13以前は未検証。
- 以下はその前の記録。Mac と Linux は cargo tree による依存解決のみ。ビルド、保存・復旧、標準フォルダ選択、実フォントと欠落時の警告、Cmd、Mac の窓、GitHub Actions の実行、Windows と Linux 間の画素差は未検証。

## F6　2026-12-26　Windows

依頼の途中で自分の絵を直し、残したい所だけ選べるかを調べた。設定と作品の保存先は target 内。cargo test -p theo-assist --locked は8件成功、試験本体3.70秒。送信時の不透明度255を本人が90、返事が50に変更し、選ぶ前は案なし。返事を選び、保存・再開後に不透明度だけ採ると50、一度戻すと90。偽の子が始めた孫の遅延書き込みは取消後に起きなかった。

VS Code 拡張の codex-cli 0.180.0-alpha.5.1 で版、exec と resume のヘルプを確認。実際の依頼、画面、Mac、Linux は未検証。

F6 再点検。Windows で theo-assist の10件が成功。名前だけを外した時の別の欄と絵、伏せた項目への配線、文字の追加時の不透明度と合成方法、終了値0で完了通知がない時の読み直しを追加確認した。添付の試験はダミーのバイト列で、実画像の表示は未検証。対象クレートの fmt と clippy も成功。

## 白紙から二枚を仕上げる

Windows、GeForce RTX 4080 SUPER。夜の標本と渡り鳥を白紙から作り、保存した絵を開き直した。画面に使う原寸のRGBAとCLIのPNGを復号した結果は、どちらも差が0バイト。 [操作と途中の絵](../docs/Theorenderer-Walkthrough.md)
今回追加した shots の確認では、空の一覧と作品のある一覧の「見本」で、100%と150%の明るい文字と地の比が4.5対1以上かを測る。walkthrough の20〜26の画面と replay の途中画像は未生成。

- 2回目は Windows の既存画像 run-XVKvct を目視。次回は edit-work-150 の倍率の下端、scene-27-turn と drawing-28-leaves から picture までの線、gallery と reopened の絵を照合する。変更後の試験と撮影は未実施。

## レイヤー追加の再試験（未実施）

`node tests/replay.mjs` の edit で、倍率150%の「＋ 追加」と「レイヤーを追加」にポインターを移し、各ボタンが反応してから押す。追加前に描いた位置が新しい層では透明で、2枚目が選ばれていることを確かめる。

## 資料を貼り付けた直後の記録（未実施）

replay の references で画像を貼り付け、範囲や言葉を加えずに「全体を残す」を2回押す。記録が貼り付け直後は0件、押すたびに1件、2件になることを確かめる。

## 文字と保存先の撮影（再撮影前）

並べた文字の書体と揃え方、AIの返事を待つ間の色番号と作品寸法は、追加操作なしで読めるかを確認する。新規作成は保存先に「作品」と表示し、実際には試験用フォルダに作る。変更後の試験と画像確認は未実施。

## 資料を手元に残して作品を渡す

AIに送る絵を選ぶときは、`reference_attachment_requires_confirmation_and_can_be_removed` で依頼欄を開いたまま「2」で資料を開き、確認前・承認後・取り外し後の状態と「2」で制作に戻れることを調べる。`references_attachment_png` では幅860で資料を開いてから確認画面を撮る。修正後は未実行。

未検証。設定と作品の場所に加え、THEORENDERER_SHELF に専用の一時フォルダを指定する。core の storage::clips の試験で、一画素の自作画像とメモを保存し、作品の全ファイルを読む。棚がない場合も絵と色が残り、旧作品の移行を中断しても元の内容を開けること。書き出しは private_references_stay_out_of_exports、依頼は only_confirmed_picture_reaches_work_folder で生成物を読む。

## 資料を同じ記録で直す

一時棚を使い、`cargo test -p theo-core --locked storage::clips::tests` とアプリの `references_revise_same_note` を実行する。二つの編集状態、書き込み待ち、GIF・MOVの保管、2,048枚の途中中止、欠落、時間と順序、8 MiB超過を対象とする。中止・上限超過では保存済みの資料が変わらず、待機中の追加入力は残ること。未実行。

同じ一時棚を使う二つのプロセスで、題と感想、同じ感想、2秒を超える待機中の終了を調べる。作品ごとの文と棚の両方の文を照合する。棚から別の作品に読み込み、手で空行を入れた感想も全文で照合する。隠すと戻す操作では、待機後も資料の内容が変わらないことを調べる。古い印では Changed、ロック待ちでは Busy を期待する。画面は `references_two_windows_png` で幅1280と620の両方を `target/references` に出し、入力と警告の有無を確認する。未実行。

## 共通キーの確認手順

一時設定でEを描画と立体で押し、消しゴムと回転に分かれることを確認する。検索中、文字編集中、日本語変換中の削除で作品が変わらないこと、ボタン上でBackspaceだけが止まることを調べる。設定変更後は窓に戻って表示と操作を照合し、壊した後は既定に戻ることを調べる。検索中は日本語変換の下矢印とEnterで候補の選択や実行が起きないことを調べる。立体を複製し、絵の上でBackspaceを押して複製だけが消え、取り消すと戻ることを調べる。実ウィンドウの再生では `THEORENDERER_KEYS` に各試験専用のTheoフォルダを渡す。実測は未確認。

## 資料を絵で探す

資料一覧の `references_gallery_png` で自作画像100枚を貼り付け、1280×800 の通常幅と左欄を広げた状態、620×800 の一覧で別々の縮小図を押す。選択前後の行の位置、広げた欄の挿入線と Esc での中止も調べる。選んだ資料の番号、左上の空の色、縮小図の再利用を確認する。`list_only_shows_last_legacy_version` で感想を変えた二つの番号から新しい一件だけが残ることを確認する。未実行。

## 作品を開き直して動画と見比べる

白紙からの再開は `one_picture_roundtrip` で節目の名前を作った欄を閉じずに引く。MP4が毎秒30枚で6.2秒になり、先頭・節目・その後・末尾が本編と対応するかを調べる。再開前後の四枚、動き、二案、手で短くした範囲を照合する。範囲を延ばして取り消す操作は `current_picture_and_transparent_sequence`、動画と連番の枚数と末尾・先頭の往復は `end_matches_the_last_exported_frame` で調べる。[操作手順](../docs/Theorenderer-Walkthrough.md)。取り込み元ではLinuxで合格。統合後は未実行。

## 資料の曲の位置と波形

`cargo test -p theo-song` で自作の5形式、途中で切れたファイル、出力の代役、逆位相の波形と中止を調べる。実機は開かない。10分の波は [測定手順](../docs/tasks/song-parts.md) に従い、先頭と598秒で目印が1ミリ秒以内に収まり、波形計算のヒープ増加が32 MiB未満かを調べる。全OSで未実行、未測定。

## 絵を変えて戻す画面試験

同じ絵に手を入れた後、残したい線や動きが変わっていないかを次の操作で調べる。以下の表で追加した画素比較と狭い幅での操作は未実行。変更前の記録は2026-12-29、Windows の WARP で実行。組み立てを除き、`ui::scene::` の22件は並べて69〜72秒、`one_picture_roundtrip` は42秒、`join_picture` は38秒、`nodes_height` は10秒。同じ `ui::scene::` は四回のうち一回、途中で試験のプログラムがアクセス違反(0xc0000005)で終わり、続けた三回はすべて通った。原因は未特定。Windows で描画装置の作成と解放が別の場面の描画に重ならないよう、`ui::scene::` 内で装置を使う試験を直列にし、画面を閉じる前に描画完了を待つようにした。変更後は未実行。

|変更前の試験|作る人ができること（変更前後で共通）|変更後の試験|
|---|---|---|
|scene_screen、join_picture|天窓海岸を開く。物を動かすと絵が変わり、取り消して作業視点を変えても元の絵を出力できる。完成画面に戻れる|scene_screen|
|scene_screen|夕方の光で絵が変わる。個別色を使い、共有色に戻せる|scene_evening_light、scene_shared_color|
|scene_screen|カーソルを合わせた「輪郭光」が追加前に試せ、離すと元に戻る。二つ重ね、順を変え、一つを止めると直前の絵から変わる。全部外すと元の絵になる|scene_effects|
|scene_screen|平行投影と透視を切り替える。3Dの層を残して層と箱を足す|scene_projection、scene_layer_order|
|scene_screen|GLBで読めなかった部分を確認し、選んだ動きを途中で止めてその姿勢から再開する|scene_glb_pose|
|scene_screen、join_picture|白紙にGLBを追加して開き直せる。加筆した球のある作品に警告のない三角形を追加すると、球と加筆が残り、絵が変わる|glb_drop_and_reopen、join_picture|
|scene_screen|幅820で光・材質・撮影・効果の欄を開ける。夕方を押すと絵が変わり、輪郭光を追加できる|scene_narrow_controls|
|nodes_height|幅1280と900で高さから接続点を開ける。幅900で波をつなぎ、外して元の高さに戻し、取り消しとやり直しができる|nodes_height|
|join_picture|球への加筆、GLB、キーと再生、波と手直しを組み合わせ、画面に絵が出る。資料の色を試し、動画を送り、模擬案の一部を採って戻し、再開できる。格子の式を変え、PNGと保存後の絵を照合できる|join_picture|
|one_picture_roundtrip|白紙と資料を並べ、線と球を重ね、節目から動きをずらす。二案を比べ、本編を動画にし、閉じて開いても絵・時刻・動き・案・範囲が同じ。狭い幅で範囲を末尾に合わせられる|one_picture_roundtrip|

海岸以外の3D操作には320×200の球、白紙には320×180を使う。動画は186枚のまま。途中の画面の保存と比較用の画像の合成は行わない。文書に載せる画像の更新は[3Dの画面](../docs/tasks/f1-3d.md)を参照。

## 線を残して球を置く（D86）

draw_over_new_ball_and_continue は320×200の白紙に赤い線を引き、球を置いた中央とBで描き足した部分の画素を調べる。加筆を取り消し、次の一回で球と3Dの層が消えて元の層が選ばれることを確認する。ball_behind_clipped_ink_keeps_the_group_and_brush_target は球の追加を取り消してやり直した後も、3Dの層からBで組の中の切り抜いた線に戻る。ball_stays_in_front_of_solid_paint は全面を塗った紙の前に球を置く。glb_drop_and_reopen では取り込んだ立体も一度で戻す。いずれも未実行。

### D88　曲から浮かんだ画を残す

資料の画面で自作波を読み、範囲と言葉を残す。references_song_replay_range_png で取り消し、やり直し、保存、再開後の無音と記録を押したときの再生範囲、狭い画面を確認する。references_song_unsupported_and_missing_keep_words で未対応の形式での秒数入力、原本がないときの表示、同じ曲を戻した後の記録を確認する。出力は Player::silent を使う。Linuxで通し、広い画面と狭い画面の画像を見た。実機での聴取は未検証。

保存側は `interrupted_song_can_be_added_without_disturbing_another_copy` で別の窓の写しと旧版の作業場所を守り、ロック解放後にすぐ追加できることを調べる。`only_identical_audio_restores_the_original_and_keeps_the_interval` で同じ大きさの別の音を拒み、同じ音でだけ原本が戻り、題・並び順・範囲・言葉が残ることを調べる。Linuxで通した。

### 筆を動かしたときの追従（brush short）

通常計測5本のうち、入力を受けてタイルを送った15コマ。単位はms。待ちと各工程は重なる。GPUは送信直前から通知まで。画面転送単独は未計測のため、合成・転送から重ね直しと送信を引いた残りを併記する。

|項目|変更前 平均|変更前 中央値|変更後 平均|変更後 中央値|
|---|---:|---:|---:|---:|
|コマ間隔|2770.02|1199.41|||
|待ち（間隔−描画スレッドCPU）|2685.65|1183.78|||
|命令作成・bind groupなど|1780.15|21.00|||
|重ね直し|460.67|346.07|||
|GPU|259.87|268.38|||
|描画スレッドCPU|84.38|62.50|||
|submit|43.99|0.91|||
|画面転送を含む残り|23.39|1.65|||
|write_texture|5.99|4.08|||
|延べ転送枚数|60.6|38|||
|dispatch回数|122.2|77|||

### D88　鳴らしたまま描く

references_shelf_song_keeps_unfinished_words_when_switching_songs では、別の曲を見て戻った後、止めた位置から再開し、書きかけの言葉を残せることを調べる。資料の曲の一行（app の references/song/bar.rs）を無音の Player::silent で調べる。references_song_draw_and_listen_png は途中から鳴らして線を描き、先頭への移動、停止、再開、Space、閉じるを操作し、出力位置、線、選択、倍率、位置、取り消しを確認する。references_song_bar_narrow_png は曲名と各ボタンの収まりと波形への戻りを、references_song_stops_when_switching_projects は前の作品の出力停止を確認する。Linuxで通し、画像も見た。実機での聴取と筆の遅れは未検証。

## 白紙から書き出した絵を見直す

設定と作品は target 内の一時フォルダを使う。画面は1280×800、絵は320×180。長い記録用試験は `cargo test --locked -p theorenderer walk_three_pictures -- --ignored` で一度に流す。外部のAIには接続しない。

1. 水辺の灯りと反射を別の層に描き、不透明度を変える。
2. 球に環を描き重ね、撮影用カメラの高さを変える。
3. 自作の夕景に添えた言葉で別案を頼む。偽の返事から波の濃さだけを採り、表示を保つ。

動画は先頭と179コマ目（0始まり）を復号し、それぞれ対応する絵の方に近いことをRGBの差で判定する。一枚絵は波が表示されて不透明度60%の作品とPNGの全画素を照合する。画面は target/walk/1～3、操作と前の画面から変化した画素の外接矩形は target/walk/steps.tsv に残す。開始は0手。文字列の一括入力は1回、画像貼り付けはキー2回相当として数える。未実行。

scene_inspect_panels は自作の球を使い、1280×800 と 820×800 で配置・材質・光・効果と高さの計算欄の操作先を確認し、描画待ちの後に target/scene-panels に保存する。実行と画像の点検は未実施。

### 囲んだ所を見ながら言葉を書く（未実行）

自作の絵を囲み、変換中と確定後の記録を比べる。860×600で絵と欄が同時に見え、欄を開き直しても確定した言葉が残ることを確認する。囲みの内側から直すと同じ一件、外から引くと二件になる。案を捨てる操作はタブの右クリックと「案を捨てる」の2操作。

100　未実行。theo-core の eval::dynamics::range::tests で自作のばねを11〜75コマで固定。再読込後の区間内は元と一致し、外は入力変更を反映する。間隔7のキー化は各コマで差0.05以内。中止と不正な区間では変更なし。

自作の布に描き、0.5秒で「選択」から線を押し、端点を下へ6px動かす。反対の端は変わらず、消した所を一度で戻せること。箱の試験では取っ手と縁、筆圧で半径4pxになった線に半径1pxの消しゴムが届く範囲と一本消去を確認する。 未実行。

## GLBの動きを重ねる

walk_crossfade_and_wave_export は自作の腰と手の骨で、歩きからのつなぎ、上段への移動、強さの変更と取り消し、同じ時刻のPNG書き出しを照合する。画面は1280×800と860×600で target/motion-mix に保存する。未実行。
