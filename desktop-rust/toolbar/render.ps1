param([Parameter(Mandatory = $true)][string]$OutputFolder)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$projectRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\desktop')).Path
$devToolsText = [IO.File]::ReadAllText((Join-Path $projectRoot 'dev-tools\text.json')) | ConvertFrom-Json
$tokens = $null
$errors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $projectRoot 'codex-floating-button.ps1'), [ref]$tokens, [ref]$errors)
if ($errors.Count) { throw $errors[0] }
$main = $ast.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.TryStatementAst] } | Select-Object -First 1

# Only the original artwork setup and pure drawing functions are needed at build time.
# No window, watchdog, process action or mouse hook is created by the renderer.
$drawing = $false
foreach ($statement in $main.Body.Statements) {
    $text = $statement.Extent.Text
    if ($text -match '^\$imagePath = ') { $drawing = $true }
    if ($text -match '^\$form = ') { $drawing = $false }
    if ($drawing -or $text -match '^function (New-ToolbarRoundedPath|Update-ToolbarSurface|Update-ToolbarProgress)\s' -or
        $text -match '^\$(progressFont|progressText|progressBox|progressShadow) = ') {
        . ([scriptblock]::Create($text))
    }
}
if ($barButtons.Count -ne 4 -or $barLayout.ButtonSize -ne 52 -or $barLayout.Gap -ne 8 -or $barLayout.Margin -ne 8) {
    throw 'Toolbar layout changed. Update hit testing before shipping.'
}
$form = [pscustomobject]@{ Width=248; Height=68; IsDisposed=$false; IsHandleCreated=$true; Handle=0 }
$progressHandle = 1
$stream = [IO.File]::Create((Join-Path $OutputFolder 'toolbar.bgra'))
$writer = [IO.BinaryWriter]::new($stream)
$ringOnly = $false
function Set-ToolbarLayeredBitmap {
    param($Handle, [System.Drawing.Bitmap]$Bitmap)
    $clip = [Drawing.Rectangle]::new(0, 0, $Bitmap.Width, $Bitmap.Height)
    if ($ringOnly) { $clip = [Drawing.Rectangle]::new(21, 19, 22, 22) }
    $data = $Bitmap.LockBits($clip, [Drawing.Imaging.ImageLockMode]::ReadOnly, [Drawing.Imaging.PixelFormat]::Format32bppPArgb)
    try {
        $writer.Write([uint16]$clip.Width)
        $writer.Write([uint16]$clip.Height)
        $line = [byte[]]::new(4 * $clip.Width)
        for ($row=0; $row -lt $clip.Height; $row++) {
            [Runtime.InteropServices.Marshal]::Copy([IntPtr]::Add($data.Scan0, $row*$data.Stride), $line, 0, $line.Length)
            $writer.Write($line)
        }
    } finally {
        $Bitmap.UnlockBits($data)
        $Bitmap.Dispose()
    }
    return $true
}
function Write-RecentPicture {
    param([int]$Size, [scriptblock]$Draw)
    $bitmap = [Drawing.Bitmap]::new($Size, $Size, [Drawing.Imaging.PixelFormat]::Format32bppPArgb)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $graphics.SmoothingMode = 'AntiAlias'
    $graphics.PixelOffsetMode = 'HighQuality'
    $graphics.TextRenderingHint = 'AntiAliasGridFit'
    . $Draw
    $graphics.Dispose()
    [void](Set-ToolbarLayeredBitmap -Bitmap $bitmap)
}
function Draw-RoundFrame {
    foreach ($layer in @(@(3, 9), @(2, 16), @(1, 26))) {
        $brush = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb($layer[1], 0, 0, 0))
        $graphics.FillEllipse($brush, 4 - $layer[0], 5 - $layer[0], 36 + 2 * $layer[0], 36 + 2 * $layer[0])
        $brush.Dispose()
    }
    $graphics.FillEllipse([Drawing.Brushes]::White, 4, 4, 36, 36)
}
try {
    Update-ToolbarSurface
    foreach ($state in @('Hover','Pressed')) {
        for ($i=0; $i -lt 4; $i++) {
            $barState.$state = $i
            Update-ToolbarSurface
        }
        $barState.$state = -1
    }
    foreach ($label in 'CloseAi','CloseStudio','Notes','DevTools','Failed') {
        $progressBox.Text = $progressText.$label
        $progressBox.Failed = $label -eq 'Failed'
        $progressBox.Width = [Windows.Forms.TextRenderer]::MeasureText($progressBox.Text, $progressFont).Width + 76
        $progressBox.Height = 60
        Update-ToolbarProgress
    }
    $ringOnly = $true
    $progressBox.Failed = $false
    for ($frame=0; $frame -lt 45; $frame++) {
        $progressBox.Angle = (16*$frame) % 360
        Update-ToolbarProgress
    }
    # For the small round button above the tools button: a card without a name, the green point of a tool whose window is
    # open, then the picture of each tool. The phone window has one for each of its pages, in place of its own.
    $ringOnly = $false
    $progressBox.Angle = 0
    $progressBox.Text = $devToolsText.ToolbarOpening
    $progressBox.Width = [Windows.Forms.TextRenderer]::MeasureText($progressBox.Text, $progressFont).Width + 76
    Update-ToolbarProgress
    Write-RecentPicture -Size 14 -Draw {
        $graphics.FillEllipse([Drawing.Brushes]::White, 0, 0, 14, 14)
        $brush = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(22, 163, 74))
        $graphics.FillEllipse($brush, 2, 2, 10, 10)
        $brush.Dispose()
    }
    Write-RecentPicture -Size 44 -Draw {
        Draw-RoundFrame
        # Lucide Bot (desktop/t-notes/client/web/LUCIDE-LICENSE.txt), 24 px at 1:1.
        $orange = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(207, 70, 27))
        $pen = [Drawing.Pen]::new([Drawing.Color]::White, 2)
        $head = New-ToolbarRoundedPath -X 4 -Y 8 -Size 16 -Height 12 -Radius 2
        try {
            $graphics.FillEllipse($orange, 6, 6, 32, 32)
            $graphics.TranslateTransform(10, 10)
            $pen.StartCap = $pen.EndCap = 'Round'
            $graphics.DrawLine($pen, 12, 8, 12, 4)
            $graphics.DrawLine($pen, 12, 4, 8, 4)
            $graphics.DrawPath($pen, $head)
            $graphics.DrawLine($pen, 2, 14, 4, 14)
            $graphics.DrawLine($pen, 20, 14, 22, 14)
            $graphics.DrawLine($pen, 9, 13, 9, 15)
            $graphics.DrawLine($pen, 15, 13, 15, 15)
        } finally {
            $head.Dispose()
            $pen.Dispose()
            $orange.Dispose()
        }
    }
    $glyphFont = [Drawing.Font]::new('Segoe MDL2 Assets', 17, [Drawing.GraphicsUnit]::Pixel)
    $glyphFormat = [Drawing.StringFormat]::new()
    $glyphFormat.Alignment = 'Center'
    $glyphFormat.LineAlignment = 'Center'
    foreach ($tool in $devToolsText.RecentTools) {
        $light, $dark = $tool.Colors | ForEach-Object { [Drawing.ColorTranslator]::FromHtml("#$_") }
        foreach ($entry in $(if ($tool.Key -eq 'Phone') { $devToolsText.PhoneTools } else { $tool })) {
            $glyph = [string][char][Convert]::ToInt32($entry.Glyph, 16)
            Write-RecentPicture -Size 44 -Draw {
                Draw-RoundFrame
                $brush = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.Rectangle]::new(5, 5, 34, 34), $light, $dark, 45)
                $graphics.FillEllipse($brush, 6, 6, 32, 32)
                $brush.Dispose()
                # Twice, a point apart: strokes of two points like those on the bar.
                foreach ($left in 6, 7) {
                    $graphics.DrawString($glyph, $glyphFont, [Drawing.Brushes]::White, [Drawing.RectangleF]::new($left, 7.5, 32, 32), $glyphFormat)
                }
            }
        }
    }
} finally {
    $writer.Dispose()
    $codexImage.Dispose()
    $progressFont.Dispose()
}
