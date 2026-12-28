# 読み取り試験の波

左右を逆位相にした自作の正弦波です。ここにある5個の音声ファイルは CC0-1.0 で公開します。外部の録音は使っていません。

```powershell
foreach ($ext in 'wav','mp3','flac','ogg','m4a') {
    ffmpeg -nostdin -loglevel error -f lavfi -i "aevalsrc=0.5*sin(2*PI*440*t)|-0.5*sin(2*PI*440*t):s=44100:d=0.5" -metadata title=Wave "wave.$ext"
}
```
