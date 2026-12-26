# F1〜F6 に共通の決まり

読む順: `docs/Theorenderer-Full-Plan.md`、`docs/Theorenderer-Core.md`(土台の入口)、`docs/Theorenderer-Feature-List.md` の担当の番号、`.claude/skills/theo-workflow/ui-check.md`、依頼文に挙げた設計書。

- **目的は、本人が一つの作品を作り切れること。** 機能があることではなく、依頼文の「通す作業」が最初から最後までできることを完了とする。
- 担当の番号は「先に通す」と「続けて足す」に分けてある。先に通すものを保存と復帰まで終えてcommitし、続けて足すものへ進む。できなかった番号は理由を添えて一覧に残す。黙って減らさない。
- 値は、土台の値の表に足す。設定欄、キー、ノード、案、AIのどこからでも動く形にし、別の持ち方を作らない。
- [担当ファイル、画面の登録と試験](../Theorenderer-Core.md#feature-entry)に従う。共通部分の大きな変更は先に報告する。
- 操作は定番に合わせる。3DはUnityとBlender、描画はCLIP STUDIO PAINTとFigma、時間はAfter Effects、ノードはUnreal EngineとBlender、資料はPureRef。仮に決めた使い勝手は、定番の例と一緒に報告する。
- 押しても何も起きないボタン、見本だけの結果、あとで作る印を残さない。
- 重い処理は画面を止めない。進み具合が分からないものに割合を出さない。
- 試験: 計算と保存の試験、画面の試験、`replay` での本物のウィンドウの通し。画像を `docs/images/<機能>/` に残し、自分で見て、`ui-check.md` の全項目を点検して直す。
- 報告は30行以内。通した作業、番号ごとの状態、試験、測った速さ、仮に決めた点、未検証。
