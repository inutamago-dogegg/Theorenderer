# Theorenderer

まだ形のない一枚の動く絵を、見て、変えて、比べながら、自分で良いと思える所まで進めるためのアプリです。3D、手描き、動きを一つの作品で扱うことを目指しています。

*An early-stage desktop app for making moving images that combine 3D, drawing and motion. The interface and documents are in Japanese.*

![3Dの海辺の作品を直している画面](docs/images/scene/coast-1280.png)

## 今の状態

開発の途中です(1.0.0より前)。版が上がると、操作や保存の形が変わることがあります。版ごとの変化は [変更の記録](CHANGELOG.md) にあります。

- **配布版(0.1.0)でできること**　作品を作る、レイヤーに描く、保存する、続きから開く、画面と同じ絵をPNGで書き出す
- **ソースコードから起動すると試せること**(次の版に入ります)
  - 3Dの物を置き、光、空気、材質、効果を変える。レイヤー欄で中の物を選び、設定欄で名前を変える
  - 筆、線、図形、文字で描き、レイヤーを重ねて3Dや写真と組み合わせる。囲んだ所だけを描き直す
  - 位置や色にキーを打って動かし、動く道筋や間を直す
  - 値の横から波や計算をつなぐ。同じ物をいくつも並べ、一つずつ直す
  - 画像や動画を取り込み、共通の資料棚から別の作品の資料も選んで今の絵と左右に並べる。色、光、構図、動きを調べ、気に入った所を別案で試す
  - 別の案を並べて比べ、気に入った所だけ採る
  - 絵を見ながらAIに別の案を頼む(Codex CLIが要ります)
  - 画像、連番、動画を書き出す
- **作っている途中**　レイヤー欄の整理、ほかのツールとの資料棚の共有。順番は [機能をそろえる計画](docs/Theorenderer-Full-Plan.md) にあります
- 配布版(0.1.0)はWindowsだけです。MacとLinuxは、次の版から配る予定です

## 使い方

開発版では、レイヤー欄の立方体を押すと中の物を開閉できます。3Dレイヤーの行の下半分に別のレイヤーを落とすと、中の物ごとまとまった3Dレイヤーの下に置けます。物の名前を編集中にEscを押すと、選択を残して名前を元に戻せます。一覧で物を選ぶと「層の不透明度」でその3Dレイヤー全体の濃さを変えられます。Shiftを押しながら物を複数選び、選んだ行を右クリックするか「＋」を押すと組にできます。組を選ぶと「−」で解けます。

