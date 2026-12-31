$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-Frame([int] $size) {
    $surface = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [Drawing.Graphics]::FromImage($surface)
    $brushes = [System.Collections.Generic.List[IDisposable]]::new()
    try {
        $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.ScaleTransform($size / 64.0, $size / 64.0)

        $tile = [Drawing.Drawing2D.GraphicsPath]::new()
        $brushes.Add($tile)
        $tile.AddArc(2, 2, 31, 31, 180, 90)
        $tile.AddArc(31, 2, 31, 31, 270, 90)
        $tile.AddArc(31, 31, 31, 31, 0, 90)
        $tile.AddArc(2, 31, 31, 31, 90, 90)
        $tile.CloseFigure()
        $fill = [Drawing.Drawing2D.LinearGradientBrush]::new(
            [Drawing.RectangleF]::new(2, 2, 60, 60),
            [Drawing.ColorTranslator]::FromHtml('#C85F45'),
            [Drawing.ColorTranslator]::FromHtml('#A84434'),
            55
        )
        $brushes.Add($fill)
        $graphics.FillPath($fill, $tile)

        $letter = [Drawing.Pen]::new([Drawing.ColorTranslator]::FromHtml('#FFF4E3'), 6.6)
        $brushes.Add($letter)
        $letter.StartCap = $letter.EndCap = [Drawing.Drawing2D.LineCap]::Round
        $graphics.DrawArc($letter, 16, 17, 28, 31, 44, 270)

        $star = [Drawing.Drawing2D.GraphicsPath]::new()
        $brushes.Add($star)
        $star.AddBezier(47, 12, 48, 17, 49, 18, 54, 19)
        $star.AddBezier(54, 19, 49, 20, 48, 21, 47, 26)
        $star.AddBezier(47, 26, 46, 21, 45, 20, 40, 19)
        $star.AddBezier(40, 19, 45, 18, 46, 17, 47, 12)
        $star.CloseFigure()
        $glint = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#FFDC9C'))
        $brushes.Add($glint)
        $graphics.FillPath($glint, $star)

        $stream = [IO.MemoryStream]::new()
        try {
            $surface.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
            return ,$stream.ToArray()
        } finally { $stream.Dispose() }
    } finally {
        foreach ($resource in $brushes) { $resource.Dispose() }
        $graphics.Dispose()
        $surface.Dispose()
    }
}

$sizes = @(16, 24, 32, 48, 64, 128, 256)
$frames = @($sizes | ForEach-Object { New-Frame $_ })
$stream = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($stream)
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$sizes.Count)
    $offset = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $writer.Write([byte]($sizes[$i] % 256))
        $writer.Write([byte]($sizes[$i] % 256))
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]32)
        $writer.Write([uint32]$frames[$i].Length)
        $writer.Write([uint32]$offset)
        $offset += $frames[$i].Length
    }
    foreach ($frame in $frames) { $writer.Write([byte[]]$frame) }
    [IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'claude-assistant.ico'), $stream.ToArray())
    [IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'claude-assistant.png'), $frames[-1])
} finally { $writer.Dispose() }
