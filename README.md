# Theorenderer

まだ形のない一枚の動く絵を、見て、変えて、比べながら、自分で良いと思える所まで進めるためのアプリです。3D、手描き、動きを一つの作品で扱うことを目指しています。

*An early-stage desktop app for making moving images that combine 3D, drawing and motion. The interface and documents are in Japanese.*

![3Dの海辺の作品を直している画面](docs/images/scene/coast-1280.png)

## 今の状態

開発の途中です(1.0.0より前)。版が上がると、操作や保存の形が変わることがあります。版ごとの変化は [変更の記録](CHANGELOG.md) にあります。

- **配布版(0.1.0)でできること**　作品を作る、レイヤーに描く、保存する、続きから開く、画面と同じ絵をPNGで書き出す
- **ソースコードから起動すると試せること**(次の版に入ります)
  - 3Dの物を置き、光、空気、材質、効果を変える
  - 筆、線、図形、文字で描き、3Dや写真と重ねる。囲んだ所だけを描き直す
  - 位置や色にキーを打って動かし、動く道筋や間を直す
  - 値の横から波や計算をつなぐ。同じ物をいくつも並べ、一つずつ直す
  - 画像や動画を縮小図から探し、共通の資料棚から別の作品の資料も選んで今の絵と左右に並べる。色、光、構図、動きを調べ、気に入った所を別案で試す
  - 別の案を並べて比べ、気に入った所だけ採る
  - 絵を見ながらAIに別の案を頼む(Codex CLIが要ります)
  - 画像、連番、動画を書き出す
- **作っている途中**　レイヤー欄の整理、ほかのツールとの資料棚の共有、途中を遅らせると後ろの動きも一緒に遅れる操作。順番は [機能をそろえる計画](docs/Theorenderer-Full-Plan.md) にあります
- 配布版(0.1.0)はWindowsだけです。MacとLinuxは、次の版から配る予定です

## 使い方

[Releases](https://github.com/inutamago-dogegg/theorenderer/releases/latest) から `windows-x64.zip` をダウンロードし、展開して `theorenderer.exe` を開きます。開発元の証明書がないため、初めて開くときに警告が出ます。「詳細情報」から「実行」を押してください。

1. 「新しい作品」で、名前、保存先、大きさを確かめて作ります。
2. Bで描く、Eで消す、Hで画面を動かす。ホイールで拡大と縮小ができます。
3. 描いた続きは自動で残ります。Ctrl+Sを押すと、後で戻れる時点が付きます。Ctrl+Kで操作を名前から探せます。

### 資料を手元に残して絵を渡す

「画像や動画を追加」でファイル、フォルダ、連番画像を選べます。ドロップや貼り付けもできます。貼り付けた絵には色と縦横の形、番号で名前が付き、選んだ行の下で直せます。動画の縮小図は先頭の一コマです。名前や分類が「…」で終わるときは、行にカーソルを重ねると全文を読めます。狭い画面では「資料と記録を探す」を開きます。

資料はドキュメントの「Theo Clips」に残ります。資料欄でツール名を検索し、画像や動画を選ぶと別の作品でも使えます。GIF、MOV、連番も選べます。連番は一件にまとまり、取り込み中は枚数の横の「中止」でやめられます。記録を開いて感想や囲みを直し、「ここを残す」で同じ記録を更新できます。保存できなかったときは、資料画面の下に理由と次の操作が表示されます。右クリックで棚から隠し、「非表示」で検索して戻せます。絵として置いた画像は作品に含まれます。古い作品で移行の案内が出たら、移し終えるまでフォルダを渡さず、絵だけを書き出してください。書き出し設定に作品名や素材の一覧は入りません。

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

ノードの画面試験では、通常幅と狭い幅で、高さに波をつなぐ操作と街灯の列を選び直す操作を確かめます。[ノードの検証記録](tests/nodes/VALIDATION.md)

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
