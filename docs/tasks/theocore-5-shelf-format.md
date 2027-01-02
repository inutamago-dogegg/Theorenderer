# 棚の連番画像の保存形式

動きを見比べるときに元の順で絵をたどれるよう、棚では一連の画像を一件にまとめる。表示順はファイル名の数字ではなく、`frames` 配列の順で決まる。

- 一枚目は従来の原文の場所に置く。先頭の `name` と `size` は原文のファイル名とバイト数に合わせる。`frames` がない旧形式は原文一枚として読む。後ろの画像が欠けても一枚目は開ける。
- 二枚目以降の `name` は `frames/000002.png` のように、半角数字6桁と原文と同じ拡張子で付ける。同じ名前は使い回さない。
- 一件は1〜10,000枚。各枚の `size` は1バイト以上で、合計は[転送処理](https://github.com/inutamago-dogegg/theoreate/blob/main/crates/theocore/src/shelf/stream.rs)の上限である64 GiB以下とする。各枚の表示時間 `duration` は省略でき、指定する場合は正の数にする。

詳しくは[読み込み時の検査](https://github.com/inutamago-dogegg/theoreate/blob/main/crates/theocore/src/shelf/frames.rs)と[連番画像の試験](https://github.com/inutamago-dogegg/theoreate/blob/main/crates/theocore/src/shelf/frames_tests.rs)を参照。
