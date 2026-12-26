# F1〜F6 に共通の決まり

読む順: `docs/Theorenderer-Full-Plan.md`、`docs/Theorenderer-Core.md`(土台の入口)、`docs/Theorenderer-Feature-List.md` の担当の番号、`.claude/skills/theo-workflow/ui-check.md`、依頼文に挙げた設計書。

- **目的は、本人が一つの作品を作り切れること。** 機能があることではなく、依頼文の「通す作業」が最初から最後までできることを完了とする。
- 担当の番号は「先に通す」と「続けて足す」に分けてある。先に通すものを保存と復帰まで終えてcommitし、続けて足すものへ進む。できなかった番号は理由を添えて一覧に残す。黙って減らさない。
- 値は、土台の値の表に足す。設定欄、キー、ノード、案、AIのどこからでも動く形にし、別の持ち方を作らない。
- 画面は自分のファイル(`crates/app/src/ui/<機能>.rs` とその下)に足す。土台やほかの機能のファイルは、登録の一行と小さな直しに留め、大きく変えたいときは報告する。
- 操作は定番に合わせる。3DはUnityとBlender、描画はCLIP STUDIO PAINTとFigma、時間はAfter Effects、ノードはUnreal EngineとBlender、資料はPureRef。仮に決めた使い勝手は、定番の例と一緒に報告する。
- 押しても何も起きないボタン、見本だけの結果、あとで作る印を残さない。
- 重い処理は画面を止めない。進み具合が分からないものに割合を出さない。
- 試験: 計算と保存の試験、画面の試験、`replay` での本物のウィンドウの通し。画像を `docs/images/<機能>/` に残し、自分で見て、`ui-check.md` の全項目を点検して直す。
- 報告は30行以内。通した作業、番号ごとの状態、試験、測った速さ、仮に決めた点、未検証。

## 作品に入力し、結果を受け取る（F0 画面登録・第2回）

複数の物を選び、位置の一軸だけをそろえたい。ドラッグ一回で確定し、Escなら元のまま。文字は入力して確定するまで一回の編集として扱う。[Unity](https://docs.unity3d.com/es/2021.1/Manual/EditingValueProperties.html)と[Blender](https://docs.blender.org/manual/en/latest/interface/controls/buttons/fields.html)と同じく、数値は一回のドラッグで動かせる。絵を見ながら決められるよう、設定欄と作品上の矢印は同じ仮の値を使う。ドラッグ中は開始時からの編集列を毎回 `doc.preview_ops(ops)` に渡し、描画・評価は `doc.displayed()` を読む。放したら `commit_preview()`、Esc なら `cancel_preview()`。保存は常に確定済みの作品を読む。節は開いた状態から始める。

- 機能内に `#[derive(Default)] pub(super) struct State` を置き、`registry::View` に `pub scene: scene::State,` のように一行足す。作品ごとに `doc.state.scene` で参照する。保存する内容は作品側に置く。
- `section(対象の種類, "配置", &["position.x", "position.y"])` で節を作る。順序は節の登録順。未指定の行は末尾。画面は `screen("references", "資料", draw)` で登録する。
- `receiver` は画面か欄と入力の種類を組にする。GLB、画像、動画のファイルは裏で作品に写し、成功したときだけ `Input::Asset(id)` と元の画面座標を渡す。内容は `Project::asset_file(id)` で読む。フォルダとテキストファイルはパスで、貼り付け画像と文字はそのまま渡す。文字欄への貼り付けを優先する。
- `sample` は渡された作品名で毎回新しい作品を作る関数を受け取る。同名なら連番にする。見本を選ぶまで作品は作らない。
- `start_job` に渡す処理は `report` に作業名と分かる場合だけ割合を渡し、`cancelled` を途中で確認する。作品に直接書き込まず編集列を返す。同じ作品の現在の状態で列全体を検証し、一回の編集で反映する。対象が消えた場合などは一部だけ反映せず、理由と次の操作を伝える。閉じる際は編集に戻るか、処理を取りやめて閉じるか選ぶ。

実機のファイル操作と画面の目視は未検証。通常起動では機能の登録が空のため追加の入口は出ない。
