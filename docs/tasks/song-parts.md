# 描きながら曲の同じ所を聴き直す

気になった間を忘れないうちに戻り、絵を変えて見比べたい。D87・D88に従い、曲は手元の資料に限る。画面、作品の時刻、保存、書き出しとはつながない。

## 選定と境界

[rodio 0.23](https://docs.rs/rodio/0.23.0/rodio/) の Player::try_seek は応答を待ち、get_pos は再生処理側の位置を返す。機器の遅れと区間の末尾を標本単位で扱うため、[Symphonia 0.5.5](https://docs.rs/symphonia/0.5.5/symphonia/) と [CPAL 0.18.2 の出力時刻](https://docs.rs/cpal/0.18.2/cpal/struct.OutputStreamTimestamp.html) を直接使う。既定機能は切り、録音処理は持たない。

- 手元の WAV（16・24ビット整数、32ビット浮動小数点、拡張形を含む）、MP3、FLAC、Ogg Vorbis、M4A（AAC-LC・ALAC）を読む。有限の振幅は波形に残し、出力時に±1に収める。NaN と無限大は無音にする。
- inspect は機器を開かず、読める曲の情報、未対応（Unsupported）、保護（Protected）、破損・曲と認識できないもの（Corrupt）を区別する。未対応と保護には形式名と判明した長さを付ける。WAV の未対応の形式タグや拡張形のサブタイプは、長さが分からなくても未対応として返す。保護は MP4 の enca・drms に限る。Opus と、AudioSpecificConfig に SBR・PS の明示指定または SBR 有効の同期拡張がある HE-AAC は再生しない。音声本体だけに拡張を含む暗黙の HE-AAC は AAC-LC と見分けられず、高域や速度が正しくない場合がある。
- MP3 は遅延と末尾の情報があれば除く。索引のない可変ビットレートでは長さが推定または不明になり、正確な移動に時間がかかり得る。M4A は音声のみで単一の等速編集区間を持つ場合、先頭の余白を除き、編集時間を標本単位に四捨五入して波形と繰り返しの終端をそろえる。編集情報のない曲の末尾は推測で切らない。複数区間や複数トラックは補正しない。MP4の時刻の単位が標本間隔と異なる場合は対象外。
- Player::open のあと send(Command::Play) で聴く。try_status で曲の情報、出力位置、失敗を読む。機器がなくても情報は残り、再接続後に Play で続ける。位置は出力用の一組の先頭を基準にした出力予定時刻からの推定で、実際の発音は未確認。範囲は標本フレーム単位で終端を含まない。
- Waveform::start で範囲と幅を指定し、batches() から順に読む。拡大時は cancel して見える範囲を再計算する。復号はパケット単位。出力待ちは8192フレーム、波形の受け渡しは128区間ずつ4組まで。ファイルの索引とタグの量は形式による。

## 確かめ方

同じ所を聴き直せるか、先頭から続けて読んだ音と途中へ移動して読んだ音を比べる。Ogg Vorbis は先頭に補正があるとき、初回も補正量が分かってから先頭を読み直す。音声が1ページに収まる自作波で、巻き戻しの前後で左右の全標本が一致するかも調べる。

Windows（WASAPI）、Mac（CoreAudio）、Linux（ALSA）はいずれも組み立て未検証。Rust の宣言は Symphonia 1.53、CPAL 1.85、rodio 1.87。取得済みの encoding_rs 0.8.44 に合わせ、この部品は1.88以上。Linux は libasound2-dev と pkg-config が要る。

## 10分の曲を開いて聴き直すまで

`cargo test --release -p theo-song measure_ -- --ignored --nocapture --test-threads=1`。44.1 kHz、ステレオの自作波を、他の処理が走る環境で各1回測った修正前の値。0秒は開いた後、598秒は移動開始から最初の標本まで。機器は開かない。ヒープは試験を含む Rust の最大増加量で、別プロセスの FFmpeg と OS のキャッシュは含まない。

|形式|0秒|598秒|移動ヒープ B|全曲の波形|波形ヒープ B|区間数|長さ（フレーム）|
|---|---:|---:|---:|---:|---:|---:|---:|
|WAV|17.4 µs|347.7 µs|94,370|1.156425 s|98,434|60,000|26,460,000|
|FLAC|100 ns|415.9 µs|92,852|770.4079 ms|97,154|60,000|26,460,000|
|Ogg Vorbis|200 ns|16.2216 ms|746,036|1.2643488 s|750,132|60,000|26,460,000|
|MP3|200 ns|4.9025 ms|132,824|1.2619613 s|122,618|60,000|26,460,000|
|M4A（AAC）|400 ns|483.3 µs|275,331|1.4131433 s|279,395|60,001|26,460,160|

全形式とも両地点で目印が +1 フレーム（0.023 ms）。単音を左右に振ると振幅は 0.8/√2 で、1 kHz の波は開始から2標本後に約0.159、3標本後に約0.234になる。閾値0.2の期待位置を3標本後に直した。M4A の余分な160フレーム（約3.6 ms）は編集リストの長さで制限する。どちらも修正後の再測定はまだ行っていない。

## 配布に含めるとき

Cargo.lock で theo-song からだけ到達する部品のうち、対象3 OS に関係するもの。共有依存と他 OS 専用の依存は除いた。各版の Cargo.toml と収録された許諾文を照合した。選択できるものは下表の条件を使う。資料の画面から使用する。

|対象|名前|版|条件|配布時に要ること|
|---|---|---|---|---|
|共通|symphonia、symphonia-core、symphonia-metadata、symphonia-utils-xiph|0.5.5|MPL-2.0|下記のソース案内と許諾文|
|共通|symphonia-bundle-flac、symphonia-bundle-mp3、symphonia-codec-aac、symphonia-codec-alac、symphonia-codec-pcm、symphonia-codec-vorbis|0.5.5|MPL-2.0|同上|
|共通|symphonia-format-isomp4、symphonia-format-ogg、symphonia-format-riff|0.5.5|MPL-2.0|同上|
|共通|cpal|0.18.2|Apache-2.0|LICENSE と該当する表示を残す|
|共通|dasp_sample|0.11.0|MIT または Apache-2.0|Apache-2.0 本文を補う|
|共通|extended|0.1.0|MIT|著作権表示を含む LICENSE.txt|
|共通|encoding_rs|0.8.44|（MIT または Apache-2.0）かつ BSD-3-Clause|LICENSE-MIT と LICENSE-WHATWG を両方収録|
|共通|multiversion_no_op|1.0.0|Apache-2.0 または MIT|著作権表示を含む LICENSE-MIT|
|x86・x86_64|core_detect|1.0.0|MIT または Apache-2.0|著作権表示を含む LICENSE-MIT|
|Windows|追加なし|—|—|WASAPI 関連は共有依存|
|Mac|coreaudio-rs|0.14.2|MIT または Apache-2.0|著作権表示を含む LICENSE-MIT|
|Mac|mach2|0.6.0|BSD-2-Clause、MIT、Apache-2.0 のいずれか|著作権表示を含む LICENSE-MIT|
|Mac|objc2-audio-toolbox、objc2-core-audio、objc2-core-audio-types|0.3.2|Zlib、Apache-2.0、MIT のいずれか|Apache-2.0 本文を補う|
|Linux|alsa|0.11.0|Apache-2.0 または MIT|著作権表示を含む LICENSE-MIT|
|Linux|alsa-sys|0.4.0|MIT|著作権表示を含む LICENSE|

Symphonia 系13個は無変更で使う。配布物の licenses/index.txt に各部品が [MPL-2.0](https://www.mozilla.org/MPL/2.0/) の対象であることと、[同じ版のソース](https://crates.io/api/v1/crates/symphonia/0.5.5/download)の入手先を記す。各 URL の末尾の `symphonia/0.5.5/download` の名前を表の各 crate 名に替える。改変した場合は対象の変更後ソースを提供する。

取得した Symphonia 系、dasp_sample、表の objc2 系には直下に許諾文がない。配布の処理(tests/dist.mjs、tests/dist.sh)が、不足する Apache-2.0 と MPL-2.0 の本文と、Symphonia の同じ版のソースの入手先を同梱する。必要な許諾文を用意できない時は配布を止める。Apache-2.0 の対象に NOTICE があれば該当部分も残す。Linux のシステム側の ALSA は同梱を前提にしない。
