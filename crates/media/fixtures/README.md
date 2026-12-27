# 動画のコマを見比べる

0.4秒の絵を抜き、0.45秒で一つ前の絵が見えるかを調べる。絵はすべて自作の色面。縦のPNGは回転後の0.5〜1.9秒を上から順に並べた比較用。長い動画は途中への移動、奇数寸法の動画はLinuxの読み込みに使う。

作り直すときだけ、リポジトリ直下のPowerShellで実行する。

```powershell
New-Item -ItemType Directory -Force target/movie-fixtures,crates/media/fixtures | Out-Null
Push-Location target/movie-fixtures
ffmpeg -v error -y -f lavfi -i "color=0x203050:s=96x64:r=10:d=900,drawbox=x=16:y=12:w=32:h=24:color=orange:t=fill" -c:v libx264 -preset ultrafast -g 50 -threads 1 long.mp4
$art = "drawbox=x=8:y=8:w=24:h=16:color=orange:t=fill,drawbox=x=4:y=26:w=16:h=16:color=cyan:t=fill:enable='eq(mod(n,5),0)',drawbox=x=14:y=26:w=16:h=16:color=cyan:t=fill:enable='eq(mod(n,5),1)',drawbox=x=24:y=26:w=16:h=16:color=cyan:t=fill:enable='eq(mod(n,5),2)',drawbox=x=34:y=26:w=16:h=16:color=cyan:t=fill:enable='eq(mod(n,5),3)',drawbox=x=44:y=26:w=16:h=16:color=cyan:t=fill:enable='eq(mod(n,5),4)'"
ffmpeg -v error -y -f lavfi -i "color=0x203050:s=64x48:r=10:d=2,$art" -vf "select=not(eq(n\,4))" -fps_mode vfr -c:v libx264 -bf 0 -threads 1 gap.mp4
ffmpeg -v error -y -f lavfi -i "color=0x203050:s=98x66:r=5:d=1,$art,format=bgr0,crop=97:65" -c:v ffv1 -threads 1 odd.mkv
foreach ($matrix in "bt709","smpte170m") {
    $range = if ($matrix -eq "bt709") {"tv"} else {"pc"}
    ffmpeg -v error -y -f lavfi -i "color=0x203050:s=96x64:r=10:d=2,$art" -vf "select=not(eq(n\,4))" -fps_mode vfr -c:v libx264 -colorspace $matrix -color_range $range -threads 1 base.mp4
    ffmpeg -v error -y -display_rotation 90 -i base.mp4 -c copy "$matrix.mp4"
    ffmpeg -v error -y -i "$matrix.mp4" -vf "trim=start_frame=4,scale=64:96:flags=neighbor+accurate_rnd,format=rgba,tile=1x15" -frames:v 1 -threads 1 "$matrix.png"
}
Pop-Location
Copy-Item target/movie-fixtures/* -Exclude base.mp4 -Destination crates/media/fixtures
```
