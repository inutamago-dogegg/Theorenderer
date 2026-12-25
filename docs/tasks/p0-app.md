# 依頼: Theorenderer P0 の実装

## 目的と読む文書

Windowsアプリの最初の版を作る。「プロジェクトを作る、描く、保存する、閉じる、開き直すと前回の画面に戻る」を実際に通す。

`AGENTS.md`、`docs/Theorenderer-P0.md`(今回の要件。R1〜R11)を最初に読む。次に `docs/Theorenderer-Layout.md`、`docs/Theorenderer-UX.md` 第2節の配色、`docs/Theorenderer-Architecture.md` 第3節。画面の見た目は `mocks/Theorenderer-Layout.html` のA(下に置く)に合わせる。モックのB・Cは不採用。P0の文書とほかの文書が食い違うときはP0を優先し、報告に書く。

## 範囲

- 変えてよい: `Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml`、`.gitignore`、`crates/`、`tests/`、`.github/workflows/`、`docs/Theorenderer-P0.md` の第4節「描画基盤の選び方」への結果の追記。
- 変えない: ほかの文書、`mocks/`、このリポジトリの外。commitとpushはしない。
- 使い勝手の判断が新しく必要になったら、既存ツールの定番で仮に作り、選択肢を報告する。P0の範囲外の機能やボタンは足さない。

## 技術

- Rustのワークスペース。`crates/core`(画面とGPUに依存しない)、`crates/render`、`crates/app`(実行ファイル名 `theorenderer`)。
- 候補は eframe / egui 0.38.1(wgpu 30系)、egui_dock 0.23、egui_kittest。版と機能は実際のcrateのソースで確かめ、記憶でAPIを書かない。Theorenderer自身のシェーダーはHLSLで書き、DXCでDXILにしてwgpuのDirect3D 12経路へ渡す。wgpuの実験的な機能を使う場合は、有効にする範囲と `unsafe` の理由をコメントに残す。DXCのDLLの入手元、版、ライセンスを記録し、配布物に入れられる形にする。
- 日本語フォントは同梱せず、Windowsに入っているものを実行時に読む。
- 取り消しは変わった画素のタイルだけを持つ。レイヤー全体の複製を一筆ごとに作らない。
- 一筆の不透明度は、重なった所で濃くならない。点の間隔が見えない。速く動かしても線が途切れない。
- 保存と復旧の書き込みで描画を止めない。
- 動きは `core` の一つの境界(時刻を渡すと値が返る)の後ろに置き、普通のキーの実装だけを入れる。画面はまだ付けない。
- ソースのコメントは、理由が読み取れない所だけに短く書く。

## 順番

各段階の終わりで試験を通してから次へ進む。

1. **描画基盤**　P0第4節の四つの確認。通らなければ、そこで止まって理由を報告する。
2. **core**　作品、編集操作、取り消し、保存、復旧、キーの評価。保存の途中の各段階で失敗させ、前の版が開けることを試験する。
3. **render と CLI**　`theorenderer render <作品フォルダ> --time <秒> --out <png>`。画面用の経路と同じ処理で画素が一致すること、透明の縁に黒や白がにじまないことを試験する。
4. **app**　管理画面、作品の画面、欄の移動、Ctrl+K、閉じるときの確認、復帰、異常終了後の選択。
5. **試験と記録**　`tests/ACCEPTANCE.md` に要件ごとの実装箇所と試験、`tests/VALIDATION.md` に環境、手順、期待値、実測。確かめていないことは「未検証」と書く。
6. **GitHubの自動試験**　`.github/workflows/test.yml`。コードを変えたプルリクエストと手動実行だけ、windows-latest、同じ枝の古い実行は止める、キャッシュを使う、制限時間30分。描画の試験はWARPで動かす。`cargo fmt --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`。

試験で使う作品と設定は一時フォルダに置き、本人の「ドキュメント」とAppDataに書かない。設定の場所は環境変数か引数で差し替えられるようにする。試験を消す、飛ばす、条件を緩めることで通さない。直している間は失敗した試験だけを動かし、全体は最後に一度動かす。

## 完了条件

- 上の三つのコマンドが通る。
- `cargo build --release` でできた実行ファイルが、開発用SDKの場所を参照せずに起動する。
- 1920×1080と3840×2160の作品で、太さ12pxと200pxの筆の、入力から描画の指示までの時間を測り、中央値と95パーセンタイルを書く。

## 報告

日本語で30行以内。段階ごとの結果、試験の件数と結果、選んだ描画基盤と理由、仮に決めた使い勝手、未検証の点、次に直すべき点。
