$root = "C:\Dev\Localplayer\sample-music"
New-Item -ItemType Directory -Force $root | Out-Null
$ff = "C:\Users\ZHANQUAN\Programs\ffmpeg\bin\ffmpeg.exe"

Add-Type -AssemblyName System.Drawing
function New-Cover($path, $r1, $g1, $b1, $r2, $g2, $b2) {
  $bmp = New-Object System.Drawing.Bitmap(600, 600)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $grad = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
    (New-Object System.Drawing.Point(0, 0)),
    (New-Object System.Drawing.Point(600, 600)),
    ([System.Drawing.Color]::FromArgb(255, $r1, $g1, $b1)),
    ([System.Drawing.Color]::FromArgb(255, $r2, $g2, $b2)))
  $g.FillRectangle($grad, 0, 0, 600, 600)
  $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(160, 255, 255, 255))
  $g.FillEllipse($white, 210, 210, 180, 180)
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  $bmp.Dispose(); $g.Dispose()
}
New-Cover "$root\cover1.jpg" 40 80 160 10 15 40
New-Cover "$root\cover2.jpg" 150 60 40 40 10 10
New-Cover "$root\cover3.jpg" 20 140 120 5 20 30

# 专辑 1：夜航乐队《城市之光》 FLAC + 内嵌封面
$i = 0
foreach ($t in @(@("晨光", 440), @("街道", 523), @("夜行", 659))) {
  $i++
  & $ff -y -f lavfi -i "sine=frequency=$($t[1]):duration=25" -i "$root\cover1.jpg" `
    -map 0:a -map 1:v -c:a flac -c:v copy -disposition:v attached_pic `
    -metadata title="$($t[0])" -metadata artist="夜航乐队" -metadata album="城市之光" `
    -metadata genre="城市流行" -metadata track="$i" -metadata date="2024" `
    -metadata:s:v comment="Cover (front)" "$root\$i $($t[0]).flac" 2>$null
}

# 专辑 2：阿兰《心的东方》 MP3 + 封面
$i = 0
foreach ($t in @(@("梦回", 392), @("远方", 494))) {
  $i++
  & $ff -y -f lavfi -i "sine=frequency=$($t[1]):duration=22" -i "$root\cover2.jpg" `
    -map 0:a -map 1:v -c:a libmp3lame -b:a 192k -c:v copy -disposition:v attached_pic -id3v2_version 3 `
    -metadata title="$($t[0])" -metadata artist="阿兰" -metadata album="心的东方" `
    -metadata genre="民谣" -metadata track="$i" `
    -metadata:s:v comment="Cover (front)" "$root\$i $($t[0]).mp3" 2>$null
}

# 专辑 3：Neon Drift《Synthwave Nights》 M4A + 封面
$i = 0
foreach ($t in @(@("午夜公路", 330), @("回声", 370))) {
  $i++
  & $ff -y -f lavfi -i "sine=frequency=$($t[1]):duration=20" -i "$root\cover3.jpg" `
    -map 0:a -map 1:v -c:a aac -b:a 192k -c:v copy -disposition:v attached_pic -movflags +faststart `
    -metadata title="$($t[0])" -metadata artist="Neon Drift" -metadata album="Synthwave Nights" `
    -metadata genre="电子" -metadata track="$i" "$root\$($i+10) $($t[0]).m4a" 2>$null
}

# 单曲：OGG（蘑菇乐队《森林》）
& $ff -y -f lavfi -i "sine=frequency=587:duration=18" -c:a libvorbis -q:a 5 `
  -metadata title="野径" -metadata artist="蘑菇乐队" -metadata album="森林" -metadata genre="摇滚" `
  "$root\野径.ogg" 2>$null

# 无标签 WAV
& $ff -y -f lavfi -i "sine=frequency=261:duration=8" -c:a pcm_s16le "$root\未命名作品.wav" 2>$null

# 损坏文件（验证坏文件跳过）
[IO.File]::WriteAllBytes("$root\broken.mp3", [byte[]](0..255))

Remove-Item "$root\cover1.jpg", "$root\cover2.jpg", "$root\cover3.jpg"
Get-ChildItem $root -File | Select-Object Name, Length | Format-Table -AutoSize
