# 資料の気になる一瞬に戻る（F5 第3回）

原本を動かさず、好きな場所を囲んで自分の言葉を残す。別の場所に移した動画も、同じ資料のまま場所を直す。音はアプリ内では再生しない。[棚からいつものアプリで聴く](Theorenderer-References-and-Preferences.md)。

## 動画の読み方

| 比べる点 | OSごとの機能 | FFmpegを別のプログラムとして呼ぶ |
|---|---|---|
| 形式と配布 | Windows は Media Foundation、Mac は AVFoundation。H.264 などの対応は環境次第。Linux は GStreamer などの導入状況も異なる | MP4、WebM、AVI など。使えるコーデックはビルド次第。各OSで ffmpeg と ffprobe が必要 |
| ライセンス | OSの提供条件に従う。追加コーデックは別に確認 | LGPL が基本。ビルドによって GPL や再配布不可の構成もある。別プロセスでも同梱時は条件を確認する |
| コマ送り | 最寄りのキーフレームから読み、表示時刻を照合する処理をOS別に作る | 指定より前から復号し、指定時刻と表示時刻をともにマイクロ秒に丸めて比べる。次の表示時刻までを同じ絵として扱う。前の絵がなければ探す幅を広げる |
| 書き出し | Windows の Sink Writer などを個別に実装 | 同じ実行ファイルで連続した絵を符号化できる。配布時はエンコーダーも確認する |

気になった動きをすぐ見返せるよう、Windows は Media Foundation、Mac は AVFoundation で最初の一枚まで読む。開けなければ手元の ffprobe と ffmpeg を試す。Linux は初めからこの二つを使う。FFmpeg は同梱しない。Ubuntu なら `sudo apt install ffmpeg` で両方を入れられる。Mac は Xcode の clang で AVFoundation との接続部分をビルドする。Mac と Linux の実機では未検証。

## 同じ瞬間を見直す・書き出しに使う

- 画面を止めないよう、作業用スレッドの中で `Video::open(path, cancel)` から終了までを行う。`backend()` が実際の読み込み経路、`fallback_reason()` が OS で開けなかった理由を返す。両方失敗したときはエラーを表示する。途中の読み取りエラーを終端扱いしない。
- `at(t)` は先頭から t 秒で表示中の一枚を返す。範囲は 0 以上、duration 未満。保存するのは返った `Frame.seconds`。平均 fps は探索幅にだけ使う。`previous()` は直前、`next_frame()` は直後へ進む。端を越えたら None。
- F7 で全編を読むときは開いた直後から `next_frame()` を繰り返す。次の表示時刻まで同じ絵を保ち、最後は duration まで保つ。絵は表示向き、左上原点、RGBA 8 bit。回転をもう一度かけない。動画の色プロファイルは Unknown。読み込み経路だけでは、書き出しに使えるエンコーダーは分からない。

[Microsoft Source Reader](https://learn.microsoft.com/en-us/windows/win32/medfound/source-reader)・[Apple AVFoundation](https://developer.apple.com/av-foundation/)・[FFmpeg の時刻指定](https://ffmpeg.org/ffmpeg.html)・[再配布条件](https://ffmpeg.org/legal.html)

## 何を保存するか

- Reference の path は元の場所、source は出典。新しい画像と動画は共通の棚に写す。GIFとMOVも扱う。連番は一件にまとめ、先頭を原文、残りを `frames/` に置く。順序は情報の `frames` に従い、各枚の時間はミリ秒で持つ。拡張子は全枚共通で最大1万枚、合計64 GiB、情報は作品側も棚も8 MiBまで。移動後は path だけを Op::Set で直す。原本がなくても記録は開ける。
- Note の region は表示向きの絵の左上からの画素座標。矩形は対角の二点、自由な線は点列。start だけなら瞬間、end もあれば区間。related は別の資料の囲みも順番に持てる。既存の category は自由な文字も読めるようにし、選べる八分類を CATEGORIES に置く。
- 好み、今回の作品との相性、見やすさは別々で、空欄は未回答。本人の memo と AI の hypothesis、測った Measurement の summary を混ぜない。
- 提案として、フォルダでは末尾の数字を除いた名前ごとにまとめ、枚数が一番多い組を開く。一枚からなら同じ名前の組だけを使う。欠番は範囲で知らせ、時間を詰めない。fps を変えても番号は変えない。
- 画像は一辺 32,768 画素、全体 3,200 万画素までを読み込みの安全上限とした。動画の試験には FFmpeg の lavfi と MPEG-4 エンコーダーを使う。