[Releases](https://github.com/inutamago-dogegg/theorenderer/releases/latest) から `windows-x64.zip` をダウンロードし、展開して `theorenderer.exe` を開きます。開発元の証明書がないため、初めて開くときに警告が出ます。「詳細情報」から「実行」を押してください。

1. 「新しい作品」（Ctrl+N）で、名前、保存先、大きさを確かめて作ります。
2. Bで描く、Eで消す、Hで画面を動かす。ホイールで拡大と縮小ができます。
3. 描いた続きは自動で残ります。Ctrl+Sを押すと、後で戻れる時点が付きます。Ctrl+Kで操作を名前から探し、今の画面で使えるキーを確認できます。

Shift+1で全体を表示します。Ctrl+Zで元に戻し、Ctrl+YまたはCtrl+Shift+Zでやり直せます。立体、計算や配線、時間のキーを選んだときは、DeleteまたはBackspaceで削除できます。MacではCtrlを⌘に読み替えます。[場面ごとのキーと共通設定](docs/Theorenderer-UX.md#操作を探してキーで試す)も参照してください。

### ソースコードから起動して絵を調整する

レイヤー欄の「＋ 追加」で描き込み先を増やせます。行を右クリックすると複製できます。「レイヤーの不透明度」を下げると、筆の濃さを変えずに層全体を薄くできます。

並べた文字の書体や文字揃えは右の欄で確認できます。書き出した絵では先頭の文字もほかの文字と同じ濃さになります。

「並べる」で街灯を追加すると、一本ずつ位置や色を直せます。「計算で動かす」で高さや色を計算につなげます。計算欄を開くと、3Dでも描いた絵でも作品全体が収まります。配線を縮小したままでも、欄の上部にある「線を外す」で選んだ値の接続を外せます。「水門」も開けます。

時間の帯で「止まる」などの節目を前後に引くと、同じ物の後の動きも間隔を保って移ります。引いたままShiftを押したり離したりして、後の動きを元の時刻に残す場合と[絵と帯で見比べられます](docs/Theorenderer-Motion.md#止まる時刻を変えて跳ね方を比べるd74)。節目に結んだキーはどちらでも一緒に動きます。Escで中止し、確定後はCtrl+Zで作品の長さごと戻せます。

### 資料を手元に残して絵を渡す

資料はドキュメントの「Theo Clips」に残ります。資料欄でツール名を検索し、画像や動画を選ぶと別の作品でも使えます。3Dの物を選んだまま「2」で資料を開き、見比べたらEscで元の画面に戻れます。GIF、MOV、連番も選べます。連番は一件にまとまり、取り込み中は枚数の横の「中止」でやめられます。記録を開いて感想や囲みを直し、「ここを残す」で同じ記録を更新できます。保存できなかったときは、資料画面の下に理由と次の操作が表示されます。右クリックで棚から隠し、「非表示」で検索して戻せます。絵として置いた画像は作品に含まれます。古い作品で移行の案内が出たら、移し終えるまでフォルダを渡さず、絵だけを書き出してください。書き出し設定に作品名や素材の一覧は入りません。

AIに資料を一コマだけ見せるには、作品画面で「AIに頼む」を開き、「資料」に移ります。見せたいところで止め、「今の資料を確認する」で絵を見て「この資料の一コマを送る」を選びます。「絵を外す」で取り下げられます。文をコピーしても絵は付きません。

## 開発

Rust(2024 edition)と、WindowsではVisual StudioのC++ビルドツールが要ります。描画はWindowsでDirect3D 12、LinuxでVulkan、MacでMetalを使います。動画は、WindowsとMacではOSの機能で開き、Linuxと、OSが開けない形式ではFFmpegを使います。試験にもFFmpegが要ります。

```powershell
cargo run --release --locked -p theorenderer   # 起動する
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

GitHub の全試験では、普段使う資料棚に試験の絵が混ざらないよう、`target/tmp` 内にプロセスごとの資料棚を作ります。

作品をコマンドで書き出すときは `theorenderer render <作品フォルダ> --time <秒> --out <png>` を使います。試験の環境と、描画のプログラム(HLSL)を直すときの手順は [試験の結果](tests/VALIDATION.md) にあります。

共通部品の全機能は `cargo test --locked -p theocore --all-features` で試験します。作品の編集を扱う `theo-core` は別のパッケージです。

実ウィンドウの試験（`node tests/replay.mjs`）では、描いた上に空のレイヤーを追加し、そのまま新しいレイヤーに描けることを確かめます。道具を閉じて開き直した後も、資料を含む初期のタブがすべてそろうことを確認します。
資料の試験では、画像を貼り付けただけでは記録が増えず、「ここを残す」を押すたびに1件ずつ増えることを確かめます。

通常幅と狭い幅で、高さの記録を始める操作、高さに波をつなぐ操作、街灯の列を選び直す操作を確かめます。レイヤー一覧は、5行分の高さがあり、選んだ物を含む5行以上が上下とも欠けずに見えるかを調べます。[ノードの検証記録](tests/nodes/VALIDATION.md)

配布版は、`crates/app/Cargo.toml` の `version` を上げてmainに入れると、GitHubが作ってReleasesに出します。番号は、直しだけなら末尾、機能を足したときや操作が変わったときは真ん中を上げます。

## 文書

- [目的](docs/Theorenderer-Purpose.md)、[機能をそろえる計画](docs/Theorenderer-Full-Plan.md)、[変更の記録](CHANGELOG.md)
- [白紙から小さな絵を仕上げる記録](docs/Theorenderer-Walkthrough.md)、[資料の画像と動画](docs/Theorenderer-Media.md)、[棚の連番画像の保存形式](docs/tasks/theocore-5-shelf-format.md)
- [画面と操作](docs/Theorenderer-UX.md)、[内部の設計](docs/Theorenderer-Architecture.md)、[動きのデータ](docs/Theorenderer-Motion.md)
- [要件と試験の対応](tests/ACCEPTANCE.md)、[試験の結果](tests/VALIDATION.md)
- `mocks/` は操作の見本で、製品とは別です([見本の使い方](docs/Theorenderer-Guide.md))

不具合の報告と要望は [Issues](https://github.com/inutamago-dogegg/theorenderer/issues) へどうぞ。プルリクエストは受け付けていません。詳しくは [参加について](CONTRIBUTING.md) と [安全上の問題の知らせ方](SECURITY.md) にあります。

## Theoシリーズ

作る人が、自分で心から面白いと思えるものを、一人で考えるより先まで作れるようにするための道具です。どれも単独で動きます。

| 道具 | 作るもの | 今 |
|---|---|---|
| [Theorenone](https://github.com/inutamago-dogegg/Theorenone) | 音楽 | 配布版あり |
| Theopuzzle | 謎、ひらめき | 非公開で開発中 |
| [Theorenderer](https://github.com/inutamago-dogegg/theorenderer) | 映像と絵 | 初期の配布版あり |
| [Theotale](https://github.com/inutamago-dogegg/theotale) | 物語と世界設定 | 設計とモック |
| [Theoreate / Theocore](https://github.com/inutamago-dogegg/theoreate) | 全部をまとめて動かすハブと、共通の部品 | 共通の部品を開発中 |

## ライセンス

ソースコード、文書、画像は、**読むために公開しています。オープンソースではありません**。複製、改変、再配布には作者の許可が要ります。配布版は無料で使えます(仕事でも可)。作った作品の権利は、作った人にあります。使っている部品の許諾文は、配布版の中の `licenses` フォルダにあります。全文は [LICENSE](LICENSE) にあります。
