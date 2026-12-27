# Theorenderer

まだ形のない一枚の動く絵を、見て、変えて、比べながら、自分で良いと思える所まで進めるためのアプリです。3D、手描き、動きを一つの作品で扱うことを目指しています。

*An early-stage desktop app for making moving images that combine 3D, drawing and motion. The interface and documents are in Japanese.*

![3Dの海辺の作品を直している画面](docs/images/scene/coast-1280.png)

## 今の状態

開発の途中です(1.0.0より前)。版が上がると、操作や保存の形が変わることがあります。版ごとの変化は [変更の記録](CHANGELOG.md) にあります。

- **配布版(0.1.0)でできること**　作品を作る、レイヤーに描く、保存する、続きから開く、画面と同じ絵をPNGで書き出す
- **ソースコードから起動すると試せること**(次の版に入ります)
  - レイヤー欄の「不透明度」で、ブラシの濃さを変えずに選んだレイヤー全体を薄くできます。
  - 3Dの物を置き、光、空気、材質、効果を変える
  - 3Dレイヤーを開いて中の物を選び、設定欄の上で名前を変える。欄を縮めても、選んだ物が見えるように一覧の先頭を行の境目に揃えます。
  - 線と図形を描き、3Dと重ねる
  - 位置や色にキーを打って動かし、動く道筋や間を直す
  - 画像と動画を資料に取り込み、色、光、構図、動きを調べる(資料と記録は、自分のパソコンの中にだけ残ります)
  - 別の案を並べて比べ、気に入った所だけ採る
  - 選んだ所の別の案をAIに頼む(Codex CLIが要ります)
  - 画像、連番、動画を書き出す
- **作っている途中**　ノード、筆の種類、画面の整理。順番は [機能をそろえる計画](docs/Theorenderer-Full-Plan.md) にあります
- 配布版(0.1.0)はWindowsだけです。MacとLinuxは、次の版から配る予定です

## 使い方

開発版では、レイヤー欄の立方体を押すと中の物を開閉できます。3Dレイヤーの行の下半分に別のレイヤーを落とすと、中の物ごとまとまった3Dレイヤーの下に置けます。物の名前を編集中にEscを押すと、選択を残して名前を元に戻せます。一覧で物を選ぶと「層の不透明度」でその3Dレイヤー全体の濃さを変えられます。Shiftを押しながら物を複数選び、選んだ行を右クリックするか「＋」を押すと組にできます。組を選ぶと「−」で解けます。

[Releases](https://github.com/inutamago-dogegg/theorenderer/releases/latest) から `windows-x64.zip` をダウンロードし、展開して `theorenderer.exe` を開きます。開発元の証明書がないため、初めて開くときに警告が出ます。「詳細情報」から「実行」を押してください。

1. 「新しい作品」で、名前、保存先、大きさを確かめて作ります。
2. Bで描く、Eで消す、Hで画面を動かす。ホイールで拡大と縮小ができます。
3. 描いた続きは自動で残ります。Ctrl+Sを押すと、後で戻れる時点が付きます。Ctrl+Kで操作を名前から探せます。

## 開発

Rust(2024 edition)と、WindowsではVisual StudioのC++ビルドツールが要ります。描画はWindowsでDirect3D 12、LinuxでVulkan、MacでMetalを使います。動画は、WindowsとMacではOSの機能で開き、Linuxと、OSが開けない形式ではFFmpegを使います。試験にもFFmpegが要ります。

```powershell
cargo run --release --locked -p theorenderer   # 起動する
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

作品をコマンドで書き出すときは `theorenderer render <作品フォルダ> --time <秒> --out <png>` を使います。試験の環境と、描画のプログラム(HLSL)を直すときの手順は [試験の結果](tests/VALIDATION.md) にあります。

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
