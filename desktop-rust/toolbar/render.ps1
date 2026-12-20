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
} finally {
    $writer.Dispose()
    $codexImage.Dispose()
    $progressFont.Dispose()
}
