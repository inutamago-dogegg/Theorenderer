# 読み取り試験の波

左右を逆位相にした自作の正弦波です。ここにある音声ファイルは CC0-1.0 で公開します。外部の録音は使っていません。未対応の WAV、保護された M4A、HE-AAC の判別には、試験中に自作波の形式タグや設定だけを書き換えたものを使います。暗号化や HE-AAC の符号化はしていません。

```powershell
foreach ($ext in 'wav','mp3','flac','ogg','m4a') {
    ffmpeg -nostdin -loglevel error -f lavfi -i "aevalsrc=0.5*sin(2*PI*440*t)|-0.5*sin(2*PI*440*t):s=44100:d=0.5" -metadata title=Wave "wave.$ext"
}
ffmpeg -v error -nostdin -i wave.wav -map_metadata -1 -c:a alac lossless.m4a
ffmpeg -v error -nostdin -i wave.wav -map_metadata -1 -c:a libopus wave.opus
```
