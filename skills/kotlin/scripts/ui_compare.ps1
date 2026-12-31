# 把设计图和手机截图左右拼成一张，圈出不一致的地方。
#   powershell -NoProfile -ExecutionPolicy Bypass -File ui_compare.ps1 -Json 对比.json
# 对比.json（UTF-8）：
# { "design":"设计图.png", "phone":"截图.png", "out":"对比图.png", "scale":1.44,
#   "designY":437, "phoneY":605,       两张图里同一个控件的上边，用来对齐
#   "phoneTop":270, "phoneBottom":2120, 手机截图只取这一段
#   "boxes":[ {"side":"design|phone", "x":645, "y":550, "w":15, "h":26, "label":"① 箭头", "missing":false} ] }
# 标签挡住内容时，加 "labelX"、"labelY" 指定标签左上角的位置。
# 坐标都写原图像素；missing 为 true 画虚线，表示这里少了东西。
param([Parameter(Mandatory = $true)][string]$Json)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$c = [IO.File]::ReadAllText($Json, [Text.Encoding]::UTF8) | ConvertFrom-Json
$scale = if ($c.scale) { [double]$c.scale } else { 1.44 }
$head = 90; $gap = 80; $pad = 12
$design = [Drawing.Image]::FromFile($c.design)
$phone = [Drawing.Image]::FromFile($c.phone)
$pw = $phone.Width; $ph = $c.phoneBottom - $c.phoneTop
$dw = [int]([Math]::Min($design.Width, $pw / $scale))
$offset = $c.phoneY - $c.phoneTop + $head - $c.designY * $scale
$bmp = New-Object Drawing.Bitmap ($pw * 2 + $gap), ($ph + $head)
$g = [Drawing.Graphics]::FromImage($bmp)
$g.InterpolationMode = 'HighQualityBicubic'; $g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'AntiAliasGridFit'
$back = [Drawing.Color]::FromArgb(60, 64, 72)
$g.Clear($back)
$to = New-Object Drawing.RectangleF 0, $offset, ($dw * $scale), ($design.Height * $scale)
$from = New-Object Drawing.RectangleF 0, 0, $dw, $design.Height
$g.DrawImage($design, $to, $from, [Drawing.GraphicsUnit]::Pixel)
$to = New-Object Drawing.RectangleF ($pw + $gap), $head, $pw, $ph
$from = New-Object Drawing.RectangleF 0, $c.phoneTop, $pw, $ph
$g.DrawImage($phone, $to, $from, [Drawing.GraphicsUnit]::Pixel)
$g.FillRectangle((New-Object Drawing.SolidBrush $back), 0, 0, $bmp.Width, $head)
$font = New-Object Drawing.Font 'Microsoft YaHei', 34, ([Drawing.FontStyle]::Bold), 'Pixel'
$white = [Drawing.Brushes]::White; $red = [Drawing.Brushes]::Red
$g.DrawString('设计图（放大到手机尺寸）', $font, $white, 24, 22)
$g.DrawString('手机实际界面', $font, $white, ($pw + $gap + 24), 22)
foreach ($b in $c.boxes) {
    if ($b.side -eq 'design') { $k = $scale; $left = 0; $x = $b.x * $k; $y = $b.y * $k + $offset }
    else { $k = 1; $left = $pw + $gap; $x = $b.x + $left; $y = $b.y - $c.phoneTop + $head }
    $x0 = [Math]::Max($left + 3, $x - $pad); $y0 = $y - $pad
    $x1 = [Math]::Min($left + $pw - 3, $x + $b.w * $k + $pad); $y1 = $y + $b.h * $k + $pad
    $pen = New-Object Drawing.Pen ([Drawing.Color]::Red), 5
    if ($b.missing) { $pen.DashStyle = 'Dash' }
    $g.DrawRectangle($pen, [single]$x0, [single]$y0, [single]($x1 - $x0), [single]($y1 - $y0))
    # 标签优先放在框的左边，放不下再放到框的下面
    $size = $g.MeasureString($b.label, $font)
    $tx = $x0 - $size.Width - 10; $ty = $y0
    if ($tx -lt $left) { $tx = [Math]::Min($x0, $left + $pw - $size.Width); $ty = $y1 + 4 }
    if ($null -ne $b.labelX -and $null -ne $b.labelY) {
        $tx = $b.labelX * $k + $left
        $ty = if ($b.side -eq 'design') { $b.labelY * $k + $offset } else { $b.labelY - $c.phoneTop + $head }
    }
    $g.FillRectangle($red, [single]$tx, [single]$ty, $size.Width, $size.Height)
    $g.DrawString($b.label, $font, $white, [single]$tx, [single]$ty)
}
$bmp.Save($c.out, [Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose(); $design.Dispose(); $phone.Dispose()
Write-Output "对比图：$($c.out)"
