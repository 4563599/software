param(
    # Where the icon goes; the desktop shortcut made by Install.ps1 points at this file.
    [string]$Output = (Join-Path $PSScriptRoot 'icons\desktop-tools.ico'),
    # Also writes a 256 px PNG next to it for checking the drawing.
    [switch]$Preview
)

# Draws the desktop shortcut icon: the toolbar's four buttons (C, AS, T, wrench) as a 2 x 2 grid, in the
# toolbar's own colours, so it is not mistaken for the Codex app's C icon. Small sizes keep only the coloured
# tiles. Run it again after changing the drawing; the .ico is committed.

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Add-Type -AssemblyName System.Drawing

$codexArt = [System.Drawing.Image]::FromFile((Join-Path $PSScriptRoot 'icons\codex-c-1024.png'))
$hasIconFont = @([System.Drawing.FontFamily]::Families | Where-Object { $_.Name -eq 'Segoe MDL2 Assets' }).Count -gt 0
# The same colours and text as the buttons in codex-floating-button.ps1; the size is a share of the tile.
$tiles = @(
    [pscustomobject]@{ Text = ''; Font = ''; Share = 0; From = $null; To = $null },
    [pscustomobject]@{ Text = 'AS'; Font = 'Segoe UI'; Share = 0.40; From = @(20, 142, 226); To = @(0, 108, 188) },
    [pscustomobject]@{ Text = 'T'; Font = 'Segoe UI'; Share = 0.60; From = @(66, 133, 244); To = @(37, 99, 235) },
    [pscustomobject]@{
        Text = $(if ($hasIconFont) { [string][char]0xE90F } else { 'Dev' }); Font = $(if ($hasIconFont) { 'Segoe MDL2 Assets' } else { 'Segoe UI' })
        Share = 0.46; From = @(59, 130, 246); To = @(29, 78, 216)
    }
)

function New-RoundedSquare {
    param([single]$X, [single]$Y, [single]$Size, [single]$Radius)

    $diameter = 2 * $Radius
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc($X, $Y, $diameter, $diameter, 180, 90)
    $path.AddArc($X + $Size - $diameter, $Y, $diameter, $diameter, 270, 90)
    $path.AddArc($X + $Size - $diameter, $Y + $Size - $diameter, $diameter, $diameter, 0, 90)
    $path.AddArc($X, $Y + $Size - $diameter, $diameter, $diameter, 90, 90)
    $path.CloseFigure()
    return $path
}

function New-IconFrame {
    param([int]$Size)

    $bitmap = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $graphics.TextRenderingHint = if ($Size -ge 96) { [System.Drawing.Text.TextRenderingHint]::AntiAlias } else { [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit }

        # Whole pixels for the grid, so small tiles keep sharp edges.
        $gap = [Math]::Max(1, [int][Math]::Round($Size * 0.07))
        $shadow = if ($Size -ge 48) { [Math]::Max(1, [int][Math]::Round($Size / 64)) } else { 0 }
        $tile = [int][Math]::Floor(($Size - $gap - $shadow) / 2)
        $radius = [single][Math]::Max(1.5, $tile * 0.22)
        $letters = $Size -ge 40
        for ($index = 0; $index -lt 4; $index++) {
            $x = ($index % 2) * ($tile + $gap)
            $y = [Math]::Floor($index / 2) * ($tile + $gap)
            $spec = $tiles[$index]
            if ($shadow -gt 0) {
                $shadowPath = New-RoundedSquare -X ($x + $shadow) -Y ($y + $shadow) -Size $tile -Radius $radius
                $shadowBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(60, 15, 23, 42))
                $graphics.FillPath($shadowBrush, $shadowPath)
                $shadowBrush.Dispose()
                $shadowPath.Dispose()
            }
            $path = New-RoundedSquare -X $x -Y $y -Size $tile -Radius $radius
            if ($index -eq 0) {
                # The C button uses the Codex artwork, as on the toolbar; clipped to this tile's corners.
                $graphics.SetClip($path)
                $graphics.DrawImage($codexArt, [System.Drawing.Rectangle]::new($x, $y, $tile, $tile))
                $graphics.ResetClip()
            }
            else {
                $rect = [System.Drawing.RectangleF]::new($x, $y, $tile, $tile)
                $fill = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
                    $rect,
                    [System.Drawing.Color]::FromArgb($spec.From[0], $spec.From[1], $spec.From[2]),
                    [System.Drawing.Color]::FromArgb($spec.To[0], $spec.To[1], $spec.To[2]),
                    [System.Drawing.Drawing2D.LinearGradientMode]::ForwardDiagonal
                )
                $graphics.FillPath($fill, $path)
                $fill.Dispose()
                if ($letters) {
                    $style = if ($spec.Font -eq 'Segoe UI') { [System.Drawing.FontStyle]::Bold } else { [System.Drawing.FontStyle]::Regular }
                    $font = New-Object System.Drawing.Font($spec.Font, [single]($tile * $spec.Share), $style, [System.Drawing.GraphicsUnit]::Pixel)
                    $format = New-Object System.Drawing.StringFormat
                    $format.Alignment = [System.Drawing.StringAlignment]::Center
                    $format.LineAlignment = [System.Drawing.StringAlignment]::Center
                    $format.FormatFlags = [System.Drawing.StringFormatFlags]::NoWrap -bor [System.Drawing.StringFormatFlags]::NoClip
                    # Segoe UI sits a little low in its line box; lift it so the letters look centred.
                    $lift = if ($spec.Font -eq 'Segoe UI') { $tile * 0.03 } else { 0 }
                    $graphics.DrawString($spec.Text, $font, [System.Drawing.Brushes]::White, [System.Drawing.RectangleF]::new($x, $y - $lift, $tile, $tile), $format)
                    $format.Dispose()
                    $font.Dispose()
                }
            }
            $path.Dispose()
        }
    }
    finally {
        $graphics.Dispose()
    }
    return $bitmap
}

