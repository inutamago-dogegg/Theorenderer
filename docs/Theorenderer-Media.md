# 資料の気になる一瞬に戻る（F5 第2回）

原本を動かさず、好きな場所を囲んで自分の言葉を残す。別の場所に移した動画も、同じ資料のまま場所を直す。制作画面や音の再生は今回扱わない。

## 動画の読み方

| 比べる点 | OSごとの機能 | FFmpegを別のプログラムとして呼ぶ |
|---|---|---|
| 形式と配布 | Windows は Media Foundation、Mac は AVFoundation。H.264 などの対応は環境次第。Linux は GStreamer などの導入状況も異なる | MP4、WebM、AVI など。使えるコーデックはビルド次第。各OSで ffmpeg と ffprobe が必要 |
| ライセンス | OSの提供条件に従う。追加コーデックは別に確認 | LGPL が基本。ビルドによって GPL や再配布不可の構成もある。別プロセスでも同梱時は条件を確認する |
| コマ送り | 最寄りのキーフレームから読み、表示時刻を照合する処理をOS別に作る | 指定より前から復号し、次の表示時刻までを同じ絵として扱う。前の絵がなければ探す幅を広げる |
| 書き出し | Windows の Sink Writer などを個別に実装 | 同じ実行ファイルで連続した絵を符号化できる。配布時はエンコーダーも確認する |

今回は FFmpeg を選んだ。可変間隔の動画で前後移動を同じ方法で試せて、F7 にも使えるため。実行ファイルは同梱しない。PATH 上の両方を使い、起動できなければ確認方法を返す。時刻は先頭からの秒で、平均 fps は探す幅にだけ使う。先読みは一定枚数に抑え、移動や終了で自分の子プロセスを閉じる。

[Microsoft Source Reader](https://learn.microsoft.com/en-us/windows/win32/medfound/source-reader)・[Apple AVFoundation](https://developer.apple.com/av-foundation/)・[FFmpeg の時刻指定](https://ffmpeg.org/ffmpeg.html)・[再配布条件](https://ffmpeg.org/legal.html)

## 何を保存するか

- Reference の path は元の場所、source は出典。動画は大きさを問わず場所だけで登録でき、初めはコピーしない。写すときは既存の素材取り込みで作った asset、連番なら順序付きの frames を持つ。移動後は path だけを Op::Set で直す。原本がなくても記録は開ける。
- Note の region は表示向きの絵の左上からの画素座標。矩形は対角の二点、自由な線は点列。start だけなら瞬間、end もあれば区間。related は別の資料の囲みも順番に持てる。既存の category は自由な文字も読めるようにし、選べる八分類を CATEGORIES に置く。
- 好み、今回の作品との相性、見やすさは別々で、空欄は未回答。本人の memo と AI の hypothesis、測った Measurement の summary を混ぜない。
- 提案として、フォルダでは末尾の数字を除いた名前ごとにまとめ、枚数が一番多い組を開く。一枚からなら同じ名前の組だけを使う。欠番は範囲で知らせ、時間を詰めない。fps を変えても番号は変えない。
- 画像は一辺 32,768 画素、全体 3,200 万画素までを読み込みの安全上限とした。動画の試験には FFmpeg の lavfi と MPEG-4 エンコーダーを使う。
