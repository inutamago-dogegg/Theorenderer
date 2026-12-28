# 描きながら曲の同じ所を聴き直す

気になった間を忘れないうちに戻り、絵を変えて見比べたい。D87・D88に従い、曲は手元の資料に限る。画面、作品の時刻、保存、書き出しとはつながない。

## 選定と境界

[rodio 0.23](https://docs.rs/rodio/0.23.0/rodio/) の Player::try_seek は応答を待ち、get_pos は再生処理側の位置を返す。機器の遅れと区間の末尾を標本単位で扱うため、[Symphonia 0.5.5](https://docs.rs/symphonia/0.5.5/symphonia/) と [CPAL 0.18.2 の出力時刻](https://docs.rs/cpal/0.18.2/cpal/struct.OutputStreamTimestamp.html) を直接使う。既定機能は切り、録音処理は持たない。

- 対象は PCM WAV、MP3、FLAC、Ogg Vorbis、M4A の AAC-LC。5形式とも実読は未検証。HE-AAC、Opus、ALAC、保護された曲は対象外。保護の判別は MP4 の enca・drms に限る。
- MP3 は遅延と末尾の情報があれば除く。索引のない可変ビットレートでは長さが推定または不明になり、正確な移動に時間がかかり得る。M4A は音声のみで単一の編集区間を持つ場合の先頭を補正する。複数区間や複数トラックは補正しない。MP4の時刻の単位が標本間隔と異なる場合は対象外。
- Player::open のあと send(Command::Play) で聴く。try_status で曲の情報、出力位置、失敗を読む。機器がなくても情報は残り、再接続後に Play で続ける。位置は出力用の一組の先頭を基準にした出力予定時刻からの推定で、実際の発音は未確認。範囲は標本フレーム単位で終端を含まない。
- Waveform::start で範囲と幅を指定し、batches() から順に読む。拡大時は cancel して見える範囲を再計算する。復号はパケット単位。出力待ちは8192フレーム、波形の受け渡しは128区間ずつ4組まで。ファイルの索引とタグの量は形式による。

## 確かめ方

同じ所を聴き直せるか、先頭から続けて読んだ音と途中へ移動して読んだ音を比べる。Ogg Vorbis は先頭に補正があるとき、初回も補正量が分かってから先頭を読み直す。音声が1ページに収まる自作波で、巻き戻しの前後で左右の全標本が一致するかも調べる。

Windows（WASAPI）、Mac（CoreAudio）、Linux（ALSA）はいずれも組み立て未検証。Rust の宣言は Symphonia 1.53、CPAL 1.85、rodio 1.87。取得済みの encoding_rs 0.8.44 に合わせ、この部品は1.88以上。Linux は libasound2-dev と pkg-config が要る。

`cargo test -p theo-song measure_ -- --ignored --nocapture --test-threads=1` で自作波を一形式ずつ生成する。10分のうち598秒への移動から最初の標本まで、先頭から0.25秒後と598秒から0.4秒後だけに置く目印のずれ、全曲の波形計算時間、Rust ヒープの増加の最大値はすべて未測定。機器は開かない。ヒープには試験自体を含み、別プロセスの FFmpeg と OS のキャッシュは含まない。

## 配布に含めるとき

取得済みの Cargo.lock から両依存をたどり、他OS・共有機能を含む各 Cargo.toml を確認した。MIT または Apache-2.0 を選べるものはそのいずれかとし、著作権表示、許諾文、該当する NOTICE を残す。ほかに foldhash の Zlib、unicode-ident の Unicode-3.0、encoding_rs の BSD-3-Clause を併記する。

Symphonia 系12個は [MPL-2.0](https://www.mozilla.org/en-US/MPL/2.0/FAQ/) で、取得した各 crate の直下に許諾文がない。アプリへ組み込む前に tests/dist.mjs の許諾文がない場合の分岐と各OSの配布処理に MPL 本文の同梱を足す。licenses/index.txt から各版の対象ソースの入手先を案内し、変更した対象ファイルは変更後のソースも提供する。現状のアプリにはこの部品を含めない。
