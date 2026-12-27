# Theorenderer

まだ形のない一枚の動く絵を、見て、変えて、比べながら、自分で良いと思える所まで進めるためのアプリです。3D、手描き、動きを一つの作品で扱うことを目指しています。

*An early-stage desktop app for making moving images that combine 3D, drawing and motion. The interface and documents are in Japanese.*

![3Dの海辺の作品を直している画面](docs/images/scene/coast-1280.png)

## 今の状態

開発の途中です(1.0.0より前)。版が上がると、操作や保存の形が変わることがあります。版ごとの変化は [変更の記録](CHANGELOG.md) にあります。

- **配布版(0.1.0)でできること**　作品を作る、レイヤーに描く、保存する、続きから開く、画面と同じ絵をPNGで書き出す
- **ソースコードから起動すると試せること**(次の版に入ります)
  - 並べた文字の書体や文字揃えを右の欄で確認できます。先頭の文字もほかの文字と同じ濃さで書き出せます。
  - 「並べる」で街灯を追加し、そのまま一本ずつ位置や色を直せます。「計算で動かす」で高さや色を計算につなげます。見本「水門」も開けます。
  - レイヤー欄の「＋ 追加」で描き込み先を増やし、行を右クリックして複製する。「レイヤーの不透明度」で筆の濃さを変えずに層全体を薄くする
  - AIに見せる一コマを、送る前に絵で確かめて外せます
  - 3Dの物を置き、光、空気、材質、効果を変える
  - 線と図形を描き、3Dと重ねる
  - 絵の右側で筆と色を選び、囲んだ所だけ描き直す。移動を残すには画面を切り替える前にEnterで確定する。写真に横書きや縦書きの題を重ねる
  - 上の帯で筆を選び、太さと不透明度を調整する
  - 位置や色にキーを打って動かし、動く道筋や間を直す
  - 値の横から波やHLSLの式をつなぐ。並べた図形の位置やレイヤーの不透明度を、計算を残したまま手直しする。HLSLの入力値を変えると、前の試し描きを見分けられる
  - 画像や動画を資料にして、色、光、構図、動きを調べる。気になる所を囲み、言葉を残し、色を測って、今の作品の別案で試す。資料と記録は手元の作品フォルダに残るので、絵だけを渡すときは書き出したファイルを使う
  - 別の案を並べて比べ、気に入った所だけ採る
  - 絵を見ながらAIに別の案を頼み、届いた案を本編と並べる。絵を添えるときは「送るものを選ぶ」を開きます(Codex CLIが要ります)
  - 画像、連番、動画を書き出す
- **作っている途中**　ノード、筆の種類、画面の整理。順番は [機能をそろえる計画](docs/Theorenderer-Full-Plan.md) にあります
- 配布版(0.1.0)はWindowsだけです。MacとLinuxは、次の版から配る予定です

## 使い方

[Releases](https://github.com/inutamago-dogegg/theorenderer/releases/latest) から `windows-x64.zip` をダウンロードし、展開して `theorenderer.exe` を開きます。開発元の証明書がないため、初めて開くときに警告が出ます。「詳細情報」から「実行」を押してください。

1. 「新しい作品」で、名前、保存先、大きさを確かめて作ります。
2. Bで描く、Eで消す、Hで画面を動かす。ホイールで拡大と縮小ができます。
3. 描いた続きは自動で残ります。Ctrl+Sを押すと、後で戻れる時点が付きます。Ctrl+Kで操作を名前から探せます。

### 資料を手元に残して絵を渡す

資料とメモは作品フォルダに残ります。人に絵を渡すときは書き出したファイルを使ってください。書き出し設定に作品名や素材の一覧は入りません。

AIに資料を一コマだけ見せるには、作品画面で「AIに頼む」を開き、「資料」に移ります。見せたいところで止め、「今の資料を確認する」で絵を見て「この資料の一コマを送る」を選びます。「絵を外す」で取り下げられます。文をコピーしても絵は付きません。

## 開発

Rust(2024 edition)と、WindowsではVisual StudioのC++ビルドツールが要ります。描画はWindowsでDirect3D 12、LinuxでVulkan、MacでMetalを使います。動画は、WindowsとMacではOSの機能で開き、Linuxと、OSが開けない形式ではFFmpegを使います。試験にもFFmpegが要ります。

```powershell
cargo run --release --locked -p theorenderer   # 起動する
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

作品をコマンドで書き出すときは `theorenderer render <作品フォルダ> --time <秒> --out <png>` を使います。試験の環境と、描画のプログラム(HLSL)を直すときの手順は [試験の結果](tests/VALIDATION.md) にあります。

共通部品の全機能は `cargo test --locked -p theocore --all-features` で試験します。作品の編集を扱う `theo-core` は別のパッケージです。

実ウィンドウの試験（`node tests/replay.mjs`）では、描いた上に空のレイヤーを追加し、そのまま新しいレイヤーに描けることを確かめます。道具を閉じて開き直した後も、資料を含む初期のタブがすべてそろうことを確認します。
資料の試験では、画像を貼り付けただけでは記録が増えず、「ここを残す」を押すたびに1件ずつ増えることを確かめます。

ノードの画面試験では、通常幅と狭い幅で、高さに波をつなぐ操作と街灯の列を選び直す操作を確かめます。[ノードの検証記録](tests/nodes/VALIDATION.md)

配布版は、`crates/app/Cargo.toml` の `version` を上げてmainに入れると、GitHubが作ってReleasesに出します。番号は、直しだけなら末尾、機能を足したときや操作が変わったときは真ん中を上げます。

## 文書

- [目的](docs/Theorenderer-Purpose.md)、[機能をそろえる計画](docs/Theorenderer-Full-Plan.md)、[変更の記録](CHANGELOG.md)
- [白紙から小さな絵を仕上げる記録](docs/Theorenderer-Walkthrough.md)、[資料の画像と動画](docs/Theorenderer-Media.md)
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
