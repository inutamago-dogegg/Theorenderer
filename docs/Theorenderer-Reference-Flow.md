# 気になる所を囲み、自分の絵で試す（配置の提案）

絵に惹かれた瞬間に、理由がまだ分からなくても場所を残したい。あとで囲みと自分の言葉を見て、色を一つ試し、元の絵と比べる。

資料を開いたら、そのままドラッグで囲む。離すと言葉を書ける。絵全体なら「言葉を添える」から始める。言葉を省いて「ここを残す」ことも、記録せずに測ることもできる。囲みの途中は Esc で戻る。

上下に道具を並べた画面では、測った後に記録のボタンが切れた。記録の入口を絵の上に置き、白黒や左右の比較は「見方を変える」にまとめる案。白黒にするには従来より一押し増える。左欄では資料全体の縮小図の下に、選んだ静止画の囲みを見せる。動画の一覧には先頭の一コマを使い、記録した場面は時刻で探す。

[Windows の切り取り](https://support.microsoft.com/en-us/windows/apps/use-snipping-tool-to-capture-screenshots)と[Mac の範囲選択](https://support.apple.com/en-gb/102646)は、四角を選ぶ状態からドラッグ一回。資料も変更前後ともにドラッグ一回。囲んで言葉を書き残すまでの設計上の手順は、ドラッグ、入力欄を押す、文字入力、記録を押す。変更前は下端が切れるとスクロールも必要だった。

## 名前を覚えていない絵を探す

見比べるとき、覚えている色や形から一枚を選びたい。[Adobe Bridge](https://helpx.adobe.com/bridge/desktop/workspaces-and-panels/adjust-content-panel-display.html) の縮小図と名前、[Finder](https://support.apple.com/guide/mac-help/organize-your-files-in-the-finder-mchle9f0a1b2/mac) の選択と大きなプレビューを参考にした。文字だけの一覧では同名の絵を順に開く必要がある。縮小図と名前を同じ行に置き、見えている絵は一押しで選ぶ。狭い画面では従来どおり「資料と記録を探す」を先に開く。

追加は一押しから「画像や動画を追加」→種類の二押しになる。ドロップと貼り付けは一操作のまま。貼り付けた絵には平均色、縦横の形、番号で名前が付く。選んだ行の下で直せる。読み込み中も名前から選べる。感想を直しても棚には最新の一件を表示し、古い版は消さない。名前や分類が長いときは末尾を「…」にし、行にカーソルを重ねると全文が読める。隣の絵も見比べられるように行間を詰め、幅が足りるときは名前欄の横に、狭いときはその下に「上へ」「下へ」を置く。どちらも名前欄と同じ高さにする。選択は引き続き一押し。変更後の表示と待ち時間は未検証。

前に囲んだ絵を探すときは、縮小図の横の「囲みあり」と分類を目印にする。作品と棚の両方にある資料は作品の行から選べる。棚の読み込みが終わった時点で重複を除き、前に開けなかった縮小図は棚の更新後に再度読み込む。

## 次の確認

資料画面の試験 `references_follow_interest_png` で、1280×800 と 620×800 の両方で囲み、記入、保存、再選択、空の色を試すところまで進める。元の空が変わらず、案の空だけ変わることを確認する。

| 操作 | 1280×800 | 620×800 |
|---|---|---|
| 絵を開く | [広い画面](images/references/interest-wide-1-view.png) | [狭い画面](images/references/interest-narrow-1-view.png) |
| 資料の情報を見る | [広い画面](images/references/interest-wide-1-info.png) | [狭い画面](images/references/interest-narrow-1-info.png) |
| 囲んで書く | [広い画面](images/references/interest-wide-2-words.png) | [狭い画面](images/references/interest-narrow-2-words.png) |
| 記録を探す | [広い画面](images/references/interest-wide-3-saved.png) | [狭い画面](images/references/interest-narrow-3-saved.png) |
| 色を見る | [広い画面](images/references/interest-wide-4-palette.png) | [狭い画面](images/references/interest-narrow-4-palette.png) |
| 試す場所を選ぶ | [広い画面](images/references/interest-wide-4-target.png) | [狭い画面](images/references/interest-narrow-4-target.png) |
| 元と比べる | [広い画面](images/references/interest-wide-5-trial.png) | [狭い画面](images/references/interest-narrow-5-trial.png) |

[棚を開けないとき](images/references/shelf-unavailable.png)も、作品にある資料は見られる。

`references_search_png` と `references_png` がそれぞれ `compare-wide.png` と `compare-narrow.png` に変更前を左、変更後を右に並べる。変更前は「雨の港」を測った画面と、夕日を囲んだ画面を保存した。変更後の操作、手数、表示、読みやすさは未検証。

## 点検で見直した所（提案）

- 「どこに目が行った？」には、絵の上で直接囲む。色だけなら一点を押す。白黒や左右の比較は「見方を変える」から選ぶ。
- 「まだ言葉にならない」時は、絵全体でも囲みだけでも残せる。「ここを残す」は書き始めた時や測った後に強調する。入力欄を閉じても書きかけは保つ。
- 「昨日どこが気になった？」には、選んだ資料の縮小図と言葉を並べる。囲みの座標が不正でも本文から探せる。作者や出所を確かめる時は「資料の情報」を開く。
- 「この色は自分の絵でも合う？」には、全体か囲んだ所を選び、「測る」から「今の作品で試す」へ進む。測る前の説明を常に出すと絵が狭くなるため、ボタンにカーソルを置いた時だけ出す。

変更後の画面と、入力欄を閉じて開き直した後の記録は次の試験で確認する。記録前の書きかけがアプリ終了後も残るかは未確認。

「画像や動画を追加」を押すと、「画像や動画を選ぶ」「フォルダから選ぶ」「連番画像を選ぶ」の3つが表示される。`references_png` でこの3項目を確認する。

一覧の試験 `references_gallery_png` は自作の30枚から縮小図を押して選ぶ。一覧の出力先は [1280×800](images/references/gallery-wide.png) と [620×800](images/references/gallery-narrow.png)。