function Get-FrameBytes {
    # 256 px as PNG; smaller sizes as 32-bit bottom-up DIBs with an empty AND mask, which every reader accepts.
    param([System.Drawing.Bitmap]$Bitmap)

    $size = $Bitmap.Width
    if ($size -ge 256) {
        $stream = New-Object System.IO.MemoryStream
        $Bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
        return , $stream.ToArray()
    }
    $maskRow = [int][Math]::Floor(($size + 31) / 32) * 4
    $stream = New-Object System.IO.MemoryStream
    $writer = New-Object System.IO.BinaryWriter($stream)
    $writer.Write([int]40); $writer.Write([int]$size); $writer.Write([int]($size * 2))
    $writer.Write([int16]1); $writer.Write([int16]32); $writer.Write([int]0)
    $writer.Write([int]($size * $size * 4 + $maskRow * $size)); $writer.Write([int]0); $writer.Write([int]0); $writer.Write([int]0); $writer.Write([int]0)
    $data = $Bitmap.LockBits([System.Drawing.Rectangle]::new(0, 0, $size, $size), [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    try {
        $pixels = New-Object byte[] ($data.Stride * $size)
        [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $pixels, 0, $pixels.Length)
    }
    finally {
        $Bitmap.UnlockBits($data)
    }
    for ($row = $size - 1; $row -ge 0; $row--) {
        $writer.Write($pixels, $row * $data.Stride, $size * 4)
    }
    $writer.Write((New-Object byte[] ($maskRow * $size)))
    $writer.Flush()
    return , $stream.ToArray()
}

try {
    $sizes = @(16, 20, 24, 32, 40, 48, 64, 72, 96, 128, 256)
    $frames = @()
    foreach ($size in $sizes) {
        $bitmap = New-IconFrame -Size $size
        try {
            $frames += , [pscustomobject]@{ Size = $size; Bytes = [byte[]](Get-FrameBytes -Bitmap $bitmap) }
            if ($Preview -and $size -eq 256) {
                $bitmap.Save([IO.Path]::ChangeExtension($Output, '.png'), [System.Drawing.Imaging.ImageFormat]::Png)
            }
        }
        finally {
            $bitmap.Dispose()
        }
    }

    $stream = New-Object System.IO.MemoryStream
    $writer = New-Object System.IO.BinaryWriter($stream)
    $writer.Write([int16]0); $writer.Write([int16]1); $writer.Write([int16]$frames.Count)
    $offset = 6 + 16 * $frames.Count
    foreach ($frame in $frames) {
        $edge = if ($frame.Size -ge 256) { 0 } else { $frame.Size }
        $writer.Write([byte]$edge); $writer.Write([byte]$edge); $writer.Write([byte]0); $writer.Write([byte]0)
        $writer.Write([int16]1); $writer.Write([int16]32); $writer.Write([int]$frame.Bytes.Length); $writer.Write([int]$offset)
        $offset += $frame.Bytes.Length
    }
    foreach ($frame in $frames) {
        $writer.Write($frame.Bytes)
    }
    $writer.Flush()
    [IO.File]::WriteAllBytes($Output, $stream.ToArray())
    Write-Output ('Wrote {0} ({1} sizes, {2:N0} bytes)' -f $Output, $frames.Count, $stream.Length)
}
finally {
    $codexArt.Dispose()
}
