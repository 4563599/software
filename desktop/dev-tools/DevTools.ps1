param(
    # Screen rectangle of the tool button, "x,y,width,height"; the window opens directly above it.
    [string]$Anchor = '',

    # A tool the small round button of the toolbar asks for (see RecentTools in text.json). Only its window shows itself;
    # the tool window stays minimized.
    [string]$Tool = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$createdNew = $false
$mutex = New-Object System.Threading.Mutex($true, 'Local\CodexDevTools', [ref]$createdNew)
if (-not $createdNew) {
    # The window is already open or opening; the toolbar brings that one forward.
    $mutex.Dispose()
    exit 0
}

try {
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    Add-Type -AssemblyName System.Net.Http
    [System.Windows.Forms.Application]::EnableVisualStyles()
    # A taskbar group of its own instead of powershell.exe's, so the buttons show this tool's icons.
    # It must be set before the first window exists.
    # Should its C# part not load, the tool still opens, with plain icons.
    $taskbarLook = $null
    try {
        . (Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')
        Import-CSharp -Name 'Codex.TaskbarLook' -Path (Join-Path $PSScriptRoot 'TaskbarLook.cs.txt') -Reference @('System.dll', 'System.Windows.Forms.dll', 'System.Drawing.dll')
        $taskbarLook = 'Codex.DevTools.TaskbarLook' -as [Type]
        $taskbarLook::SetProcessGroup('Codex.DevTools')
        ('Codex.DevTools.OwnWindows' -as [Type])::Watch()
    }
    catch { }

    . (Join-Path $PSScriptRoot 'dev-tools-core.ps1')
    $windowScript = Join-Path (Split-Path -Parent $PSScriptRoot) 't-notes\window.ps1'
    if (Test-Path -LiteralPath $windowScript) {
        . $windowScript
    }

    # All visible text lives in text.json (UTF-8), so this file stays plain ASCII.
    $T = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'text.json'), [Text.Encoding]::UTF8) | ConvertFrom-Json
    $settingsPath = Join-Path $env:LOCALAPPDATA 'TNotes\dev-tools.json'
    $settings = Read-DevToolsSettings -Path $settingsPath
    $state = [pscustomobject]@{
        Busy = $false
        Closing = $false
        Populating = $false
        ProjectChanging = $false
        AdbPath = (Find-AdbPath)
        Devices = @()
        Viewer = $null
        Preview = $null
        # Summary of the last result written, e.g. why a screenshot asked for from the preview failed.
        LastSummary = ''
        Tasks = $null
        Install = $null
        Account = $null
        More = $null
        Number = $null
        RemoteMenu = $null
        # When the backend last wrote about the shared files, and files just dropped on their tile.
        FileSyncWritten = $null
        Dropped = $null
        AaptPath = $null
        Cancel = $false
        Quit = $false
        Minimized = $false
        # Whether the toolbar has heard of the tool it asked for.
        Told = $false
    }

    # Blue accents on light grey; red only for failures. No green anywhere.
    $theme = [pscustomobject]@{
        Page = [System.Drawing.Color]::FromArgb(244, 246, 250)
        Card = [System.Drawing.Color]::White
        Border = [System.Drawing.Color]::FromArgb(222, 227, 235)
        Accent = [System.Drawing.Color]::FromArgb(37, 99, 235)
        AccentDark = [System.Drawing.Color]::FromArgb(29, 78, 216)
        AccentSoft = [System.Drawing.Color]::FromArgb(234, 241, 254)
        AccentPress = [System.Drawing.Color]::FromArgb(219, 234, 254)
        AccentBorder = [System.Drawing.Color]::FromArgb(147, 180, 247)
        Text = [System.Drawing.Color]::FromArgb(31, 41, 55)
        Muted = [System.Drawing.Color]::FromArgb(107, 114, 128)
        Disabled = [System.Drawing.Color]::FromArgb(165, 172, 182)
        Error = [System.Drawing.Color]::FromArgb(220, 38, 38)
        Output = [System.Drawing.Color]::FromArgb(249, 250, 252)
    }
    # Source Han Sans (Noto Sans SC) when installed, with its Medium weight where bold was used: small bold
    # Chinese strokes run together, Medium stays sharp. Otherwise YaHei, as before.
    $installedFonts = @((New-Object System.Drawing.Text.InstalledFontCollection).Families | ForEach-Object { $_.Name })
    $uiFont = if ($installedFonts -contains 'Noto Sans SC') { 'Noto Sans SC' } else { 'Microsoft YaHei UI' }
    $strongFont = if ($uiFont -eq 'Noto Sans SC' -and $installedFonts -contains 'Noto Sans SC Medium') { 'Noto Sans SC Medium' } else { $uiFont }
    $strongStyle = if ($strongFont -ne $uiFont) { [System.Drawing.FontStyle]::Regular } else { [System.Drawing.FontStyle]::Bold }
    $fonts = [pscustomobject]@{
        Body = New-Object System.Drawing.Font($uiFont, 9)
        Caption = New-Object System.Drawing.Font($strongFont, 9, $strongStyle)
        TileTitle = New-Object System.Drawing.Font($strongFont, 10.5, $strongStyle)
        TileHint = New-Object System.Drawing.Font($uiFont, 8.5)
        Icon = New-Object System.Drawing.Font('Segoe MDL2 Assets', 15)
        Status = New-Object System.Drawing.Font($strongFont, 9, $strongStyle)
        Log = New-Object System.Drawing.Font('Consolas', 9)
        ResultSmall = New-Object System.Drawing.Font($uiFont, 8.5)
        ResultTitle = New-Object System.Drawing.Font($strongFont, 9, $strongStyle)
        ResultStrong = New-Object System.Drawing.Font($strongFont, 10.5, $strongStyle)
        ResultCode = New-Object System.Drawing.Font('Consolas', 9.5)
        StackName = New-Object System.Drawing.Font($strongFont, 9.5, $strongStyle)
        StackClass = New-Object System.Drawing.Font('Consolas', 8.5)
        Badge = New-Object System.Drawing.Font($uiFont, 8)
        DropIcon = New-Object System.Drawing.Font('Segoe MDL2 Assets', 22)
        TileSetup = New-Object System.Drawing.Font('Segoe MDL2 Assets', 11)
    }
    $glyphs = [pscustomobject]@{
        Phone = [string][char]0xE8EA
        Stop = [string][char]0xE71A
        Download = [string][char]0xE896
        List = [string][char]0xE8FD
        Search = [string][char]0xE721
        Camera = [string][char]0xE722
        Scroll = [string][char]0xE8CB
        Layers = [string][char]0xE81E
        Package = [string][char]0xE7B8
        Wrench = [string][char]0xE90F
        Account = [string][char]0xE8F8
        Chat = [string][char]0xE90A
        Bluetooth = [string][char]0xE702
        Globe = [string][char]0xE774
        Timeline = [string][char]0xE81C
        Power = [string][char]0xE7E8
        More = [string][char]0xE712
        Calculator = [string][char]0xE8EF
        Remote = [string][char]0xE8AF
        FileSync = [string][char]0xE8F7
        Folder = [string][char]0xF12B
        Settings = [string][char]0xE713
    }
    $doubleBuffered = [System.Windows.Forms.Control].GetProperty('DoubleBuffered', [System.Reflection.BindingFlags]'NonPublic, Instance')
    $newline = [Environment]::NewLine

    function New-RoundedPath {
        param([single]$X, [single]$Y, [single]$Width, [single]$Height, [single]$Radius)

        $diameter = 2 * $Radius
        $path = New-Object System.Drawing.Drawing2D.GraphicsPath
        $path.AddArc($X, $Y, $diameter, $diameter, 180, 90)
        $path.AddArc($X + $Width - $diameter, $Y, $diameter, $diameter, 270, 90)
        $path.AddArc($X + $Width - $diameter, $Y + $Height - $diameter, $diameter, $diameter, 0, 90)
        $path.AddArc($X, $Y + $Height - $diameter, $diameter, $diameter, 90, 90)
        $path.CloseFigure()
        return $path
    }

    # Taskbar icons, one colour per kind of window: the blue wrench of the toolbar button for the tool window and
    # its dialogs, violet Bluetooth for the log analyzer, green globe for the network log, cyan clock for the combined
    # log, orange chat for the AI records, magenta folder for the files shared between computers.
    if ($null -ne $taskbarLook) {
        $icons = [pscustomobject]@{
            Tools = [Codex.DevTools.TaskbarLook]::CreateIcon($glyphs.Wrench, [System.Drawing.Color]::FromArgb(59, 130, 246), $theme.AccentDark)
            Ble = [Codex.DevTools.TaskbarLook]::CreateIcon($glyphs.Bluetooth, [System.Drawing.Color]::FromArgb(167, 139, 250), [System.Drawing.Color]::FromArgb(109, 40, 217))
            Net = [Codex.DevTools.TaskbarLook]::CreateIcon($glyphs.Globe, [System.Drawing.Color]::FromArgb(52, 211, 153), [System.Drawing.Color]::FromArgb(4, 120, 87))
            Combined = [Codex.DevTools.TaskbarLook]::CreateIcon($glyphs.Timeline, [System.Drawing.Color]::FromArgb(34, 211, 238), [System.Drawing.Color]::FromArgb(14, 116, 144))
            AiRecords = [Codex.DevTools.TaskbarLook]::CreateIcon($glyphs.Chat, [System.Drawing.Color]::FromArgb(251, 146, 60), [System.Drawing.Color]::FromArgb(234, 88, 12))
            FileSync = [Codex.DevTools.TaskbarLook]::CreateIcon($glyphs.Folder, [System.Drawing.Color]::FromArgb(219, 39, 119), [System.Drawing.Color]::FromArgb(157, 23, 77))
        }
    }
    else {
        $plainIcon = [System.Drawing.SystemIcons]::Application
        $icons = [pscustomobject]@{ Tools = $plainIcon; Ble = $plainIcon; Net = $plainIcon; Combined = $plainIcon; AiRecords = $plainIcon; FileSync = $plainIcon }
    }

    function New-Caption {
        param([string]$Text)

        $label = New-Object System.Windows.Forms.Label
        $label.Text = $Text
        $label.Font = $fonts.Caption
        $label.ForeColor = $theme.Muted
        $label.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $label.AutoEllipsis = $true
        return $label
    }

    function New-SmallButton {
        param([string]$Text)

        $button = New-Object System.Windows.Forms.Button
        $button.Text = $Text
        $button.Font = $fonts.Body
        $button.FlatStyle = [System.Windows.Forms.FlatStyle]::Flat
        $button.UseVisualStyleBackColor = $false
        $button.BackColor = $theme.Card
        $button.ForeColor = $theme.Accent
        $button.FlatAppearance.BorderColor = $theme.Border
        $button.FlatAppearance.MouseOverBackColor = $theme.AccentSoft
        $button.FlatAppearance.MouseDownBackColor = $theme.AccentPress
        $button.Cursor = [System.Windows.Forms.Cursors]::Hand
        return $button
    }

    function New-InputField {
        # A borderless text box inside a 1-pixel frame; the frame turns blue while the box has focus.
        $frame = New-Object System.Windows.Forms.Panel
        $frame.BackColor = $theme.Border
        $frame.Padding = New-Object System.Windows.Forms.Padding(1)
        $inner = New-Object System.Windows.Forms.Panel
        $inner.BackColor = $theme.Card
        $inner.Padding = New-Object System.Windows.Forms.Padding(8, 6, 6, 2)
        $inner.Dock = [System.Windows.Forms.DockStyle]::Fill
        $box = New-Object System.Windows.Forms.TextBox
        $box.BorderStyle = [System.Windows.Forms.BorderStyle]::None
        $box.BackColor = $theme.Card
        $box.ForeColor = $theme.Text
        $box.Font = $fonts.Body
        $box.Dock = [System.Windows.Forms.DockStyle]::Fill
        $inner.Controls.Add($box)
        $frame.Controls.Add($inner)
        $box.Add_Enter({ param($sender, $eventArgs) $sender.Parent.Parent.BackColor = $theme.Accent })
        $box.Add_Leave({ param($sender, $eventArgs) $sender.Parent.Parent.BackColor = $theme.Border })
        return [pscustomobject]@{ Frame = $frame; Box = $box }
    }

    function New-FramedTextArea {
        param([System.Drawing.Color]$Background, [System.Drawing.Font]$Font, [bool]$WordWrap)

        $frame = New-Object System.Windows.Forms.Panel
        $frame.BackColor = $theme.Border
        $frame.Padding = New-Object System.Windows.Forms.Padding(1)
        $inner = New-Object System.Windows.Forms.Panel
        $inner.BackColor = $Background
        $inner.Padding = New-Object System.Windows.Forms.Padding(10, 8, 2, 2)
        $inner.Dock = [System.Windows.Forms.DockStyle]::Fill
        $box = New-Object System.Windows.Forms.TextBox
        $box.Multiline = $true
        $box.ReadOnly = $true
        $box.WordWrap = $WordWrap
        $box.ScrollBars = if ($WordWrap) { [System.Windows.Forms.ScrollBars]::Vertical } else { [System.Windows.Forms.ScrollBars]::Both }
        $box.BorderStyle = [System.Windows.Forms.BorderStyle]::None
        $box.BackColor = $Background
        $box.ForeColor = $theme.Text
        $box.Font = $Font
        $box.MaxLength = 0
        $box.HideSelection = $false
        $box.Dock = [System.Windows.Forms.DockStyle]::Fill
        $inner.Controls.Add($box)
        $frame.Controls.Add($inner)
        return [pscustomobject]@{ Frame = $frame; Box = $box }
    }

    function New-FramedRichText {
        # Results use rich text so the key value can be bold and names can be monospaced.
        $frame = New-Object System.Windows.Forms.Panel
        $frame.BackColor = $theme.Border
        $frame.Padding = New-Object System.Windows.Forms.Padding(1)
        $inner = New-Object System.Windows.Forms.Panel
        $inner.BackColor = $theme.Output
        $inner.Padding = New-Object System.Windows.Forms.Padding(12, 10, 2, 2)
        $inner.Dock = [System.Windows.Forms.DockStyle]::Fill
        $box = New-Object System.Windows.Forms.RichTextBox
        $box.ReadOnly = $true
        $box.DetectUrls = $false
        $box.WordWrap = $true
        $box.ScrollBars = [System.Windows.Forms.RichTextBoxScrollBars]::Vertical
        $box.BorderStyle = [System.Windows.Forms.BorderStyle]::None
        $box.BackColor = $theme.Output
        $box.ForeColor = $theme.Text
        $box.Font = $fonts.Body
        $box.HideSelection = $false
        $box.Dock = [System.Windows.Forms.DockStyle]::Fill
        $inner.Controls.Add($box)
        $frame.Controls.Add($inner)
        return [pscustomobject]@{ Frame = $frame; Box = $box }
    }

    $tilePaint = {
        param($sender, $eventArgs)

        $tile = $sender.Tag
        $graphics = $eventArgs.Graphics
        $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.Clear($theme.Page)
        $enabled = $sender.Enabled
        # A tile with something new behind it, or with files held over it, stands out as one under the mouse does.
        $hover = ($tile.Hover -or $tile.Count -gt 0 -or $tile.Over) -and $enabled
        $path = New-RoundedPath -X 0.5 -Y 0.5 -Width ($sender.Width - 1.5) -Height ($sender.Height - 1.5) -Radius 10
        $fill = New-Object System.Drawing.SolidBrush($(if ($hover) { $theme.AccentSoft } else { $theme.Card }))
        $pen = New-Object System.Drawing.Pen($(if ($tile.Over) { $theme.Accent } elseif ($hover) { $theme.AccentBorder } else { $theme.Border }))
        if ($tile.Over) { $pen.DashStyle = [System.Drawing.Drawing2D.DashStyle]::Dash }
        $circle = New-Object System.Drawing.SolidBrush($(if ($hover) { $theme.Card } else { $theme.AccentSoft }))
        try {
            $graphics.FillPath($fill, $path)
            $graphics.DrawPath($pen, $path)
            $size = 40
            $top = [int](($sender.Height - $size) / 2)
            $graphics.FillEllipse($circle, 16, $top, $size, $size)
            $centered = [System.Windows.Forms.TextFormatFlags]'HorizontalCenter, VerticalCenter, NoPadding'
            $line = [System.Windows.Forms.TextFormatFlags]'Left, VerticalCenter, EndEllipsis, NoPadding, NoPrefix'
            [System.Windows.Forms.TextRenderer]::DrawText($graphics, $tile.Glyph, $fonts.Icon, [System.Drawing.Rectangle]::new(16, $top, $size, $size), $(if ($enabled) { $theme.Accent } else { $theme.Disabled }), $centered)
            $left = 16 + $size + 14
            $width = $sender.Width - $left - 12
            if ($null -ne $tile.On) {
                # A switch at the right end, for a tile that turns something on and off.
                $width -= 58
                $switchLeft = $sender.Width - 60
                $switchTop = [int](($sender.Height - 22) / 2)
                $track = New-RoundedPath -X $switchLeft -Y $switchTop -Width 42 -Height 22 -Radius 11
                $trackFill = New-Object System.Drawing.SolidBrush($(if ($tile.On -and $enabled) { $theme.Accent } else { $theme.Disabled }))
                $knobFill = New-Object System.Drawing.SolidBrush($theme.Card)
                try {
                    $graphics.FillPath($trackFill, $track)
                    $graphics.FillEllipse($knobFill, $switchLeft + $(if ($tile.On) { 23 } else { 3 }), $switchTop + 3, 16, 16)
                }
                finally {
                    $knobFill.Dispose()
                    $trackFill.Dispose()
                    $track.Dispose()
                }
            }
            if ($null -ne $tile.Setup) {
                # A gear at the right end, for a tile whose click needs something set beforehand.
                $width -= 28
                $gear = if (-not $enabled) { $theme.Disabled } elseif ($tile.SetupHover) { $theme.Accent } else { $theme.Muted }
                [System.Windows.Forms.TextRenderer]::DrawText($graphics, $glyphs.Settings, $fonts.TileSetup, [System.Drawing.Rectangle]::new($sender.Width - 40, 0, 32, $sender.Height), $gear, $centered)
            }
            if ($tile.Count -gt 0) {
                # How many new things, in a badge at the right end.
                $count = if ($tile.Count -gt 999) { '999+' } else { [string]$tile.Count }
                $badgeWidth = [Math]::Max(20, [System.Windows.Forms.TextRenderer]::MeasureText($count, $fonts.Caption).Width + 4)
                $width -= $badgeWidth + 10
                $badge = New-RoundedPath -X ($sender.Width - 14 - $badgeWidth) -Y ([int](($sender.Height - 20) / 2)) -Width $badgeWidth -Height 20 -Radius 10
                $badgeFill = New-Object System.Drawing.SolidBrush($(if ($enabled) { $theme.Accent } else { $theme.Disabled }))
                try {
                    $graphics.FillPath($badgeFill, $badge)
                    [System.Windows.Forms.TextRenderer]::DrawText($graphics, $count, $fonts.Caption, [System.Drawing.Rectangle]::new($sender.Width - 14 - $badgeWidth, [int](($sender.Height - 20) / 2), $badgeWidth, 20), $theme.Card, $centered)
                }
                finally {
                    $badgeFill.Dispose()
                    $badge.Dispose()
                }
            }
            $middle = [int]($sender.Height / 2)
            [System.Windows.Forms.TextRenderer]::DrawText($graphics, $tile.Title, $fonts.TileTitle, [System.Drawing.Rectangle]::new($left, $middle - 22, $width, 22), $(if ($enabled) { $theme.Text } else { $theme.Disabled }), $line)
            [System.Windows.Forms.TextRenderer]::DrawText($graphics, $tile.Hint, $fonts.TileHint, [System.Drawing.Rectangle]::new($left, $middle + 1, $width, 20), $(if (-not $enabled) { $theme.Disabled } elseif ($tile.Count -gt 0 -or $tile.Over) { $theme.AccentDark } else { $theme.Muted }), $line)
        }
        finally {
            $circle.Dispose()
            $pen.Dispose()
            $fill.Dispose()
            $path.Dispose()
        }
    }

    function New-ActionTile {
        # On: $true or $false draws a switch in that position; without it the tile is a plain button.
        # Setup: what the gear at the right end does, and a right-click anywhere on the tile; without it no gear.
        param([string]$Glyph, [string]$Title, [string]$Hint, [scriptblock]$Action, $On = $null, [scriptblock]$Setup = $null)

        $panel = New-Object System.Windows.Forms.Panel
        $panel.Cursor = [System.Windows.Forms.Cursors]::Hand
        # Count: how many new things are behind the tile, 0 for none. Over: files are held over it.
        $panel.Tag = [pscustomobject]@{ Glyph = $Glyph; Title = $Title; Hint = $Hint; Hover = $false; Action = $Action; On = $On; Setup = $Setup; SetupHover = $false; Count = 0; Over = $false }
        $doubleBuffered.SetValue($panel, $true, $null)
        $panel.Add_Paint($tilePaint)
        $panel.Add_MouseEnter({ param($sender, $eventArgs) $sender.Tag.Hover = $true; $sender.Invalidate() })
        $panel.Add_MouseLeave({ param($sender, $eventArgs) $sender.Tag.Hover = $false; $sender.Tag.SetupHover = $false; $sender.Invalidate() })
        if ($null -ne $Setup) {
            $panel.Add_MouseMove({
                param($sender, $eventArgs)
                $over = $eventArgs.X -ge $sender.Width - 44
                if ($over -ne $sender.Tag.SetupHover) {
                    $sender.Tag.SetupHover = $over
                    $sender.Invalidate()
                }
            })
        }
        $panel.Add_EnabledChanged({ param($sender, $eventArgs) $sender.Invalidate() })
        $panel.Add_Click({
            param($sender, $eventArgs)
            if ($sender.Enabled -and -not $state.Busy) {
                if ($null -ne $sender.Tag.Setup -and ($eventArgs.Button -eq [System.Windows.Forms.MouseButtons]::Right -or $eventArgs.X -ge $sender.Width - 44)) {
                    & $sender.Tag.Setup
                }
                else {
                    & $sender.Tag.Action
                }
            }
        })
        return $panel
    }

    function Invoke-Adb {
        param(
            [Parameter(Mandatory = $true)]
            [string[]]$Arguments,

            [int]$TimeoutSeconds = 30,

            # Another program run the same way, e.g. aapt.
            [string]$FileName = $state.AdbPath
        )

        if ($script:DevToolsRustAndroidPath) {
            $request = @{op='run'; path=$FileName; arguments=$Arguments; timeout=$TimeoutSeconds}
            return Invoke-AndroidCore -Request $request -UiState $state
        }
        # adb runs as a child process while the window keeps responding; it is stopped after the time limit.
        $info = New-Object System.Diagnostics.ProcessStartInfo
        $info.FileName = $FileName
        $info.StandardOutputEncoding = [Text.Encoding]::UTF8
        $info.Arguments = ConvertTo-ProcessArgumentString -Arguments $Arguments
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardOutput = $true
        $info.RedirectStandardError = $true
        $info.StandardErrorEncoding = [Text.Encoding]::UTF8
        $process = [System.Diagnostics.Process]::Start($info)
        $buffer = New-Object System.IO.MemoryStream
        try {
            $copy = $process.StandardOutput.BaseStream.CopyToAsync($buffer)
            $errorRead = $process.StandardError.ReadToEndAsync()
            $watch = [System.Diagnostics.Stopwatch]::StartNew()
            $timedOut = $false
            $exitedAt = -1
            while ($true) {
                if ($process.HasExited) {
                    if ($exitedAt -lt 0) {
                        $exitedAt = $watch.Elapsed.TotalSeconds
                    }
                    # A freshly started adb server can hold the output pipe open, so do not wait on it for long.
                    if (($copy.IsCompleted -and $errorRead.IsCompleted) -or ($watch.Elapsed.TotalSeconds - $exitedAt) -gt 2) {
                        break
                    }
                }
                elseif ($state.Closing -or $watch.Elapsed.TotalSeconds -gt $TimeoutSeconds) {
                    $timedOut = $true
                    try { $process.Kill() } catch { }
                    [void]$process.WaitForExit(2000)
                    break
                }
                [System.Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 20
            }

            try { [void]$copy.Wait(500) } catch { }
            $bytes = $buffer.ToArray()
            $errorText = ''
            if ($errorRead.IsCompleted -and -not $errorRead.IsFaulted) {
                $errorText = [string]$errorRead.Result
            }
            return [pscustomobject]@{
                ExitCode = $(if ($process.HasExited) { $process.ExitCode } else { -1 })
                TimedOut = $timedOut
                TimeoutSeconds = $TimeoutSeconds
                Bytes = $bytes
                Output = [Text.Encoding]::UTF8.GetString($bytes)
                Error = $errorText
            }
        }
        finally {
            $process.Dispose()
        }
    }

    function Get-AdbErrorDetail {
        param($Result)

        return (@(($Result.Error -split "`r?`n") | Where-Object { $_.Trim() -and -not $_.StartsWith('*') }) -join ' ').Trim()
    }

    function Test-AdbFailed {
        param($Result)

        return ($Result.TimedOut -or ($Result.ExitCode -ne 0 -and [bool](Get-AdbErrorDetail -Result $Result)))
    }

    function Get-AdbFailureText {
        param($Result)

        if ($Result.TimedOut) {
            return ($T.TimedOut -f $Result.TimeoutSeconds)
        }
        $detail = Get-AdbErrorDetail -Result $Result
        if (-not $detail) {
            $detail = (@(($Result.Output -split "`r?`n") | Where-Object { $_.Trim() }) | Select-Object -Last 1)
        }
        if (-not $detail) {
            $detail = 'exit code ' + $Result.ExitCode
        }
        return ($T.AdbFailed -f $detail)
    }

    function Get-DeviceLabel {
        param($Device)

        $separator = '  ' + [char]0x00B7 + '  '
        if ($Device.State -eq 'device') {
            if ($Device.Model) { return ($Device.Model + $separator + $Device.Serial) }
            return $Device.Serial
        }
        $reason = if ($Device.State -eq 'unauthorized') { $T.StateUnauthorized } elseif ($Device.State -eq 'offline') { $T.StateOffline } else { $Device.State }
        return ($Device.Serial + $separator + $reason)
    }

    # ---------------- Main window ----------------

    $form = New-Object System.Windows.Forms.Form
    $form.Text = $T.Title
    $form.Font = $fonts.Body
    $form.BackColor = $theme.Page
    $form.ForeColor = $theme.Text
    # As high as fits on a 1080-pixel screen; the result box takes what the tiles leave.
    $form.ClientSize = New-Object System.Drawing.Size(640, 990)
    $form.MinimumSize = New-Object System.Drawing.Size(560, 956)
    $form.MaximizeBox = $false
    $form.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterScreen
    if ($null -ne $taskbarLook) { $taskbarLook::Apply($form, $icons.Tools) } else { $form.Icon = $icons.Tools }

    $phoneCaption = New-Caption -Text $T.Phone
    $phoneBox = New-Object System.Windows.Forms.ComboBox
    $phoneBox.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
    $phoneBox.FlatStyle = [System.Windows.Forms.FlatStyle]::Flat
    $phoneBox.DrawMode = [System.Windows.Forms.DrawMode]::OwnerDrawFixed
    $phoneBox.ItemHeight = 24
    $phoneBox.BackColor = $theme.Card
    $phoneBox.Font = $fonts.Body
    $phoneBox.Add_DrawItem({
        param($sender, $eventArgs)

        $eventArgs.DrawBackground()
        if ($eventArgs.Index -ge 0) {
            $selected = ($eventArgs.State -band [System.Windows.Forms.DrawItemState]::Selected) -ne 0
            $color = if ($selected) { [System.Drawing.SystemColors]::HighlightText } else { $theme.Text }
            $bounds = $eventArgs.Bounds
            [System.Windows.Forms.TextRenderer]::DrawText(
                $eventArgs.Graphics,
                [string]$sender.Items[$eventArgs.Index],
                $sender.Font,
                [System.Drawing.Rectangle]::new($bounds.X + 6, $bounds.Y, $bounds.Width - 8, $bounds.Height),
                $color,
                [System.Windows.Forms.TextFormatFlags]'Left, VerticalCenter, EndEllipsis, NoPrefix'
            )
        }
    })
    $refreshButton = New-SmallButton -Text $T.Refresh

    # Pairs: the app on screen, installing and building, screenshots, Bluetooth logs, the two log analyzers and under
    # them the combined log of both beside the installer account; then the AI records and the remote connection to
    # another computer. Last the files shared with that computer, and what is seldom needed and has a window of its own.
    $remoteTile = New-ActionTile -Glyph $glyphs.Remote -Title $T.Remote -Hint $T.RemoteHintNone -Action { Connect-RemoteComputer } -Setup { Open-RemoteSettings }
    $mainTips = New-Object System.Windows.Forms.ToolTip
    $mainTips.SetToolTip($remoteTile, $T.RemoteTip)
    $fileSyncTile = New-ActionTile -Glyph $glyphs.FileSync -Title $T.FileSync -Hint $T.FileSyncHint -Action { Invoke-DevAction -Title $T.FileSync -Body { Open-FileSync } }
    $mainTips.SetToolTip($fileSyncTile, $T.FileSyncTip)
    $tiles = @(
        (New-ActionTile -Glyph $glyphs.Phone -Title $T.Activity -Hint $T.ActivityHint -Action { Invoke-DevAction -Title $T.Activity -Body { Invoke-ActivityCheck } }),
        (New-ActionTile -Glyph $glyphs.Layers -Title $T.TaskStacks -Hint $T.TaskStacksHint -Action { Invoke-DevAction -Title $T.TaskStacks -Body { Open-TaskWindow } }),
        (New-ActionTile -Glyph $glyphs.Package -Title $T.ApkTitle -Hint $T.ApkHint -Action { Open-InstallWindow }),
        (New-ActionTile -Glyph $glyphs.Stop -Title $T.StopGradle -Hint $T.StopGradleHint -Action { Invoke-DevAction -Title $T.StopGradle -Body { Invoke-GradleStop } }),
        (New-ActionTile -Glyph $glyphs.Camera -Title $T.Screenshot -Hint $T.ScreenshotHint -Action { Invoke-DevAction -Title $T.Screenshot -Body { Invoke-PhoneScreenshot } } -Setup { Open-ScreenshotSettings }),
        (New-ActionTile -Glyph $glyphs.Scroll -Title $T.LongScreenshot -Hint $T.LongScreenshotHint -Action { Invoke-DevAction -Title $T.LongScreenshot -Body { Invoke-LongScreenshot } } -Setup { Open-ScreenshotSettings }),
        (New-ActionTile -Glyph $glyphs.Download -Title $T.ExportBle -Hint $T.ExportBleHint -Action { Invoke-DevAction -Title $T.ExportBle -Body { Invoke-BleExport } }),
        (New-ActionTile -Glyph $glyphs.List -Title $T.ShowBle -Hint $T.ShowBleHint -Action { Invoke-DevAction -Title $T.ShowBle -Body { Open-LogViewer } }),
        (New-ActionTile -Glyph $glyphs.Search -Title $T.AnalyzeBle -Hint $T.AnalyzeBleHint -Action { Invoke-DevAction -Title $T.AnalyzeBle -Body { Open-BleAnalyzer } }),
        (New-ActionTile -Glyph $glyphs.Globe -Title $T.NetLog -Hint $T.NetLogHint -Action { Invoke-DevAction -Title $T.NetLog -Body { Open-NetLog } }),
        (New-ActionTile -Glyph $glyphs.Timeline -Title $T.CombinedLog -Hint $T.CombinedLogHint -Action { Invoke-DevAction -Title $T.CombinedLog -Body { Open-CombinedLog } }),
        (New-ActionTile -Glyph $glyphs.Account -Title $T.AccountTitle -Hint $T.AccountHint -Action { Open-AccountWindow }),
        (New-ActionTile -Glyph $glyphs.Chat -Title $T.AiRecords -Hint $T.AiRecordsHint -Action { Invoke-DevAction -Title $T.AiRecords -Body { Open-AiRecords } }),
        $remoteTile,
        $fileSyncTile,
        (New-ActionTile -Glyph $glyphs.More -Title $T.More -Hint $T.MoreHint -Action { Open-MoreWindow })
    )
    foreach ($tile in $tiles | Where-Object { $_.Tag.Title -in $T.Screenshot, $T.LongScreenshot }) { $mainTips.SetToolTip($tile, $T.ScreenshotTip) }

    $pathCaption = New-Caption -Text $T.PathGroup
    # The project the Bluetooth tools work for (Octopus or evchargo): each keeps its own log folder and app package,
    # and the BLE analyzer follows the same choice.
    $projectLabel = New-Caption -Text $T.Project
    $projectLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleRight
    $projectBox = New-Object System.Windows.Forms.ComboBox
    $projectBox.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
    $projectBox.FlatStyle = [System.Windows.Forms.FlatStyle]::Flat
    $projectBox.BackColor = $theme.Card
    $projectBox.Font = $fonts.Body
    $projectKeys = @('octopus', 'evchargo')
    [void]$projectBox.Items.AddRange([object[]]@($T.ProjectOctopus, $T.ProjectEvchargo))
    $projectBox.SelectedIndex = [Math]::Max(0, [Array]::IndexOf($projectKeys, (Get-DevProjectKey -Settings $settings)))
    $remoteLabel = New-Object System.Windows.Forms.Label
    $remoteLabel.Text = $T.RemotePath
    $remoteLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
    $remoteField = New-InputField
    $remoteField.Box.Text = Get-DevProjectValue -Settings $settings -Name 'RemoteLogPath'
    $defaultButton = New-SmallButton -Text $T.Default
    $packageLabel = New-Object System.Windows.Forms.Label
    $packageLabel.Text = $T.ApPackage
    $packageLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
    $packageField = New-InputField
    $packageField.Box.Text = Get-DevProjectValue -Settings $settings -Name 'ApLogPackage'
    $packageDefaultButton = New-SmallButton -Text $T.Default
    $exportLabel = New-Object System.Windows.Forms.Label
    $exportLabel.Text = $T.ExportPath
    $exportLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
    $exportField = New-InputField
    $exportField.Box.Text = $settings.ExportPath
    $browseButton = New-SmallButton -Text $T.Browse

    $statusLabel = New-Object System.Windows.Forms.Label
    $statusLabel.Font = $fonts.Status
    $statusLabel.ForeColor = $theme.Muted
    $statusLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
    $statusLabel.AutoEllipsis = $true
    $statusLabel.UseMnemonic = $false
    $statusLabel.Text = $T.Ready
    $clearButton = New-SmallButton -Text $T.Clear
    # Shown in place of "clear" while a long screenshot is being taken.
    $stopButton = New-SmallButton -Text $T.StopLong
    $stopButton.ForeColor = $theme.Error
    $stopButton.Visible = $false
    $stopButton.Add_Click({ $state.Cancel = $true; $stopButton.Enabled = $false })
    $stopButton.Add_VisibleChanged({ $stopButton.Enabled = $true })
    $output = New-FramedRichText

    $form.Controls.AddRange([System.Windows.Forms.Control[]]@(
        $phoneCaption, $phoneBox, $refreshButton,
        $pathCaption, $projectLabel, $projectBox, $remoteLabel, $remoteField.Frame, $defaultButton, $packageLabel, $packageField.Frame, $packageDefaultButton, $exportLabel, $exportField.Frame, $browseButton,
        $statusLabel, $clearButton, $stopButton, $output.Frame
    ))
    $form.Controls.AddRange([System.Windows.Forms.Control[]]$tiles)
    $busyControls = @($tiles) + @($phoneBox, $refreshButton, $projectBox, $defaultButton, $packageDefaultButton, $browseButton)

    function Update-MainLayout {
        $width = $form.ClientSize.Width
        $height = $form.ClientSize.Height
        $pad = 20
        $inner = $width - 2 * $pad
        $buttonWidth = 76

        $phoneCaption.SetBounds($pad, 14, $inner, 20)
        $phoneBox.SetBounds($pad, 38, $inner - $buttonWidth - 10, 30)
        $refreshButton.SetBounds($width - $pad - $buttonWidth, 37, $buttonWidth, 32)

        # Two tiles per row; a last tile without a partner spans the row.
        $tileWidth = [int](($inner - 12) / 2)
        $tileHeight = 58
        $rowHeight = $tileHeight + 8
        for ($index = 0; $index -lt $tiles.Count; $index++) {
            $column = $index % 2
            $wide = $index -eq $tiles.Count - 1 -and $column -eq 0
            $left = if ($column -eq 0) { $pad } else { $width - $pad - $tileWidth }
            $tiles[$index].SetBounds($left, 86 + [int][Math]::Floor($index / 2) * $rowHeight, $(if ($wide) { $inner } else { $tileWidth }), $tileHeight)
        }
        $y = 86 + [int][Math]::Ceiling($tiles.Count / 2) * $rowHeight + 8

        $labelWidth = 86
        $fieldLeft = $pad + $labelWidth
        $fieldWidth = $inner - $labelWidth - $buttonWidth - 10
        $projectWidth = 130
        $pathCaption.SetBounds($pad, $y, $inner - $projectWidth - 60, 20)
        $projectLabel.SetBounds($width - $pad - $projectWidth - 54, $y, 48, 20)
        $projectBox.SetBounds($width - $pad - $projectWidth, $y - 4, $projectWidth, 24)
        $remoteLabel.SetBounds($pad, $y + 26, $labelWidth, 32)
        $remoteField.Frame.SetBounds($fieldLeft, $y + 26, $fieldWidth, 32)
        $defaultButton.SetBounds($width - $pad - $buttonWidth, $y + 26, $buttonWidth, 32)
        $packageLabel.SetBounds($pad, $y + 66, $labelWidth, 32)
        $packageField.Frame.SetBounds($fieldLeft, $y + 66, $fieldWidth, 32)
        $packageDefaultButton.SetBounds($width - $pad - $buttonWidth, $y + 66, $buttonWidth, 32)
        $exportLabel.SetBounds($pad, $y + 106, $labelWidth, 32)
        $exportField.Frame.SetBounds($fieldLeft, $y + 106, $fieldWidth, 32)
        $browseButton.SetBounds($width - $pad - $buttonWidth, $y + 106, $buttonWidth, 32)

        $statusLabel.SetBounds($pad, $y + 156, $inner - 112, 28)
        $clearButton.SetBounds($width - $pad - 86, $y + 154, 86, 32)
        $stopButton.SetBounds($width - $pad - 102, $y + 154, 102, 32)
        $output.Frame.SetBounds($pad, $y + 194, $inner, [Math]::Max(80, $height - $y - 194 - $pad))
    }

    function Set-Status {
        param([string]$Text, [string]$Kind = 'Muted')

        $statusLabel.ForeColor = switch ($Kind) {
            'Success' { $theme.Accent }
            'Failure' { $theme.Error }
            default { $theme.Muted }
        }
        $statusLabel.Text = $Text
        $statusLabel.Refresh()
    }

    function New-ResultLine {
        param(
            [string]$Label = '',
            [string]$Value = '',
            # Strong: the key result, bold and blue. Code: names and paths, monospaced. Muted: raw detail.
            [ValidateSet('Plain', 'Strong', 'Code', 'Muted', 'Error')]
            [string]$Style = 'Plain'
        )

        return [pscustomobject]@{ Label = $Label; Value = $Value; Style = $Style }
    }

    function Add-OutputText {
        param([string]$Text, [System.Drawing.Font]$Font, [System.Drawing.Color]$Color, $Box = $output.Box)

        $box = $Box
        $box.SelectionStart = $box.TextLength
        $box.SelectionLength = 0
        $box.SelectionFont = $Font
        $box.SelectionColor = $Color
        $box.SelectedText = $Text
    }

    function Set-OutputParagraph {
        param([int]$Indent, [int]$Hanging, $Box = $output.Box)

        $box = $Box
        $box.SelectionStart = $box.TextLength
        $box.SelectionLength = 0
        $box.SelectionIndent = $Indent
        $box.SelectionHangingIndent = $Hanging
        $box.SelectionTabs = [int[]]@($Indent + $Hanging)
    }

    function Write-Result {
        param(
            [string]$Title,
            [AllowEmptyCollection()]
            [object[]]$Lines = @(),
            [bool]$Success,
            [string]$Summary,
            # A header word other than success / failure, e.g. "cancelled", shown in grey.
            [string]$Word = '',
            # Another result box (the APK install window) and no main status line.
            $Box = $output.Box,
            [switch]$NoStatus
        )

        # Each result: a header line, then "label  value" rows. A wrapped value continues under its own column.
        $word = if ($Word) { $Word } elseif ($Success) { $T.Success } else { $T.Failure }
        $box = $Box
        $box.ReadOnly = $false
        try {
            Set-OutputParagraph -Indent 0 -Hanging 0 -Box $box
            if ($box.TextLength -gt 0) {
                Add-OutputText -Text "`n" -Font $fonts.ResultSmall -Color $theme.Muted -Box $box
            }
            Add-OutputText -Text ((Get-Date -Format 'HH:mm:ss') + '   ') -Font $fonts.ResultSmall -Color $theme.Muted -Box $box
            Add-OutputText -Text $Title -Font $fonts.ResultTitle -Color $theme.Text -Box $box
            Add-OutputText -Text ('   ' + $word + "`n") -Font $fonts.ResultTitle -Color $(if ($Word) { $theme.Muted } elseif ($Success) { $theme.Accent } else { $theme.Error }) -Box $box
            foreach ($item in $Lines) {
                $line = if ($item -isnot [string]) { $item } elseif ($Success) { New-ResultLine -Value $item } else { New-ResultLine -Value $item -Style Error }
                Set-OutputParagraph -Indent 14 -Hanging $(if ($line.Label) { 78 } else { 0 }) -Box $box
                if ($line.Label) {
                    Add-OutputText -Text ($line.Label + "`t") -Font $fonts.ResultSmall -Color $theme.Muted -Box $box
                }
                switch ($line.Style) {
                    'Strong' { $font = $fonts.ResultStrong; $color = $theme.Accent }
                    'Code' { $font = $fonts.ResultCode; $color = $theme.Text }
                    'Muted' { $font = $fonts.ResultSmall; $color = $theme.Muted }
                    'Error' { $font = $fonts.Body; $color = $theme.Error }
                    default { $font = $fonts.Body; $color = $theme.Text }
                }
                Add-OutputText -Text ($line.Value + "`n") -Font $font -Color $color -Box $box
            }
        }
        finally {
            $box.ReadOnly = $true
        }
        $box.SelectionStart = $box.TextLength
        $box.ScrollToCaret()
        if ($NoStatus) { return }
        $summaryText = if ($Summary) { $Summary.Replace("`r", ' ').Replace("`n", ' ') } else { $word }
        $state.LastSummary = $summaryText
        Set-Status -Text ([string][char]0x25CF + '  ' + $word + '  ' + $summaryText) -Kind $(if ($Word) { 'Muted' } elseif ($Success) { 'Success' } else { 'Failure' })
    }

    function Set-Busy {
        param([bool]$Busy, [string]$Title = '')

        $state.Busy = $Busy
        foreach ($control in $busyControls) {
            $control.Enabled = -not $Busy
        }
        $form.UseWaitCursor = $Busy
        if ($Busy) {
            Set-Status -Text ($T.Running -f $Title)
        }
        else {
            # A disabled tile misses the mouse leaving it, so its highlight is worked out again here.
            foreach ($tile in $tiles) {
                $tile.Tag.Hover = $tile.ClientRectangle.Contains($tile.PointToClient([System.Windows.Forms.Cursor]::Position))
                $tile.Invalidate()
            }
        }
    }

    function Invoke-DevAction {
        param([string]$Title, [scriptblock]$Body)

        if ($state.Busy) {
            return
        }
        Set-Busy -Busy $true -Title $Title
        try {
            & $Body
        }
        catch {
            $message = $_.Exception.Message
            Write-Result -Title $Title -Lines @($message) -Success $false -Summary $message
        }
        finally {
            if (-not $form.IsDisposed) {
                Set-Busy -Busy $false
            }
        }
    }

    function Update-DeviceList {
        if (-not $state.AdbPath) {
            $state.AdbPath = Find-AdbPath
        }
        $devices = @()
        if ($state.AdbPath) {
            $result = Invoke-Adb -Arguments @('devices', '-l') -TimeoutSeconds 20
            if (-not $result.TimedOut) {
                $devices = @(ConvertFrom-AdbDeviceList -Text $result.Output)
            }
        }

        $state.Devices = $devices
        $state.Populating = $true
        try {
            $phoneBox.BeginUpdate()
            $phoneBox.Items.Clear()
            foreach ($device in $devices) {
                [void]$phoneBox.Items.Add((Get-DeviceLabel -Device $device))
            }
            if ($devices.Count -eq 0) {
                [void]$phoneBox.Items.Add($(if ($state.AdbPath) { $T.NoPhone } else { $T.NoAdb }))
                $phoneBox.SelectedIndex = 0
            }
            else {
                # Prefer the phone chosen last time, then the first one that is ready to use.
                $index = -1
                for ($i = 0; $i -lt $devices.Count; $i++) {
                    if ($devices[$i].Serial -eq $settings.Serial) { $index = $i; break }
                }
                if ($index -lt 0) {
                    for ($i = 0; $i -lt $devices.Count; $i++) {
                        if ($devices[$i].State -eq 'device') { $index = $i; break }
                    }
                }
                $phoneBox.SelectedIndex = [Math]::Max(0, $index)
            }
        }
        finally {
            $phoneBox.EndUpdate()
            $state.Populating = $false
        }
    }

    function Get-UsableDevice {
        param([string]$Title)

        if (-not $state.AdbPath) {
            $state.AdbPath = Find-AdbPath
        }
        if (-not $state.AdbPath) {
            Write-Result -Title $Title -Lines @($T.NoAdb) -Success $false -Summary $T.NoAdb
            return $null
        }
        $index = $phoneBox.SelectedIndex
        if ($index -lt 0 -or $index -ge @($state.Devices).Count) {
            Write-Result -Title $Title -Lines @($T.NeedPhone) -Success $false -Summary $T.NeedPhone
            return $null
        }
        $device = @($state.Devices)[$index]
        if ($device.State -ne 'device') {
            $message = $T.PhoneUnusable -f (Get-DeviceLabel -Device $device)
            Write-Result -Title $Title -Lines @($message) -Success $false -Summary $message
            return $null
        }
        return $device
    }

    function Save-PathInputs {
        param([string]$Title, [switch]$Quiet)

        $remote = $remoteField.Box.Text.Trim()
        if ($remote.Length -gt 1) {
            $remote = $remote.TrimEnd('/')
        }
        $export = $exportField.Box.Text.Trim()
        if ($export -notmatch '^[A-Za-z]:\\$') {
            $export = $export.TrimEnd('\')
        }
        if (-not (Test-RemoteLogPath -Path $remote)) {
            if (-not $Quiet) { Write-Result -Title $Title -Lines @($T.BadRemotePath) -Success $false -Summary $T.BadRemotePath }
            return $false
        }
        if (-not (Test-LocalExportPath -Path $export)) {
            if (-not $Quiet) { Write-Result -Title $Title -Lines @($T.BadExportPath) -Success $false -Summary $T.BadExportPath }
            return $false
        }
        $package = $packageField.Box.Text.Trim()
        if (-not (Test-AndroidPackageName -Name $package)) {
            if (-not $Quiet) { Write-Result -Title $Title -Lines @($T.BadPackage) -Success $false -Summary $T.BadPackage }
            return $false
        }
        Set-DevProjectValue -Settings $settings -Name 'RemoteLogPath' -Value $remote
        $settings.ExportPath = $export
        Set-DevProjectValue -Settings $settings -Name 'ApLogPackage' -Value $package
        try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
        Sync-BleProjectPackages
        return $true
    }

    function Sync-BleProjectPackages {
        # The analyzer's evchargo capture reads only this app's log; it is told the package set here.
        if ('Codex.Ble.BleProject' -as [type]) {
            [Codex.Ble.BleProject]::Evchargo.Package = Get-DevProjectValue -Settings $settings -Name 'ApLogPackage' -Project 'evchargo'
            [Codex.Ble.BleProject]::Octopus.Package = Get-DevProjectValue -Settings $settings -Name 'ApLogPackage' -Project 'octopus'
        }
        # The network log window reads only the project's app too.
        if ('Codex.NetLog.NetLogWindow' -as [type]) {
            [Codex.NetLog.NetLogWindow]::SetPackages((Get-DevProjectValue -Settings $settings -Name 'ApLogPackage' -Project 'octopus'), (Get-DevProjectValue -Settings $settings -Name 'ApLogPackage' -Project 'evchargo'))
        }
    }

    function Set-DevProject {
        # Switches the project: the fields show its log folder and package. Picked in the analyzer, the tool window
        # follows; picked here, open analyzer windows follow.
        param([string]$Key, [switch]$FromAnalyzer)

        if ($Key -notin $projectKeys) { return }
        if ((Get-DevProjectKey -Settings $settings) -ne $Key) {
            [void](Save-PathInputs -Title $T.PathGroup -Quiet)
            $settings.BleProject = $Key
            $remoteField.Box.Text = Get-DevProjectValue -Settings $settings -Name 'RemoteLogPath'
            $packageField.Box.Text = Get-DevProjectValue -Settings $settings -Name 'ApLogPackage'
            try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
        }
        $index = [Array]::IndexOf($projectKeys, $Key)
        if ($projectBox.SelectedIndex -ne $index) {
            $state.ProjectChanging = $true
            try { $projectBox.SelectedIndex = $index } finally { $state.ProjectChanging = $false }
        }
        Set-Status -Text ($T.ProjectSwitched -f $projectBox.Items[$index])
        if (-not $FromAnalyzer -and ('Codex.Ble.AnalyzerWindow' -as [type])) {
            [Codex.Ble.AnalyzerWindow]::ApplyProject($Key)
        }
        # Open network log and combined log windows follow from wherever the pick came (the window that made it
        # already has it).
        if ('Codex.NetLog.NetLogWindow' -as [type]) {
            [Codex.NetLog.NetLogWindow]::ApplyProject($Key)
        }
        if ('Codex.Combined.CombinedLogWindow' -as [type]) {
            [Codex.Combined.CombinedLogWindow]::ApplyProject($Key)
        }
    }

    function Invoke-ActivityCheck {
        $device = Get-UsableDevice -Title $T.Activity
        if ($null -eq $device) {
            return
        }
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.LabelPhone -Value (Get-DeviceLabel -Device $device)))

        $result = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', 'dumpsys activity activities | grep -E ResumedActivity') -TimeoutSeconds 20
        if (Test-AdbFailed -Result $result) {
            $message = Get-AdbFailureText -Result $result
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
            Write-Result -Title $T.Activity -Lines $lines.ToArray() -Success $false -Summary $message
            return
        }
        $parsed = ConvertFrom-ActivityDump -Text $result.Output
        if ($null -eq $parsed.Activity) {
            # Some screens (lock screen, system dialogs) have no resumed activity; the focused window still tells what is shown.
            $focusResult = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', "dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'") -TimeoutSeconds 20
            $focus = ConvertFrom-WindowFocusDump -Text $focusResult.Output
            if ($null -eq $focus.Activity) {
                $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.ActivityMissing -Style Error))
                foreach ($line in @($parsed.Lines) + @($focus.Lines)) { $lines.Add((New-ResultLine -Label $T.LabelRaw -Value $line -Style Muted)) }
                Write-Result -Title $T.Activity -Lines $lines.ToArray() -Success $false -Summary $T.ActivityMissing
                return
            }
            $lines.Add((New-ResultLine -Label $T.LabelNote -Value $T.FocusFallback -Style Muted))
            $parsed = $focus
        }

        # The activity itself stands out; package and full class name follow on their own lines.
        $activity = $parsed.Activity
        $shortName = $activity.ClassName.Substring($activity.ClassName.LastIndexOf('.') + 1)
        $lines.Add((New-ResultLine -Label $T.LabelActivity -Value $shortName -Style Strong))
        $lines.Add((New-ResultLine -Label $T.LabelClass -Value $activity.ClassName -Style Code))
        $lines.Add((New-ResultLine -Label $T.LabelPackage -Value $activity.Package -Style Code))
        Write-Result -Title $T.Activity -Lines $lines.ToArray() -Success $true -Summary ($T.ActivitySummary -f $shortName)
    }

    function Wait-Ui {
        param([int]$Milliseconds)

        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        while ($watch.ElapsedMilliseconds -lt $Milliseconds -and -not $state.Closing) {
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 20
        }
    }

    function Get-PhoneScreen {
        param($Device)

        # exec-out passes the PNG bytes through unchanged; "shell" would alter line endings in them.
        $result = Invoke-Adb -Arguments @('-s', $Device.Serial, 'exec-out', 'screencap -p') -TimeoutSeconds 30
        $bytes = [byte[]]$result.Bytes
        $isPng = $bytes.Length -gt 8 -and $bytes[0] -eq 0x89 -and $bytes[1] -eq 0x50 -and $bytes[2] -eq 0x4E -and $bytes[3] -eq 0x47
        if ($result.TimedOut -or -not $isPng) {
            $message = if ($result.TimedOut) { $T.TimedOut -f $result.TimeoutSeconds } else { $T.ScreenshotFailed }
            if (-not $result.TimedOut -and -not (Test-AdbFailed -Result $result)) {
                # The phone answered but gave no picture: usually a window on screen forbids capture.
                $windows = Invoke-Adb -Arguments @('-s', $Device.Serial, 'shell', "dumpsys window windows | grep -E '^  Window #|fl=|isOnScreen='") -TimeoutSeconds 20
                $secure = @(Find-SecureWindows -Text $windows.Output)
                if ($secure -contains 'InputMethod') {
                    $message = $T.ScreenshotSecureKeyboard
                }
                elseif ($secure.Count -gt 0) {
                    $message = $T.ScreenshotSecureWindow -f ($secure -join ', ')
                }
            }
            return [pscustomobject]@{ Bitmap = $null; Bytes = $bytes; Error = $message; Detail = (Get-AdbErrorDetail -Result $result) }
        }
        $stream = New-Object System.IO.MemoryStream(, $bytes)
        try {
            $decoded = [System.Drawing.Image]::FromStream($stream)
            try {
                # A copy that no longer depends on the stream.
                $bitmap = New-Object System.Drawing.Bitmap($decoded)
            }
            finally {
                $decoded.Dispose()
            }
        }
        finally {
            $stream.Dispose()
        }
        return [pscustomobject]@{ Bitmap = $bitmap; Bytes = $bytes; Error = $null; Detail = '' }
    }

    function Copy-ImageToClipboard {
        param([System.Drawing.Image]$Image)

        try {
            [System.Windows.Forms.Clipboard]::SetImage($Image)
            return $null
        }
        catch {
            # Fails, for example, while the computer is locked or another program holds the clipboard.
            return $_.Exception.GetBaseException().Message
        }
    }

    function Save-Screenshot {
        # A file only when that was chosen (the gear on the tile). Path is empty without one; Error says why there is none
        # although it was wanted.
        param([string]$Prefix, [byte[]]$Bytes)

        $saved = [pscustomobject]@{ Name = $Prefix + (Get-Date -Format 'yyyyMMdd_HHmmss') + '.png'; Path = ''; Error = '' }
        if ($settings.ScreenshotSave) {
            try {
                $folder = Get-ScreenshotFolder -Settings $settings
                [void][IO.Directory]::CreateDirectory($folder)
                $file = Join-Path $folder $saved.Name
                [IO.File]::WriteAllBytes($file, $Bytes)
                $saved.Path = $file
            }
            catch {
                $saved.Error = $T.SaveFailed -f $_.Exception.GetBaseException().Message
            }
        }
        return $saved
    }

    function New-SavedLine {
        param($Saved)

        if ($Saved.Path) { return New-ResultLine -Label $T.LabelFile -Value $Saved.Path -Style Code }
        if ($Saved.Error) { return New-ResultLine -Label $T.LabelFile -Value $Saved.Error -Style Error }
        return New-ResultLine -Label $T.LabelFile -Value $T.ScreenshotNoFile -Style Muted
    }

    function New-ScreenshotSettings {
        # Whether screenshots are kept as files, and where. Nothing changes until it is saved.
        $dialog = New-Object System.Windows.Forms.Form
        $dialog.Text = $T.ScreenshotSettings
        $dialog.Font = $fonts.Body
        $dialog.BackColor = $theme.Page
        $dialog.ForeColor = $theme.Text
        $dialog.Icon = $form.Icon
        $dialog.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedDialog
        $dialog.MinimizeBox = $false
        $dialog.MaximizeBox = $false
        $dialog.ShowInTaskbar = $false
        $dialog.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterParent
        $dialog.ClientSize = New-Object System.Drawing.Size(520, 230)

        $keep = New-Object System.Windows.Forms.CheckBox
        $keep.Text = $T.ScreenshotKeep
        $keep.Cursor = [System.Windows.Forms.Cursors]::Hand
        $keep.SetBounds(18, 16, 484, 24)
        $note = New-Object System.Windows.Forms.Label
        $note.Text = $T.ScreenshotKeepNote
        $note.ForeColor = $theme.Muted
        $note.SetBounds(18, 44, 484, 40)
        $folderLabel = New-FieldLabel -Text $T.ScreenshotFolder
        $folderLabel.SetBounds(18, 94, 56, 32)
        $field = New-InputField
        $field.Frame.SetBounds(74, 94, 256, 32)
        $browse = New-SmallButton -Text $T.Browse
        $browse.SetBounds(340, 94, 76, 32)
        $desktop = New-SmallButton -Text $T.ScreenshotDesktop
        $desktop.SetBounds(426, 94, 76, 32)
        $problem = New-Object System.Windows.Forms.Label
        $problem.ForeColor = $theme.Error
        $problem.UseMnemonic = $false
        $problem.SetBounds(74, 132, 428, 40)
        $save = New-PrimaryButton -Text $T.RemoteSave
        $save.SetBounds(296, 180, 100, 32)
        $cancel = New-SmallButton -Text $T.AccountCancel
        $cancel.SetBounds(406, 180, 96, 32)
        $cancel.DialogResult = [System.Windows.Forms.DialogResult]::Cancel
        $dialog.Controls.AddRange([System.Windows.Forms.Control[]]@($keep, $note, $folderLabel, $field.Frame, $browse, $desktop, $problem, $save, $cancel))
        $dialog.AcceptButton = $save
        $dialog.CancelButton = $cancel

        $editor = [pscustomobject]@{ Form = $dialog; Keep = $keep; Folder = $field.Box; Browse = $browse; Desktop = $desktop; Problem = $problem; Save = $save }
        foreach ($control in $keep, $field.Box, $browse, $desktop, $save) { $control.Tag = $editor }
        $keep.Add_CheckedChanged({ param($sender, $eventArgs) Update-ScreenshotSettings -Editor $sender.Tag })
        $field.Box.Add_TextChanged({ param($sender, $eventArgs) $sender.Tag.Problem.Text = '' })
        $desktop.Add_Click({ param($sender, $eventArgs) $sender.Tag.Folder.Text = [Environment]::GetFolderPath('Desktop') })
        $browse.Add_Click({
            param($sender, $eventArgs)
            $editor = $sender.Tag
            $picker = New-Object System.Windows.Forms.FolderBrowserDialog
            try {
                $picker.Description = $T.ScreenshotPick
                if (Test-Path -LiteralPath $editor.Folder.Text -PathType Container -ErrorAction SilentlyContinue) { $picker.SelectedPath = $editor.Folder.Text }
                if ($picker.ShowDialog($editor.Form) -eq [System.Windows.Forms.DialogResult]::OK) { $editor.Folder.Text = $picker.SelectedPath }
            }
            finally { $picker.Dispose() }
        })
        $save.Add_Click({
            param($sender, $eventArgs)
            if (Save-ScreenshotSettings -Editor $sender.Tag) { $sender.Tag.Form.DialogResult = [System.Windows.Forms.DialogResult]::OK }
        })
        $field.Box.Text = Get-ScreenshotFolder -Settings $settings
        $keep.Checked = $settings.ScreenshotSave
        Update-ScreenshotSettings -Editor $editor
        $dialog.ActiveControl = $keep
        return $editor
    }

    function Update-ScreenshotSettings {
        # The folder only counts while files are kept.
        param($Editor)

        foreach ($control in $Editor.Folder, $Editor.Browse, $Editor.Desktop) { $control.Enabled = $Editor.Keep.Checked }
        $Editor.Problem.Text = ''
    }

    function Save-ScreenshotSettings {
        # True when it could be saved. A folder that is not there yet is made.
        param($Editor)

        $folder = $Editor.Folder.Text.Trim().Trim('"')
        if ($Editor.Keep.Checked) {
            try {
                if ($folder -notmatch '^([A-Za-z]:\\|\\\\[^\\]+\\[^\\]+)') { throw $T.ScreenshotFullPath }
                [void][IO.Directory]::CreateDirectory($folder)
            }
            catch {
                $Editor.Problem.Text = $T.ScreenshotBadFolder -f $_.Exception.GetBaseException().Message
                return $false
            }
            # The desktop is not written down as a path, so it is still found after it has moved.
            $settings.ScreenshotFolder = if ($folder.TrimEnd('\') -eq [Environment]::GetFolderPath('Desktop')) { '' } else { $folder }
        }
        $settings.ScreenshotSave = $Editor.Keep.Checked
        try { Save-DevToolsSettings -Path $settingsPath -Settings $settings }
        catch {
            $Editor.Problem.Text = $T.SaveFailed -f $_.Exception.GetBaseException().Message
            return $false
        }
        return $true
    }

    function Open-ScreenshotSettings {
        $editor = New-ScreenshotSettings
        try { [void]$editor.Form.ShowDialog($form) }
        finally { $editor.Form.Dispose() }
    }

    function Invoke-PhoneScreenshot {
        $device = Get-UsableDevice -Title $T.Screenshot
        if ($null -eq $device) {
            return
        }
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.LabelPhone -Value (Get-DeviceLabel -Device $device)))
        $screen = Get-PhoneScreen -Device $device
        if ($null -eq $screen.Bitmap) {
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $screen.Error -Style Error))
            if ($screen.Detail) { $lines.Add((New-ResultLine -Label $T.LabelRaw -Value $screen.Detail -Style Muted)) }
            Write-Result -Title $T.Screenshot -Lines $lines.ToArray() -Success $false -Summary $screen.Error
            return
        }
        try {
            $saved = Save-Screenshot -Prefix 'phone_screenshot_' -Bytes $screen.Bytes
            $lines.Add((New-SavedLine -Saved $saved))
            $lines.Add((New-ResultLine -Label $T.LabelSize -Value ('{0} x {1}' -f $screen.Bitmap.Width, $screen.Bitmap.Height)))
            $copyError = Copy-ImageToClipboard -Image $screen.Bitmap
        }
        finally {
            $screen.Bitmap.Dispose()
        }
        if ($copyError) {
            $message = $T.ClipboardFailed -f $copyError
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
        }
        else {
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.ScreenshotCopied -Style Strong))
        }
        $summary = if ($copyError) { $message } elseif ($saved.Error) { $saved.Error } elseif ($saved.Path) { $T.ScreenshotDone } else { $T.ScreenshotOnlyCopied }
        Write-Result -Title $T.Screenshot -Lines $lines.ToArray() -Success (-not $copyError -and -not $saved.Error) -Summary $summary
        Show-ScreenshotPreview -Saved $saved -Bytes $screen.Bytes
    }

    function Invoke-LongScreenshot {
        $device = Get-UsableDevice -Title $T.LongScreenshot
        if ($null -eq $device) {
            return
        }
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.LabelPhone -Value (Get-DeviceLabel -Device $device)))
        $frames = New-Object System.Collections.Generic.List[System.Drawing.Bitmap]
        $hashes = New-Object System.Collections.Generic.List[object]
        $offsets = New-Object System.Collections.Generic.List[int]
        $joins = New-Object System.Collections.Generic.List[int]
        $maxScreens = 12
        $state.Cancel = $false
        $stopButton.Visible = $true
        $clearButton.Visible = $false
        $stopNote = $T.LongReachedEnd
        try {
            $screen = Get-PhoneScreen -Device $device
            if ($null -eq $screen.Bitmap) {
                $lines.Add((New-ResultLine -Label $T.LabelResult -Value $screen.Error -Style Error))
                Write-Result -Title $T.LongScreenshot -Lines $lines.ToArray() -Success $false -Summary $screen.Error
                return
            }
            $frames.Add($screen.Bitmap)
            $hashes.Add((Get-ImageRowHashes -Bitmap $screen.Bitmap))
            $offsets.Add(0)
            $joins.Add(0)
            $width = $screen.Bitmap.Width
            $height = $screen.Bitmap.Height
            # A slow swipe over 40% of the screen: little fling, and always enough overlap to line screens up.
            $x = [int]($width / 2)
            $from = [int]($height * 0.72)
            $to = [int]($height * 0.32)

            while ($true) {
                if ($frames.Count -ge $maxScreens) { $stopNote = $T.LongReachedLimit -f $maxScreens; break }
                if ($state.Cancel -or $state.Closing) { $stopNote = $T.LongCancelled; break }
                Set-Status -Text ($T.LongProgress -f ($frames.Count + 1))
                $swipe = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', "input swipe $x $from $x $to 700") -TimeoutSeconds 20
                if (Test-AdbFailed -Result $swipe) { $stopNote = Get-AdbFailureText -Result $swipe; break }
                # Let the page settle and the scroll bar fade before taking the next screen. Samsung keeps the
                # scroll bar for about 2.2 seconds after a swipe; taken earlier, it would show up in the long image.
                Wait-Ui -Milliseconds 2500
                $next = Get-PhoneScreen -Device $device
                if ($null -eq $next.Bitmap) { $stopNote = $next.Error; break }
                $nextHashes = Get-ImageRowHashes -Bitmap $next.Bitmap
                $previousHashes = $hashes[$hashes.Count - 1]
                $bottom = $height - (Get-StaticBottomRows -RowHashes @($previousHashes, $nextHashes))
                $offset = Find-ScrollOffset -Previous $previousHashes -Next $nextHashes -ContentBottom $bottom
                if ($offset -le 0) {
                    # The page did not move any more: its end is reached.
                    $next.Bitmap.Dispose()
                    break
                }
                $frames.Add($next.Bitmap)
                $hashes.Add($nextHashes)
                $offsets.Add($offset)
                $joins.Add((Get-JoinRow -Previous $previousHashes -Next $nextHashes -Offset $offset -ContentBottom $bottom))
            }

            Set-Status -Text $T.LongJoining
            $image = Join-ScrollFrames -Frames $frames.ToArray() -Offsets $offsets.ToArray() -JoinRows $joins.ToArray()
            try {
                $stream = New-Object System.IO.MemoryStream
                $image.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
                $bytes = $stream.ToArray()
                $stream.Dispose()
                $saved = Save-Screenshot -Prefix 'phone_long_screenshot_' -Bytes $bytes
                $copyError = Copy-ImageToClipboard -Image $image
                $lines.Add((New-SavedLine -Saved $saved))
                $lines.Add((New-ResultLine -Label $T.LabelSize -Value ($T.LongSize -f $image.Width, $image.Height, $frames.Count)))
                $lines.Add((New-ResultLine -Label $T.LabelNote -Value $(if ($frames.Count -eq 1) { $T.LongNoScroll } else { $stopNote }) -Style Muted))
            }
            finally {
                $image.Dispose()
            }
            if ($copyError) {
                $message = $T.ClipboardFailed -f $copyError
                $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
            }
            else {
                $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.ScreenshotCopied -Style Strong))
            }
            $summary = if ($copyError) { $message } elseif ($saved.Error) { $saved.Error } elseif ($saved.Path) { $T.LongDone -f $frames.Count } else { $T.LongOnlyCopied -f $frames.Count }
            Write-Result -Title $T.LongScreenshot -Lines $lines.ToArray() -Success (-not $copyError -and -not $saved.Error) -Summary $summary
            Show-ScreenshotPreview -Saved $saved -Bytes $bytes
        }
        finally {
            foreach ($frame in $frames) { $frame.Dispose() }
            if (-not $form.IsDisposed) {
                $stopButton.Visible = $false
                $clearButton.Visible = $true
            }
        }
    }

    # ---------------- Screenshot preview ----------------

    function New-PrimaryButton {
        param([string]$Text)

        $button = New-SmallButton -Text $Text
        $button.BackColor = $theme.Accent
        $button.ForeColor = [System.Drawing.Color]::White
        $button.FlatAppearance.BorderSize = 0
        $button.FlatAppearance.MouseOverBackColor = $theme.AccentDark
        $button.FlatAppearance.MouseDownBackColor = $theme.AccentDark
        # Disabled, the button turns pale instead of showing grey text on the full blue.
        $button.Add_EnabledChanged({
            param($sender, $eventArgs)
            $sender.BackColor = if ($sender.Enabled) { $theme.Accent } else { $theme.AccentBorder }
        })
        return $button
    }

    function New-ScreenshotPreview {
        $previewForm = New-Object System.Windows.Forms.Form
        $previewForm.Font = $fonts.Body
        $previewForm.BackColor = $theme.Page
        $previewForm.ForeColor = $theme.Text
        $previewForm.MinimumSize = New-Object System.Drawing.Size(450, 360)
        $previewForm.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $previewForm.Icon = $form.Icon

        $copyButton = New-PrimaryButton -Text $T.CopyImage
        $refreshButton = New-SmallButton -Text $T.RefreshScreen
        # In the place of the two for the file while there is none.
        $keepButton = New-SmallButton -Text $T.KeepImage
        $openButton = New-SmallButton -Text $T.OpenImage
        $folderButton = New-SmallButton -Text $T.OpenFolder
        $info = New-Object System.Windows.Forms.Label
        $info.ForeColor = $theme.Muted
        $info.TextAlign = [System.Drawing.ContentAlignment]::MiddleRight
        $info.AutoEllipsis = $true

        $frame = New-Object System.Windows.Forms.Panel
        $frame.BackColor = $theme.Border
        $frame.Padding = New-Object System.Windows.Forms.Padding(1)
        $scroller = New-Object System.Windows.Forms.Panel
        $scroller.BackColor = [System.Drawing.Color]::FromArgb(232, 236, 242)
        $scroller.AutoScroll = $true
        $scroller.Dock = [System.Windows.Forms.DockStyle]::Fill
        $picture = New-Object System.Windows.Forms.PictureBox
        $picture.SizeMode = [System.Windows.Forms.PictureBoxSizeMode]::Zoom
        $picture.BackColor = [System.Drawing.Color]::White
        $scroller.Controls.Add($picture)
        $frame.Controls.Add($scroller)

        $previewStatus = New-Object System.Windows.Forms.Label
        $previewStatus.ForeColor = $theme.Muted
        $previewStatus.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $previewStatus.AutoEllipsis = $true

        $previewForm.Controls.AddRange([System.Windows.Forms.Control[]]@($copyButton, $refreshButton, $keepButton, $openButton, $folderButton, $info, $frame, $previewStatus))
        $preview = [pscustomobject]@{
            Form = $previewForm
            Copy = $copyButton
            RefreshButton = $refreshButton
            Keep = $keepButton
            Open = $openButton
            Folder = $folderButton
            Info = $info
            Frame = $frame
            Scroller = $scroller
            Picture = $picture
            Status = $previewStatus
            Image = $null
            # The picture as the phone gave it, its proposed file name, and its file when there is one.
            Bytes = $null
            Name = ''
            Path = ''
        }

        # The copy button copies the picture again at any time, for example after something else was copied.
        $copyButton.Add_Click({
            $preview = $state.Preview
            if ($null -eq $preview -or $null -eq $preview.Image) { return }
            $copyError = Copy-ImageToClipboard -Image $preview.Image
            if ($copyError) {
                $preview.Status.ForeColor = $theme.Error
                $preview.Status.Text = $T.ClipboardFailed -f $copyError
            }
            else {
                $preview.Status.ForeColor = $theme.Accent
                $preview.Status.Text = $T.ScreenshotCopied
            }
        })
        # A new screenshot of what the phone shows now, the same as the tool's screenshot button (copied, and saved when
        # that was chosen), shown here in place of the old one.
        $refreshButton.Add_Click({
            $preview = $state.Preview
            if ($null -eq $preview -or $state.Busy) { return }
            # The picture object, not the path: two screenshots in the same second share a file name.
            $before = $preview.Image
            $preview.RefreshButton.Enabled = $false
            $preview.Form.UseWaitCursor = $true
            $preview.Status.ForeColor = $theme.Muted
            $preview.Status.Text = $T.RefreshingScreen
            $preview.Status.Refresh()
            try {
                Invoke-DevAction -Title $T.Screenshot -Body { Invoke-PhoneScreenshot }
            }
            finally {
                $preview = $state.Preview
                if ($null -ne $preview -and -not $preview.Form.IsDisposed) {
                    $preview.RefreshButton.Enabled = $true
                    $preview.Form.UseWaitCursor = $false
                    if ([object]::ReferenceEquals($preview.Image, $before)) {
                        # No new picture: say why here, not only in the tool window.
                        $preview.Status.ForeColor = $theme.Error
                        $preview.Status.Text = $T.RefreshFailed -f $state.LastSummary
                    }
                }
            }
        })
        $keepButton.Add_Click({
            $preview = $state.Preview
            if ($null -eq $preview -or $null -eq $preview.Bytes) { return }
            $dialog = New-Object System.Windows.Forms.SaveFileDialog
            try {
                $dialog.Title = $T.KeepImage
                $dialog.FileName = $preview.Name
                $dialog.DefaultExt = 'png'
                $dialog.Filter = $T.PngFiles + '|*.png'
                $dialog.InitialDirectory = Get-ScreenshotFolder -Settings $settings
                if ($dialog.ShowDialog($preview.Form) -eq [System.Windows.Forms.DialogResult]::OK) { Save-PreviewImage -Path $dialog.FileName }
            }
            finally { $dialog.Dispose() }
        })
        $openButton.Add_Click({
            if ($null -ne $state.Preview -and (Test-Path -LiteralPath $state.Preview.Path)) {
                Start-Process -FilePath $state.Preview.Path
            }
        })
        $folderButton.Add_Click({
            if ($null -ne $state.Preview -and (Test-Path -LiteralPath $state.Preview.Path)) {
                Start-Process -FilePath (Join-Path $env:WINDIR 'explorer.exe') -ArgumentList ('/select,"' + $state.Preview.Path + '"')
            }
        })
        $scroller.Add_MouseEnter({ $state.Preview.Scroller.Focus() })
        $picture.Add_MouseEnter({ $state.Preview.Scroller.Focus() })
        $previewForm.Add_Resize({ Update-PreviewLayout })
        $previewForm.Add_FormClosed({
            if ($null -ne $state.Preview.Image) {
                $state.Preview.Picture.Image = $null
                $state.Preview.Image.Dispose()
            }
            $state.Preview = $null
        })
        return $preview
    }

    function Save-PreviewImage {
        param([string]$Path)

        $preview = $state.Preview
        try {
            [IO.File]::WriteAllBytes($Path, $preview.Bytes)
            Set-PreviewFile -Path $Path
            $preview.Status.ForeColor = $theme.Accent
            $preview.Status.Text = $T.Saved -f $Path
        }
        catch {
            $preview.Status.ForeColor = $theme.Error
            $preview.Status.Text = $T.SaveFailed -f $_.Exception.GetBaseException().Message
        }
    }

    function Set-PreviewFile {
        # The file of the picture shown, or none: then the picture can still be saved.
        param([string]$Path)

        $preview = $state.Preview
        $preview.Path = $Path
        $preview.Form.Text = if ($Path) { $T.PreviewTitle -f (Split-Path -Leaf $Path) } else { $T.PreviewNoFile }
        $preview.Keep.Visible = -not $Path
        $preview.Open.Visible = $preview.Folder.Visible = [bool]$Path
    }

    function Update-PreviewLayout {
        $preview = $state.Preview
        if ($null -eq $preview) { return }
        $width = $preview.Form.ClientSize.Width
        $height = $preview.Form.ClientSize.Height
        $pad = 14
        $preview.Copy.SetBounds($pad, 12, 104, 32)
        $preview.RefreshButton.SetBounds($pad + 110, 12, 92, 32)
        $preview.Keep.SetBounds($pad + 208, 12, 86, 32)
        $preview.Open.SetBounds($pad + 208, 12, 86, 32)
        $preview.Folder.SetBounds($pad + 300, 12, 104, 32)
        $preview.Frame.SetBounds($pad, 54, $width - 2 * $pad, [Math]::Max(60, $height - 54 - 38))
        # Bottom line: what just happened on the left, picture size and file size on the right.
        $infoWidth = 170
        $preview.Status.SetBounds($pad, $height - 32, [Math]::Max(10, $width - 2 * $pad - $infoWidth), 26)
        $preview.Info.SetBounds($width - $pad - $infoWidth, $height - 32, $infoWidth, 26)
        if ($null -ne $preview.Image) {
            # Fit the width; a long screenshot then scrolls vertically.
            $room = $preview.Scroller.ClientSize.Width - 20
            if ($preview.Image.Height * $room / $preview.Image.Width -gt $preview.Scroller.ClientSize.Height) {
                $room = $preview.Scroller.Width - [System.Windows.Forms.SystemInformation]::VerticalScrollBarWidth - 22
            }
            $pictureWidth = [Math]::Max(40, $room)
            $pictureHeight = [int]($preview.Image.Height * $pictureWidth / $preview.Image.Width)
            $preview.Picture.SetBounds(10 + $preview.Scroller.AutoScrollPosition.X, 10 + $preview.Scroller.AutoScrollPosition.Y, $pictureWidth, $pictureHeight)
        }
    }

    function Show-ScreenshotPreview {
        param($Saved, [byte[]]$Bytes)

        if ($null -eq $state.Preview) {
            $state.Preview = New-ScreenshotPreview
        }
        $preview = $state.Preview
        if ($null -ne $preview.Image) {
            $preview.Picture.Image = $null
            $preview.Image.Dispose()
            $preview.Image = $null
        }
        $stream = New-Object System.IO.MemoryStream(, $Bytes)
        try {
            $decoded = [System.Drawing.Image]::FromStream($stream)
            try { $preview.Image = New-Object System.Drawing.Bitmap($decoded) } finally { $decoded.Dispose() }
        }
        finally {
            $stream.Dispose()
        }
        $preview.Bytes = $Bytes
        $preview.Name = $Saved.Name
        Set-PreviewFile -Path $Saved.Path
        $preview.Picture.Image = $preview.Image
        $preview.Info.Text = '{0} x {1}  {2}  {3}' -f $preview.Image.Width, $preview.Image.Height, [char]0x00B7, (Format-ByteSize -Bytes $Bytes.Length)
        $preview.Status.ForeColor = if ($Saved.Error) { $theme.Error } else { $theme.Accent }
        $preview.Status.Text = if ($Saved.Error) { $Saved.Error } else { $T.ScreenshotCopied }
        if (-not $preview.Form.Visible) {
            # Beside the tool window, about as tall as the screen allows.
            $area = [System.Windows.Forms.Screen]::FromControl($form).WorkingArea
            $preview.Form.Size = New-Object System.Drawing.Size(480, [Math]::Min(900, $area.Height - 40))
            $left = if ($form.Left - 492 -ge $area.Left) { $form.Left - 492 } else { [Math]::Min($form.Right + 12, $area.Right - 480) }
            $top = [Math]::Max($area.Top, [Math]::Min($form.Top, $area.Bottom - $preview.Form.Height))
            $preview.Form.Location = New-Object System.Drawing.Point($left, $top)
            $preview.Form.Show()
        }
        $preview.Scroller.AutoScrollPosition = [System.Drawing.Point]::Empty
        Update-PreviewLayout
        if ($preview.Form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) {
            $preview.Form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        }
        $preview.Form.Activate()
    }

    function Wait-GradleEnd {
        param([object[]]$Targets = @(), [double]$Seconds)

        # The processes still there after at most this long. An ID taken over by a newer process does not count.
        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            $left = @($Targets | Where-Object { Test-GradleTarget -Target $_ })
            if ($left.Count -eq 0 -or $watch.Elapsed.TotalSeconds -ge $Seconds) { return $left }
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 100
        }
    }

    function Test-GradleTarget {
        param($Target)

        if ($null -eq (Get-Process -Id $Target.ProcessId -ErrorAction SilentlyContinue)) { return $false }
        if ($null -eq $Target.Created) { return $true }
        $now = Get-CimInstance Win32_Process -Filter ('ProcessId=' + $Target.ProcessId) -Property ProcessId, CreationDate -ErrorAction SilentlyContinue
        return ($null -ne $now -and $now.CreationDate -eq $Target.Created)
    }

    function Stop-GradleByItself {
        param([object[]]$Daemons = @())

        # "gradle --stop" of the daemon's own version: the daemon ends itself, whoever started it.
        foreach ($group in @($Daemons | Where-Object { $_.GradleHome -and $_.Version } | Group-Object { $_.GradleHome + '|' + $_.Version })) {
            $daemon = $group.Group[0]
            $launcher = Find-GradleLauncher -GradleHome $daemon.GradleHome -Version $daemon.Version
            if (-not $launcher) { continue }
            Set-Status -Text ($T.GradleAsking -f $daemon.Version)
            $javaBefore = $env:JAVA_HOME
            try {
                $java = Find-JavaHome
                $env:JAVA_HOME = if ($java) { $java } else { $null }
                $result = Invoke-Adb -FileName $launcher -Arguments @('-g', $daemon.GradleHome, '--stop') -TimeoutSeconds 40
                if (-not $result.TimedOut -and $result.ExitCode -eq 0) { [void](Wait-GradleEnd -Targets $group.Group -Seconds 10) }
            }
            catch { }
            finally { $env:JAVA_HOME = $javaBefore }
        }
    }

    function Move-OverToolWindow {
        param([System.Windows.Forms.Form]$Child)

        # Centred over the tool window, or over the place it has when it is not minimized, and kept on that screen.
        $place = if ($form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) { $form.RestoreBounds } else { $form.Bounds }
        $area = [System.Windows.Forms.Screen]::FromRectangle($place).WorkingArea
        $left = [Math]::Max($area.Left, [Math]::Min($place.Left + [int](($place.Width - $Child.Width) / 2), $area.Right - $Child.Width))
        $top = [Math]::Max($area.Top, [Math]::Min($place.Top + [int](($place.Height - $Child.Height) / 2), $area.Bottom - $Child.Height))
        $Child.Location = New-Object System.Drawing.Point($left, $top)
    }

    function Invoke-AsAdministrator {
        # A program from System32.
        param([string]$Program, [string[]]$Arguments)

        # Windows asks for permission; false when it was not given.
        try {
            $process = Start-Process -FilePath (Join-Path $env:WINDIR ('System32\' + $Program)) -ArgumentList $Arguments -Verb RunAs -WindowStyle Hidden -PassThru
        }
        catch { return $false }
        try {
            while (-not $process.HasExited) {
                [System.Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 50
            }
        }
        finally { $process.Dispose() }
        return $true
    }

    function Stop-GradleAsAdministrator {
        param([object[]]$Targets = @())

        Set-Status -Text $T.GradleAdmin
        return (Invoke-AsAdministrator -Program 'taskkill.exe' -Arguments (@('/F') + @($Targets | ForEach-Object { '/PID'; [string]$_.ProcessId })))
    }

    function New-MoreWindow {
        $moreForm = New-Object System.Windows.Forms.Form
        $moreForm.Text = $T.More
        $moreForm.Font = $fonts.Body
        $moreForm.BackColor = $theme.Page
        $moreForm.ForeColor = $theme.Text
        $moreForm.ClientSize = New-Object System.Drawing.Size(810, 750)
        $moreForm.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedSingle
        $moreForm.MaximizeBox = $false
        $moreForm.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $moreForm.Icon = $form.Icon
        $powerTile = New-ActionTile -Glyph $glyphs.Power -Title $T.FastStartup -On $false -Action { Invoke-DevAction -Title $T.FastStartup -Body { Switch-FastStartup } }
        # Three in a row, one for each page of the phone window; the switch takes the two places left in the last row.
        $phoneTiles = @()
        foreach ($entry in $T.PhoneTools) {
            $glyph = [string][char][Convert]::ToInt32($entry.Glyph, 16)
            $tile = New-ActionTile -Glyph $glyph -Title $entry.Title -Hint $entry.Hint -Action { Open-PhonePage -Page $sender.Tag.Page }
            $tile.Tag | Add-Member -NotePropertyName Page -NotePropertyValue $entry.Page
            $place = $phoneTiles.Count
            $tile.SetBounds(18 + 262 * ($place % 3), 18 + 74 * [Math]::Floor($place / 3), 250, 64)
            $phoneTiles += $tile
        }
        $powerTile.SetBounds(280, 314, 512, 64)
        # Under them what is done on this computer's own screen, three in a row as well.
        $screenCaption = New-Caption -Text $T.ScreenCaption
        $screenCaption.SetBounds(18, 390, 774, 20)
        $screenTips = New-Object System.Windows.Forms.ToolTip
        $screenTiles = @()
        foreach ($entry in $T.ScreenTools) {
            $glyph = [string][char][Convert]::ToInt32($entry.Glyph, 16)
            $tile = New-ActionTile -Glyph $glyph -Title $entry.Title -Hint $entry.Hint -Action { Open-ScreenTool -Tile $sender }
            $tile.Tag | Add-Member -NotePropertyName Tool -NotePropertyValue $entry.Tool
            $screenTips.SetToolTip($tile, $entry.Tip)
            $place = $screenTiles.Count
            # The last one takes the rest of its row.
            $cells = if ($place -eq $T.ScreenTools.Count - 1) { 3 - $place % 3 } else { 1 }
            $tile.SetBounds(18 + 262 * ($place % 3), 418 + 74 * [Math]::Floor($place / 3), 262 * $cells - 12, 64)
            $screenTiles += $tile
        }
        $numberTile = New-ActionTile -Glyph $glyphs.Calculator -Title $T.Number -Hint $T.NumberHint -Action { Open-NumberWindow }
        $numberTile.SetBounds(18, 566, 774, 64)
        $result = New-FramedRichText
        $result.Frame.SetBounds(18, 642, 774, 90)
        $moreForm.Controls.AddRange([System.Windows.Forms.Control[]](@($phoneTiles) + @($powerTile, $screenCaption) + @($screenTiles) + @($numberTile, $result.Frame)))
        # It may have been changed elsewhere while another window was in front.
        $moreForm.Add_Activated({ if (-not $state.Busy) { Update-FastStartupTile } })
        $moreForm.Add_FormClosed({ $state.More = $null })
        return [pscustomobject]@{ Form = $moreForm; Power = $powerTile; Result = $result.Box }
    }

    # ---------------- The tool used last, on the small round button of the toolbar ----------------

    function Send-RecentTool {
        # Tells the toolbar which tool was used and which window of this program it has, if any. An empty name says that
        # a tool the toolbar asked for did not open.
        param([string]$Tool, [System.Windows.Forms.Form]$Window = $null)

        $state.Told = $true
        if ($null -eq $taskbarLook -or -not $env:DESKTOP_RUST_BAR) { return }
        [void][Codex.DevTools.ToolbarLink]::Tell($env:DESKTOP_RUST_BAR, $Tool, $Window)
    }

    function Open-RecentTool {
        # A tool the toolbar asks for. This window stays as it is, unless it has to say why the tool did not open.
        param([string]$Tool)

        $state.Told = $false
        # Phones may have been plugged in or out while this window was tucked away.
        $phones = { if ($state.Minimized) { Update-DeviceList } }
        switch ($Tool) {
            'NetLog' { Invoke-DevAction -Title $T.NetLog -Body { . $phones; Open-NetLog } }
            'AnalyzeBle' { Invoke-DevAction -Title $T.AnalyzeBle -Body { . $phones; Open-BleAnalyzer } }
            'CombinedLog' { Invoke-DevAction -Title $T.CombinedLog -Body { . $phones; Open-CombinedLog } }
            'AiRecords' { Invoke-DevAction -Title $T.AiRecords -Body { Open-AiRecords } }
            'FileSync' { Invoke-DevAction -Title $T.FileSync -Body { Open-FileSync } }
            'Number' { Invoke-DevAction -Title $T.Number -Body { Open-NumberWindow } }
        }
        if ($state.Told -or $form.IsDisposed) { return }
        Send-RecentTool -Tool ''
        $form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        $form.Activate()
    }

    function Open-PhonePage {
        # A page of the phone window (desktop-phone.exe), for the phone chosen here. An open window changes to it.
        param([string]$Page)

        $box = $state.More.Result
        $program = if ($env:DESKTOP_RUST_BIN) { Join-Path $env:DESKTOP_RUST_BIN 'desktop-phone.exe' } else { '' }
        if (-not $program -or -not (Test-Path -LiteralPath $program)) {
            Write-Result -Title $T.More -Lines @($T.PhoneProgramMissing) -Success $false -Summary $T.PhoneProgramMissing -Box $box
            return
        }
        $arguments = "--page $Page"
        if ($state.AdbPath) { $arguments += ' --adb "' + $state.AdbPath + '"' }
        $index = $phoneBox.SelectedIndex
        if ($index -ge 0 -and $index -lt @($state.Devices).Count) {
            $device = @($state.Devices)[$index]
            if ($device.State -eq 'device') { $arguments += ' --serial "' + $device.Serial + '"' }
        }
        try {
            Start-Process -FilePath $program -ArgumentList $arguments
            Send-RecentTool -Tool "Phone:$Page"
        }
        catch {
            $message = $T.PhoneProgramFailed -f $_.Exception.Message
            Write-Result -Title $T.More -Lines @($message) -Success $false -Summary $message -Box $box
        }
    }

    function Open-ScreenTool {
        # One job of desktop-screen.exe. It puts both windows of these tools out of the way while the screen is picked
        # from, brings them back when that is cancelled, and shows by itself what came of it.
        param($Tile)

        $title = $Tile.Tag.Title
        $box = $state.More.Result
        $program = if ($env:DESKTOP_RUST_BIN) { Join-Path $env:DESKTOP_RUST_BIN 'desktop-screen.exe' } else { '' }
        if (-not $program -or -not (Test-Path -LiteralPath $program)) {
            Write-Result -Title $title -Lines @($T.ScreenProgramMissing) -Success $false -Summary $T.ScreenProgramMissing -Box $box
            return
        }
        try {
            Start-Process -FilePath $program -ArgumentList ('{0} --tools {1},{2}' -f $Tile.Tag.Tool, $form.Handle, $state.More.Form.Handle)
            Send-RecentTool -Tool $Tile.Tag.Tool
        }
        catch {
            $message = $T.ScreenProgramFailed -f $_.Exception.Message
            Write-Result -Title $title -Lines @($message) -Success $false -Summary $message -Box $box
        }
    }

    function Open-MoreWindow {
        if ($null -eq $state.More) {
            $state.More = New-MoreWindow
            Update-FastStartupTile
        }
        $window = $state.More
        if (-not $window.Form.Visible) {
            Move-OverToolWindow -Child $window.Form
            $window.Form.Show()
            $window.Form.ActiveControl = $null
        }
        if ($window.Form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) {
            $window.Form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        }
        $window.Form.Activate()
    }

    # ---------------- Number converter ----------------

    $byteTablePaint = {
        # One row for each byte of the number, the lowest first: the byte, its value, its bits, its character.
        param($sender, $eventArgs)

        $graphics = $eventArgs.Graphics
        $graphics.Clear($theme.Page)
        if ($null -eq $sender.Tag) { return }
        $bytes = [byte[]]$sender.Tag
        $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $height = 26 + 23 * $bytes.Length
        $path = New-RoundedPath -X 0.5 -Y 0.5 -Width ($sender.Width - 1.5) -Height ($height - 0.5) -Radius 8
        $fill = New-Object System.Drawing.SolidBrush($theme.Card)
        $pen = New-Object System.Drawing.Pen($theme.Border)
        $lefts = @(14, 104, 178, 278)
        $line = [System.Windows.Forms.TextFormatFlags]'Left, VerticalCenter, NoPadding, NoPrefix'
        try {
            $graphics.FillPath($fill, $path)
            $graphics.DrawPath($pen, $path)
            for ($column = 0; $column -lt 4; $column++) {
                [System.Windows.Forms.TextRenderer]::DrawText($graphics, @($T.NumberColumns)[$column], $fonts.TileHint, [System.Drawing.Rectangle]::new($lefts[$column], 1, 90, 25), $theme.Muted, $line)
            }
            for ($i = 0; $i -lt $bytes.Length; $i++) {
                $top = 26 + 23 * $i
                $graphics.DrawLine($pen, 1, $top, $sender.Width - 2, $top)
                $value = $bytes[$i]
                $cells = @(
                    ($T.NumberByte -f ($i + 1), $value.ToString('X2')),
                    [string]$value,
                    [Convert]::ToString($value, 2).PadLeft(8, '0').Insert(4, ' '),
                    $(if ($value -gt 0x20 -and $value -lt 0x7F) { [string][char]$value } else { [string][char]0x2014 })
                )
                for ($column = 0; $column -lt 4; $column++) {
                    [System.Windows.Forms.TextRenderer]::DrawText($graphics, $cells[$column], $fonts.ResultCode, [System.Drawing.Rectangle]::new($lefts[$column], $top, 90, 23), $(if ($column) { $theme.Text } else { $theme.Muted }), $line)
                }
            }
        }
        finally {
            $pen.Dispose()
            $fill.Dispose()
            $path.Dispose()
        }
    }

    function New-ConverterField {
        # A label, a box to type in and a button that copies it, in one row of a page. Returns the box.
        param($Page, $Entry, [int]$Left, [int]$Top, [int]$LabelWidth, [int]$Width, [int]$Height, $Tips, [scriptblock]$Changed)

        $label = New-Object System.Windows.Forms.Label
        $label.Text = $Entry.Title
        $label.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $label.SetBounds($Left, $Top, $LabelWidth, 32)
        $field = New-InputField
        $box = $field.Box
        $box.AccessibleName = $Entry.Title
        $box.Tag = $Entry.Field
        if ($Entry.Field -ne 'Text') {
            $box.Font = $fonts.ResultCode
            $box.ImeMode = [System.Windows.Forms.ImeMode]::Disable
        }
        if ($Height -gt 32) {
            $box.Multiline = $true
            $box.Parent.Padding = New-Object System.Windows.Forms.Padding(5, 6, 6, 2)
        }
        if ($Height -gt 50) {
            $box.ScrollBars = [System.Windows.Forms.ScrollBars]::Vertical
            $box.Parent.Padding = New-Object System.Windows.Forms.Padding(5, 6, 1, 2)
            $box.MaxLength = 0
        }
        $field.Frame.SetBounds($Left + $LabelWidth, $Top, $Width, $Height)
        $box.Add_TextChanged($Changed)
        $box.Add_KeyDown({
            param($sender, $eventArgs)
            # Only a text has lines.
            if ($eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Enter -and $sender.Tag -ne 'Text') { $eventArgs.SuppressKeyPress = $true }
            elseif ($eventArgs.Control -and $eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::A) {
                $sender.SelectAll()
                $eventArgs.SuppressKeyPress = $true
            }
        })
        $copy = New-SmallButton -Text $T.NumberCopy
        $copy.AccessibleName = $T.NumberCopy + ' ' + $Entry.Title
        $copy.Tag = $box
        $copy.SetBounds($Left + $LabelWidth + $Width + 6, $Top, 62, 32)
        $copy.Add_Click({ param($sender, $eventArgs) Copy-NumberField -Button $sender })
        if ($null -ne $Entry.PSObject.Properties['Tip']) {
            $Tips.SetToolTip($label, $Entry.Tip)
            $Tips.SetToolTip($box, $Entry.Tip)
        }
        $Page.Controls.AddRange([System.Windows.Forms.Control[]]@($label, $field.Frame, $copy))
        return $box
    }

    function Set-ChosenButton {
        # Of a row of buttons, the one that is chosen is white on blue.
        param($Buttons, $Chosen)

        foreach ($button in $Buttons) {
            $on = $button.Tag -eq $Chosen
            $button.BackColor = if ($on) { $theme.Accent } else { $theme.Card }
            $button.ForeColor = if ($on) { [System.Drawing.Color]::White } else { $theme.Accent }
            $button.FlatAppearance.BorderColor = if ($on) { $theme.Accent } else { $theme.Border }
            $button.FlatAppearance.MouseOverBackColor = if ($on) { $theme.AccentDark } else { $theme.AccentSoft }
        }
    }

    function New-NumberWindow {
        # Two pages. A number on the left and its bytes in a message on the right; a text and its bytes.
        # Every field can be typed in, the others follow.
        $numberForm = New-Object System.Windows.Forms.Form
        $numberForm.Text = $T.Number
        $numberForm.Font = $fonts.Body
        $numberForm.BackColor = $theme.Page
        $numberForm.ForeColor = $theme.Text
        $numberForm.ClientSize = New-Object System.Drawing.Size(852, 488)
        $numberForm.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedSingle
        $numberForm.MaximizeBox = $false
        $numberForm.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $numberForm.Icon = $form.Icon
        $tips = New-Object System.Windows.Forms.ToolTip
        $pages = @{}
        $notes = @{}
        $pageButtons = @()
        foreach ($entry in $T.NumberPages) {
            $button = New-SmallButton -Text $entry.Title
            $button.Tag = $entry.Page
            $button.SetBounds(18 + 92 * $pageButtons.Count, 12, 90, 30)
            $button.Add_Click({ param($sender, $eventArgs) Show-NumberPage -Page $sender.Tag })
            $pageButtons += $button
            $page = New-Object System.Windows.Forms.Panel
            $page.SetBounds(0, 46, 852, 442)
            $page.Visible = $false
            $pages[$entry.Page] = $page
            $note = New-Object System.Windows.Forms.Label
            $note.UseMnemonic = $false
            $page.Controls.Add($note)
            $notes[$entry.Page] = $note
        }
        $numberForm.Controls.AddRange([System.Windows.Forms.Control[]](@($pageButtons) + @($pages.Values)))

        # The number.
        $page = $pages['Number']
        $caption = New-Caption -Text $T.NumberSide
        $caption.SetBounds(18, 8, 476, 20)
        $page.Controls.Add($caption)
        $caption = New-Caption -Text $T.NumberBytesSide
        $caption.SetBounds(512, 8, 322, 20)
        $page.Controls.Add($caption)
        $fields = @{}
        $top = 34
        foreach ($entry in $T.NumberFields) {
            $place = @{ Page = $page; Entry = $entry; Tips = $tips; Changed = { param($sender, $eventArgs) Read-NumberField -Field $sender.Tag } }
            # Eight bytes take two lines of 32 digits.
            $height = if ($entry.Field -in 'Binary', 'Sign', 'Ones', 'Twos') { 50 } else { 32 }
            if ($entry.Field -eq 'Little') { $top = 34 }
            $fields[$entry.Field] = if ($entry.Field -in 'Little', 'Big') { New-ConverterField @place -Left 512 -Top $top -LabelWidth 44 -Width 210 -Height $height }
                else { New-ConverterField @place -Left 18 -Top $top -LabelWidth 108 -Width 300 -Height $height }
            $top += $height + 8
        }
        $label = New-Object System.Windows.Forms.Label
        $label.Text = $T.NumberSize
        $label.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $label.SetBounds(512, 114, 44, 30)
        $page.Controls.Add($label)
        $sizes = @()
        foreach ($count in 1, 2, 4, 8) {
            $button = New-SmallButton -Text ($T.NumberSizeUnit -f $count)
            $button.Tag = $count
            $button.SetBounds(556 + 70 * $sizes.Count, 114, 68, 30)
            $button.Add_Click({ param($sender, $eventArgs) Set-NumberSize -Size $sender.Tag })
            $sizes += $button
            $page.Controls.Add($button)
        }
        $notes['Number'].SetBounds(512, 152, 322, 58)
        $table = New-Object System.Windows.Forms.Panel
        $table.SetBounds(512, 212, 322, 212)
        $doubleBuffered.SetValue($table, $true, $null)
        $table.Add_Paint($byteTablePaint)
        $page.Controls.Add($table)

        # The text.
        $page = $pages['Text']
        $label = New-Object System.Windows.Forms.Label
        $label.Text = $T.NumberEncoding
        $label.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $label.SetBounds(18, 8, 108, 30)
        $page.Controls.Add($label)
        $encodings = @()
        foreach ($name in 'UTF-8', 'GBK') {
            $button = New-SmallButton -Text $name
            $button.Tag = $name
            $button.SetBounds(126 + 86 * $encodings.Count, 8, 84, 30)
            $button.Add_Click({ param($sender, $eventArgs) Set-TextEncoding -Encoding $sender.Tag })
            $encodings += $button
            $page.Controls.Add($button)
        }
        $count = New-Object System.Windows.Forms.Label
        $count.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $count.ForeColor = $theme.Muted
        $count.SetBounds(312, 8, 522, 30)
        $page.Controls.Add($count)
        $textFields = @{}
        $top = 50
        foreach ($entry in $T.NumberTextFields) {
            $height = if ($entry.Field -eq 'Unicode') { 80 } else { 110 }
            $textFields[$entry.Field] = New-ConverterField -Page $page -Entry $entry -Left 18 -Top $top -LabelWidth 108 -Width 640 -Height $height -Tips $tips -Changed {
                param($sender, $eventArgs)
                Read-TextField -Field $sender.Tag
            }
            $top += $height + 8
        }
        $notes['Text'].SetBounds(18, 380, 816, 54)

        # "Copied" stands on a button for a moment.
        $timer = New-Object System.Windows.Forms.Timer
        $timer.Interval = 1200
        $timer.Add_Tick({ Clear-NumberCopied })
        $numberForm.Add_FormClosed({
            $state.Number.Timer.Dispose()
            $state.Number.Tips.Dispose()
            $state.Number = $null
        })
        return [pscustomobject]@{
            Form = $numberForm
            Page = ''
            Pages = $pages
            PageButtons = $pageButtons
            Notes = $notes
            Fields = $fields
            Sizes = $sizes
            Table = $table
            Tips = $tips
            Timer = $timer
            Copied = $null
            # The number as bytes, the lowest first; nothing while no field holds one.
            Bytes = $null
            # The bytes a number takes at least, as chosen, and those it takes now.
            Chosen = 2
            Size = 2
            # The field typed in last. It also says whether the highest bit is a sign when the size changes.
            Last = ''
            Updating = $false
            TextFields = $textFields
            Encodings = $encodings
            Encoding = 'UTF-8'
            TextLast = ''
            Count = $count
        }
    }

    function Open-NumberWindow {
        if ($null -eq $state.Number) {
            $state.Number = New-NumberWindow
            Show-NumberPage -Page 'Text'
            Set-ChosenButton -Buttons $state.Number.Encodings -Chosen $state.Number.Encoding
            Show-NumberPage -Page 'Number'
            Update-NumberWindow
        }
        $window = $state.Number
        if (-not $window.Form.Visible) {
            Move-OverToolWindow -Child $window.Form
            $window.Form.Show()
            $window.Form.ActiveControl = $window.Fields['Hex']
        }
        if ($window.Form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) {
            $window.Form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        }
        $window.Form.Activate()
        Send-RecentTool -Tool 'Number' -Window $window.Form
    }

    function Show-NumberPage {
        param([string]$Page)

        $window = $state.Number
        if ($window.Page -eq $Page) { return }
        $first = -not $window.Notes[$Page].Text
        $window.Page = $Page
        foreach ($name in $window.Pages.Keys) { $window.Pages[$name].Visible = $name -eq $Page }
        Set-ChosenButton -Buttons $window.PageButtons -Chosen $Page
        if ($first) { Set-NumberNote }
        $window.Form.ActiveControl = if ($Page -eq 'Text') { $window.TextFields['Text'] } else { $window.Fields['Hex'] }
    }

    function Set-NumberNote {
        # On the page in front: what is wrong, something to know about this number, or else how the page works.
        param([string]$Problem = '', [string]$Hint = '')

        $window = $state.Number
        $note = $window.Notes[$window.Page]
        $note.Text = if ($Problem) { $Problem } elseif ($Hint) { $Hint } else { $T.NumberNotes.($window.Page) }
        $note.ForeColor = if ($Problem) { $theme.Error } else { $theme.Muted }
    }

    function Set-ConverterTexts {
        # Fills the boxes of a page except the one being typed in.
        param($Boxes, $Texts, [string]$Except)

        $window = $state.Number
        $window.Updating = $true
        try {
            foreach ($name in $Boxes.Keys) {
                if ($name -ne $Except) { $Boxes[$name].Text = [string]$Texts[$name] }
            }
        }
        finally {
            $window.Updating = $false
        }
    }

    function Update-NumberWindow {
        # Writes the number into every field except the one being typed in.
        param([string]$Except = '')

        $window = $state.Number
        $texts = if ($null -ne $window.Bytes) { ConvertTo-NumberTexts -Bytes $window.Bytes } else { @{} }
        Set-ConverterTexts -Boxes $window.Fields -Texts $texts -Except $Except
        if ($null -ne $window.Bytes -and -not $texts['Sign']) { Set-NumberNote -Hint ($T.NumberNoCodes -f $texts['Signed'], $window.Size) }
        Set-ChosenButton -Buttons $window.Sizes -Chosen $window.Size
        $window.Table.Tag = $window.Bytes
        $window.Table.Invalidate()
    }

    function Read-NumberField {
        param([string]$Field)

        $window = $state.Number
        if ($null -eq $window -or $window.Updating) { return }
        # These say themselves how many bytes they are.
        $sized = 'Little', 'Big', 'Sign', 'Ones', 'Twos'
        if ($Field -notin $sized -and $window.Last -in $sized) {
            # A number typed after some bytes takes as many as they were, or 4 after 3 and 8 after 5.
            $window.Chosen = @(1, 2, 4, 8 | Where-Object { $_ -ge $window.Size })[0]
        }
        $window.Last = $Field
        $read = ConvertFrom-NumberText -Field $Field -Text $window.Fields[$Field].Text -Size $window.Chosen
        $window.Bytes = $read.Bytes
        $window.Size = if ($null -ne $read.Bytes) { $read.Count } else { $window.Chosen }
        Set-NumberNote -Problem $(if ($read.Problem) { $T.NumberProblems.($read.Problem) -f $read.Count } else { '' })
        Update-NumberWindow -Except $Field
    }

    function Set-NumberSize {
        param([int]$Size)

        $window = $state.Number
        if ($null -eq $window.Bytes) {
            $window.Chosen = $Size
            $window.Size = $Size
            if ($window.Last) { Read-NumberField -Field $window.Last } else { Update-NumberWindow }
            return
        }
        $resized = Resize-NumberBytes -Bytes $window.Bytes -Size $Size -Signed ($window.Last -in 'Signed', 'Sign', 'Ones', 'Twos')
        if ($null -eq $resized) {
            Set-NumberNote -Problem ($T.NumberNoFit -f $Size)
            return
        }
        $window.Bytes = $resized
        $window.Chosen = $Size
        $window.Size = $Size
        Set-NumberNote
        Update-NumberWindow
    }

    function Read-TextField {
        param([string]$Field)

        $window = $state.Number
        if ($null -eq $window -or $window.Updating) { return }
        $window.TextLast = $Field
        $read = ConvertFrom-TextField -Field $Field -Text $window.TextFields[$Field].Text -Encoding $window.Encoding
        Set-ConverterTexts -Boxes $window.TextFields -Texts (ConvertTo-TextFields -Text $read.Text -Bytes $read.Bytes) -Except $Field
        $window.Count.Text = if ($null -eq $read.Bytes -or -not $read.Bytes.Length) { '' }
            else {
                ($T.NumberTextCount -f (New-Object System.Globalization.StringInfo($read.Text)).LengthInTextElements, $read.Bytes.Length) +
                    $(if ($read.Padding) { $T.NumberTextPadding -f $read.Padding } else { '' })
            }
        Set-NumberNote -Problem $(if ($read.Problem) { $T.NumberProblems.($read.Problem) -f $window.Encoding, $read.Detail } else { '' })
    }

    function Set-TextEncoding {
        param([string]$Encoding)

        $window = $state.Number
        $window.Encoding = $Encoding
        Set-ChosenButton -Buttons $window.Encodings -Chosen $Encoding
        if ($window.TextLast) { Read-TextField -Field $window.TextLast }
    }

    function Copy-NumberField {
        param($Button)

        $text = $Button.Tag.Text
        if (-not $text) { return }
        try {
            # Another program may hold the clipboard for a moment.
            [System.Windows.Forms.Clipboard]::SetDataObject($text, $true, 5, 60)
        }
        catch {
            Set-NumberNote -Problem ($T.NumberCopyFailed -f $_.Exception.Message)
            return
        }
        Clear-NumberCopied
        $Button.Text = $T.NumberCopied
        $state.Number.Copied = $Button
        $state.Number.Timer.Start()
    }

    function Clear-NumberCopied {
        $window = $state.Number
        if ($null -eq $window) { return }
        $window.Timer.Stop()
        if ($null -ne $window.Copied) { $window.Copied.Text = $T.NumberCopy }
        $window.Copied = $null
    }

    function Update-FastStartupTile {
        param($Power = (Get-FastStartupState), [string]$Hint = '')

        if ($null -eq $state.More) { return }
        $powerTile = $state.More.Power
        $powerTile.Tag.On = $Power.Hibernation
        $powerTile.Tag.Hint = if ($Hint) { $Hint }
            elseif (-not $Power.Hibernation) { $T.FastStartupOff }
            elseif ($Power.FastStartup) { $T.FastStartupOn -f $Power.Drive, $Power.Size }
            else { $T.FastStartupAlone -f $Power.Drive, $Power.Size }
        $powerTile.Invalidate()
    }

    function Switch-FastStartup {
        # Fast startup is a kind of hibernation, so both go off and on together, and the hibernation file with them.
        $before = Get-FastStartupState
        $word = if ($before.Hibernation) { 'off' } else { 'on' }
        Update-FastStartupTile -Power $before -Hint $T.FastStartupAsking
        $allowed = Invoke-AsAdministrator -Program 'powercfg.exe' -Arguments @('/h', $word)
        $after = Get-FastStartupState
        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        while ($allowed -and $after.Hibernation -eq $before.Hibernation -and $watch.Elapsed.TotalSeconds -lt 5) {
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 100
            $after = Get-FastStartupState
        }
        Update-FastStartupTile -Power $after
        $box = if ($null -ne $state.More) { $state.More.Result } else { $output.Box }
        if ($after.Hibernation -eq $before.Hibernation) {
            if (-not $allowed) {
                Write-Result -Title $T.FastStartup -Lines @((New-ResultLine -Label $T.LabelResult -Value $T.FastStartupDeclined -Style Muted)) -Success $false -Summary $T.FastStartupDeclined -Word $T.Cancelled -Box $box
                return
            }
            $summary = $T.FastStartupFailed -f $word
            Write-Result -Title $T.FastStartup -Lines @((New-ResultLine -Label $T.LabelResult -Value $summary -Style Error)) -Success $false -Summary $summary -Box $box
            return
        }
        $lines = New-Object System.Collections.Generic.List[object]
        if ($after.Hibernation) {
            $summary = $(if ($after.FastStartup) { $T.FastStartupTurnedOn } else { $T.FastStartupHibernation }) -f $after.Drive, $after.Size
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Strong))
            if (-not $after.FastStartup) { $lines.Add((New-ResultLine -Label $T.LabelNote -Value $T.FastStartupStillOff)) }
        }
        else {
            $summary = $T.FastStartupTurnedOff -f $before.Drive, $before.Size
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Strong))
            $lines.Add((New-ResultLine -Label $T.LabelNote -Value $T.FastStartupOffNote))
            $lines.Add((New-ResultLine -Label $T.LabelNote -Value $T.FastStartupBattery))
        }
        Write-Result -Title $T.FastStartup -Lines $lines.ToArray() -Success $true -Summary $summary -Box $box
    }

    function Invoke-GradleStop {
        # All processes, for what the build processes started. A daemon started by an Android Studio that runs as
        # administrator shows no command line here; its log file in the Gradle user home names it.
        $processes = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine, CreationDate -ErrorAction SilentlyContinue)
        $daemonLogs = @(Get-GradleDaemonLogs -GradleHomes @(Get-GradleUserHomes))
        $targets = @(Select-GradleProcesses -Processes $processes -ExcludeIds @($PID) -DaemonLogs $daemonLogs)
        if ($targets.Count -eq 0) {
            Write-Result -Title $T.StopGradle -Lines @($T.GradleNone) -Success $true -Summary $T.GradleNone
            return
        }

        # Processes of an Android Studio that runs as administrator refuse to be ended from here (Refused).
        $refused = @()
        foreach ($target in $targets) {
            # The snapshot may be stale by the time Gradle classification finishes.
            if (-not (Test-GradleTarget -Target $target)) { continue }
            try { Stop-Process -Id $target.ProcessId -Force -ErrorAction Stop }
            catch { if ($null -ne (Get-Process -Id $target.ProcessId -ErrorAction SilentlyContinue)) { $refused += $target } }
        }
        $refusedIds = @($refused | ForEach-Object { $_.ProcessId })
        [void](Wait-GradleEnd -Targets @($targets | Where-Object { $refusedIds -notcontains $_.ProcessId }) -Seconds 4)
        # Their daemons are asked by Gradle itself to end, which needs no administrator; whatever is left after that
        # is ended with administrator rights, which Windows asks about.
        if ($refused.Count -gt 0) { Stop-GradleByItself -Daemons @($refused | Where-Object { $_.Kind -eq 'Daemon' }) }
        $remaining = @(Wait-GradleEnd -Targets $targets -Seconds 0)
        $declined = $false
        if ($remaining.Count -gt 0) {
            $declined = -not (Stop-GradleAsAdministrator -Targets $remaining)
            $remaining = @(Wait-GradleEnd -Targets $targets -Seconds $(if ($declined) { 0 } else { 4 }))
        }

        $kindNames = @{ Daemon = $T.GradleDaemon; Wrapper = $T.GradleWrapper; Worker = $T.GradleWorker; Gradle = $T.GradleOther; Kotlin = $T.GradleKotlin; Child = $T.GradleChild }
        $remainingIds = @($remaining | ForEach-Object { $_.ProcessId })
        $stopped = $targets.Count - $remaining.Count
        $lines = New-Object System.Collections.Generic.List[object]
        if ($remaining.Count -eq 0) {
            $summary = $T.GradleStopped -f $stopped
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Strong))
        }
        else {
            $summary = if ($declined) { $T.GradleDeclined -f $remaining.Count } else { ($T.GradleRemain -f $remaining.Count).TrimEnd(([char]0xFF1A), ':') }
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Error))
        }
        foreach ($target in $targets) {
            $name = $kindNames[$target.Kind]
            if ($target.Version) { $name += ' ' + $target.Version }
            if ($target.Kind -eq 'Child') { $name += ' ' + $target.Name }
            $kept = $remainingIds -contains $target.ProcessId
            $outcome = if ($kept) { $T.NotStopped } else { $T.Stopped }
            $lines.Add((New-ResultLine -Label ('PID ' + $target.ProcessId) -Value ($name + '   ' + $outcome) -Style $(if ($kept) { 'Error' } else { 'Plain' })))
        }
        Write-Result -Title $T.StopGradle -Lines $lines.ToArray() -Success ($remaining.Count -eq 0) -Summary $summary
    }

    function Invoke-BleExport {
        $device = Get-UsableDevice -Title $T.ExportBle
        if ($null -eq $device -or -not (Save-PathInputs -Title $T.ExportBle)) {
            return
        }
        $remote = Get-DevProjectValue -Settings $settings -Name 'RemoteLogPath'
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.LabelPhone -Value (Get-DeviceLabel -Device $device)))

        $check = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', "if [ -d '$remote' ]; then echo FOUND; fi") -TimeoutSeconds 20
        if (Test-AdbFailed -Result $check) {
            $message = Get-AdbFailureText -Result $check
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
            Write-Result -Title $T.ExportBle -Lines $lines.ToArray() -Success $false -Summary $message
            return
        }
        if ($check.Output -notmatch 'FOUND') {
            $message = $T.RemoteMissing -f $remote
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value ($message -replace "`r?`n", ' ') -Style Error))
            Write-Result -Title $T.ExportBle -Lines $lines.ToArray() -Success $false -Summary $message
            return
        }

        $target = Join-Path $settings.ExportPath (Get-DeviceFolderName -Model $device.Model -Serial $device.Serial)
        try {
            New-Item -ItemType Directory -Path $target -Force | Out-Null
        }
        catch {
            $message = $T.CannotCreate -f $target
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
            Write-Result -Title $T.ExportBle -Lines $lines.ToArray() -Success $false -Summary $message
            return
        }

        $leaf = $remote.Substring($remote.LastIndexOf('/') + 1)
        $destination = Join-Path $target $leaf
        $lines.Add((New-ResultLine -Label $T.LabelFrom -Value $remote -Style Code))
        $lines.Add((New-ResultLine -Label $T.LabelTo -Value $destination -Style Code))
        $result = Invoke-Adb -Arguments @('-s', $device.Serial, 'pull', $remote, $target) -TimeoutSeconds 900
        # adb's own summary line, e.g. "120 files pulled, 0 skipped. 32.5 MB/s (264470723 bytes in 7.769s)".
        foreach ($line in @((($result.Output + "`n" + $result.Error) -split "`r?`n") | Where-Object { $_.Trim() -and -not $_.StartsWith('*') } | Select-Object -Last 3)) {
            $text = $line.Trim()
            $colon = $text.IndexOf(': ')
            if ($colon -gt 0 -and $text.StartsWith('/')) { $text = $text.Substring($colon + 2) }
            $lines.Add((New-ResultLine -Label 'adb' -Value $text -Style Muted))
        }
        if ($result.TimedOut -or $result.ExitCode -ne 0) {
            $message = if ($result.TimedOut) { $T.TimedOut -f $result.TimeoutSeconds } else { $T.ExportFailed }
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
            Write-Result -Title $T.ExportBle -Lines $lines.ToArray() -Success $false -Summary $message
            return
        }

        $summary = $T.ExportDone -f $destination
        $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.ExportOpened -Style Strong))
        Write-Result -Title $T.ExportBle -Lines $lines.ToArray() -Success $true -Summary $summary
        $folder = if (Test-Path -LiteralPath $destination) { $destination } else { $target }
        Start-Process -FilePath (Join-Path $env:WINDIR 'explorer.exe') -ArgumentList ('"' + $folder + '"')
    }

    # ---------------- Phone file browser and log viewer ----------------

    function New-EntryIcons {
        # Folder and file pictures for the list, drawn here so they look the same on every Windows version.
        $icons = New-Object System.Windows.Forms.ImageList
        $icons.ColorDepth = [System.Windows.Forms.ColorDepth]::Depth32Bit
        $icons.ImageSize = New-Object System.Drawing.Size(24, 26)
        foreach ($kind in 'Folder', 'File') {
            $bitmap = New-Object System.Drawing.Bitmap(24, 26, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            $pen = New-Object System.Drawing.Pen($(if ($kind -eq 'Folder') { $theme.Accent } else { $theme.Muted }))
            try {
                $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
                if ($kind -eq 'Folder') {
                    $tab = New-RoundedPath -X 4 -Y 6 -Width 8 -Height 6 -Radius 1.5
                    $body = New-RoundedPath -X 4 -Y 8.5 -Width 17 -Height 11.5 -Radius 2
                    $fill = New-Object System.Drawing.SolidBrush($theme.AccentBorder)
                    try {
                        $graphics.FillPath($fill, $tab)
                        $graphics.FillPath($fill, $body)
                        $graphics.DrawPath($pen, $body)
                    }
                    finally {
                        $fill.Dispose()
                        $tab.Dispose()
                        $body.Dispose()
                    }
                }
                else {
                    $page = New-Object System.Drawing.Drawing2D.GraphicsPath
                    $page.AddPolygon([System.Drawing.PointF[]]@(
                        [System.Drawing.PointF]::new(6.5, 4.5), [System.Drawing.PointF]::new(14, 4.5), [System.Drawing.PointF]::new(18.5, 9),
                        [System.Drawing.PointF]::new(18.5, 21.5), [System.Drawing.PointF]::new(6.5, 21.5)))
                    try {
                        $graphics.FillPath([System.Drawing.Brushes]::White, $page)
                        $graphics.DrawPath($pen, $page)
                        $graphics.DrawLines($pen, [System.Drawing.PointF[]]@([System.Drawing.PointF]::new(14, 4.5), [System.Drawing.PointF]::new(14, 9), [System.Drawing.PointF]::new(18.5, 9)))
                        foreach ($lineY in 12.5, 15.5, 18.5) { $graphics.DrawLine($pen, 9, $lineY, 16, $lineY) }
                    }
                    finally {
                        $page.Dispose()
                    }
                }
            }
            finally {
                $pen.Dispose()
                $graphics.Dispose()
            }
            $icons.Images.Add($kind, $bitmap)
        }
        return $icons
    }

    function New-GlyphButton {
        param([string]$Glyph, [string]$Tip, [System.Windows.Forms.ToolTip]$Tips)

        $button = New-SmallButton -Text $Glyph
        $button.Font = New-Object System.Drawing.Font('Segoe MDL2 Assets', 10)
        $button.ForeColor = $theme.Text
        $Tips.SetToolTip($button, $Tip)
        return $button
    }

    function New-LogViewer {
        $viewerForm = New-Object System.Windows.Forms.Form
        $viewerForm.Font = $fonts.Body
        $viewerForm.BackColor = $theme.Page
        $viewerForm.ForeColor = $theme.Text
        $viewerForm.ClientSize = New-Object System.Drawing.Size(1100, 700)
        $viewerForm.MinimumSize = New-Object System.Drawing.Size(760, 460)
        $viewerForm.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $viewerForm.Icon = $form.Icon
        $viewerForm.KeyPreview = $true

        $tips = New-Object System.Windows.Forms.ToolTip
        $backButton = New-GlyphButton -Glyph ([string][char]0xE72B) -Tip $T.BackTip -Tips $tips
        $forwardButton = New-GlyphButton -Glyph ([string][char]0xE72A) -Tip $T.ForwardTip -Tips $tips
        $upButton = New-GlyphButton -Glyph ([string][char]0xE74A) -Tip $T.UpTip -Tips $tips
        $refreshListButton = New-GlyphButton -Glyph ([string][char]0xE72C) -Tip $T.RefreshTip -Tips $tips
        $saveButton = New-PrimaryButton -Text $T.SaveToPc
        $tips.SetToolTip($saveButton, $T.SaveTip)
        $apButton = New-SmallButton -Text $T.ExportApLogs
        $tips.SetToolTip($apButton, $T.ExportApTip)
        $analyzeButton = New-SmallButton -Text $T.ViewerAnalyze
        $tips.SetToolTip($analyzeButton, $T.ViewerAnalyzeTip)
        # The address box works like Explorer's: type a phone path and press Enter.
        $addressField = New-InputField
        $addressField.Box.Font = $fonts.ResultCode
        $tips.SetToolTip($addressField.Box, $T.AddressTip)
        $filterLabel = New-Object System.Windows.Forms.Label
        $filterLabel.Text = $T.Filter
        $filterLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleRight
        $filterField = New-InputField

        $split = New-Object System.Windows.Forms.SplitContainer
        $split.BackColor = $theme.Page
        $split.SplitterWidth = 10
        $split.FixedPanel = [System.Windows.Forms.FixedPanel]::Panel1

        $listFrame = New-Object System.Windows.Forms.Panel
        $listFrame.BackColor = $theme.Border
        $listFrame.Padding = New-Object System.Windows.Forms.Padding(1)
        $listFrame.Dock = [System.Windows.Forms.DockStyle]::Fill
        $list = New-Object System.Windows.Forms.ListView
        $list.View = [System.Windows.Forms.View]::Details
        $list.FullRowSelect = $true
        $list.MultiSelect = $false
        $list.HideSelection = $false
        $list.BorderStyle = [System.Windows.Forms.BorderStyle]::None
        $list.HeaderStyle = [System.Windows.Forms.ColumnHeaderStyle]::Nonclickable
        $list.Dock = [System.Windows.Forms.DockStyle]::Fill
        $list.Font = $fonts.Body
        $list.ShowItemToolTips = $true
        $list.SmallImageList = New-EntryIcons
        [void]$list.Columns.Add($T.Name, 190)
        [void]$list.Columns.Add($T.Size, 78, [System.Windows.Forms.HorizontalAlignment]::Right)
        [void]$list.Columns.Add($T.Modified, 90)
        $listFrame.Controls.Add($list)
        $split.Panel1.Controls.Add($listFrame)

        $content = New-FramedTextArea -Background $theme.Card -Font $fonts.Log -WordWrap $false
        $content.Frame.Dock = [System.Windows.Forms.DockStyle]::Fill
        $split.Panel2.Controls.Add($content.Frame)

        $viewerStatus = New-Object System.Windows.Forms.Label
        $viewerStatus.ForeColor = $theme.Muted
        $viewerStatus.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $viewerStatus.AutoEllipsis = $true

        $filterTimer = New-Object System.Windows.Forms.Timer
        $filterTimer.Interval = 300

        # Right-click on a file or folder offers the same save as the button.
        $listMenu = New-Object System.Windows.Forms.ContextMenuStrip
        $listMenu.Font = $fonts.Body
        $saveMenuItem = $listMenu.Items.Add($T.SaveToPc + '...')
        $saveMenuItem.ShortcutKeyDisplayString = 'Ctrl+S'
        $list.ContextMenuStrip = $listMenu

        $viewerForm.Controls.AddRange([System.Windows.Forms.Control[]]@($backButton, $forwardButton, $upButton, $refreshListButton, $addressField.Frame, $saveButton, $apButton, $analyzeButton, $filterLabel, $filterField.Frame, $split, $viewerStatus))
        $viewer = [pscustomobject]@{
            Form = $viewerForm
            Tips = $tips
            Back = $backButton
            Forward = $forwardButton
            Up = $upButton
            Refresh = $refreshListButton
            Save = $saveButton
            ApExport = $apButton
            Analyze = $analyzeButton
            Menu = $listMenu
            Address = $addressField
            FilterLabel = $filterLabel
            Filter = $filterField
            Split = $split
            List = $list
            Content = $content.Box
            Status = $viewerStatus
            FilterTimer = $filterTimer
            Device = $null
            Directory = ''
            History = (New-Object System.Collections.Generic.List[string])
            HistoryIndex = -1
            Text = ''
            Lines = [string[]]@()
            FileName = ''
            FilePath = ''
            LoadingPath = ''
            Pending = $null
            Busy = $false
        }

        $viewerForm.Add_Resize({ Update-ViewerLayout })
        $split.Add_SplitterMoved({ Update-ViewerColumns })
        $backButton.Add_Click({ Move-ViewerHistory -Step -1 })
        $forwardButton.Add_Click({ Move-ViewerHistory -Step 1 })
        $upButton.Add_Click({ Open-ViewerParent })
        $refreshListButton.Add_Click({ Update-ViewerFolder })
        $saveButton.Add_Click({ Save-ViewerItem })
        $apButton.Add_Click({ Export-ApLogs })
        # The file on the right goes to the BLE analyzer, which pulls out each command and its reply.
        $analyzeButton.Add_Click({
            $viewer = $state.Viewer
            if ($null -ne $viewer -and $viewer.FileName) { Open-BleAnalyzer -Lines $viewer.Lines -Source $viewer.FileName }
        })
        $saveMenuItem.Add_Click({ Save-ViewerItem })
        $listMenu.Add_Opening({
            param($sender, $eventArgs)
            # Nothing to save under the mouse, or a save already running: no menu.
            if ($state.Viewer.List.SelectedItems.Count -eq 0 -or $state.Viewer.Busy) { $eventArgs.Cancel = $true }
        })
        $addressField.Box.Add_KeyDown({
            param($sender, $eventArgs)
            if ($eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Enter) {
                $eventArgs.SuppressKeyPress = $true
                Set-ViewerDirectory -Path $sender.Text
            }
            elseif ($eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Escape) {
                $eventArgs.SuppressKeyPress = $true
                $sender.Text = $state.Viewer.Directory
            }
        })
        # A single click on a file shows it; a double click (or Enter) on a folder opens it, as in Explorer.
        $list.Add_SelectedIndexChanged({
            $viewer = $state.Viewer
            Update-ViewerButtons
            if ($viewer.List.SelectedItems.Count -gt 0 -and -not $viewer.List.SelectedItems[0].Tag.IsDirectory) {
                Request-ViewerFile -File $viewer.List.SelectedItems[0].Tag
            }
        })
        $list.Add_ItemActivate({
            $viewer = $state.Viewer
            if ($viewer.List.SelectedItems.Count -gt 0 -and $viewer.List.SelectedItems[0].Tag.IsDirectory) {
                Set-ViewerDirectory -Path $viewer.List.SelectedItems[0].Tag.Path
            }
        })
        $viewerForm.Add_KeyDown({
            param($sender, $eventArgs)
            $viewer = $state.Viewer
            $typing = $viewer.Address.Box.Focused -or $viewer.Filter.Box.Focused
            if ($eventArgs.Alt -and $eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Left) { $eventArgs.Handled = $true; Move-ViewerHistory -Step -1 }
            elseif ($eventArgs.Alt -and $eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Right) { $eventArgs.Handled = $true; Move-ViewerHistory -Step 1 }
            elseif ($eventArgs.Alt -and $eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Up) { $eventArgs.Handled = $true; Open-ViewerParent }
            elseif ($eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Back -and -not $typing) { $eventArgs.Handled = $true; Open-ViewerParent }
            elseif ($eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::F5) { $eventArgs.Handled = $true; Update-ViewerFolder }
            elseif ($eventArgs.Control -and $eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::S) { $eventArgs.SuppressKeyPress = $true; Save-ViewerItem }
        })
        $filterField.Box.Add_TextChanged({ $state.Viewer.FilterTimer.Stop(); $state.Viewer.FilterTimer.Start() })
        $filterTimer.Add_Tick({ $state.Viewer.FilterTimer.Stop(); Update-ViewerContent })
        $viewerForm.Add_FormClosed({
            $state.Viewer.FilterTimer.Dispose()
            $state.Viewer.Tips.Dispose()
            $state.Viewer = $null
        })
        return $viewer
    }

    function Update-ViewerLayout {
        $viewer = $state.Viewer
        if ($null -eq $viewer) { return }
        $width = $viewer.Form.ClientSize.Width
        $height = $viewer.Form.ClientSize.Height
        $pad = 16
        $viewer.Back.SetBounds($pad, 14, 36, 32)
        $viewer.Forward.SetBounds($pad + 40, 14, 36, 32)
        $viewer.Up.SetBounds($pad + 80, 14, 36, 32)
        $viewer.Refresh.SetBounds($pad + 120, 14, 36, 32)
        $filterWidth = 260
        $viewer.Filter.Frame.SetBounds($width - $pad - $filterWidth, 14, $filterWidth, 32)
        $viewer.FilterLabel.SetBounds($width - $pad - $filterWidth - 50, 14, 44, 32)
        $addressLeft = $pad + 166
        $saveWidth = 104
        $apWidth = 112
        $analyzeWidth = 96
        $addressWidth = [Math]::Max(120, $width - $pad - $filterWidth - 60 - $saveWidth - 10 - $apWidth - 8 - $analyzeWidth - 8 - $addressLeft)
        $viewer.Address.Frame.SetBounds($addressLeft, 14, $addressWidth, 32)
        $viewer.Save.SetBounds($addressLeft + $addressWidth + 10, 14, $saveWidth, 32)
        $viewer.ApExport.SetBounds($addressLeft + $addressWidth + 10 + $saveWidth + 8, 14, $apWidth, 32)
        $viewer.Analyze.SetBounds($addressLeft + $addressWidth + 10 + $saveWidth + 8 + $apWidth + 8, 14, $analyzeWidth, 32)
        $viewer.Split.SetBounds($pad, 58, $width - 2 * $pad, [Math]::Max(100, $height - 58 - 40))
        $viewer.Status.SetBounds($pad, $height - 36, $width - 2 * $pad, 28)
        Update-ViewerColumns
    }

    function Update-ViewerColumns {
        $viewer = $state.Viewer
        if ($null -eq $viewer) { return }
        # Room for the vertical scroll bar is always kept, so a long list never adds a horizontal one.
        $nameWidth = $viewer.List.Width - [System.Windows.Forms.SystemInformation]::VerticalScrollBarWidth - $viewer.List.Columns[1].Width - $viewer.List.Columns[2].Width - 4
        $viewer.List.Columns[0].Width = [Math]::Max(120, $nameWidth)
    }

    function Update-ViewerButtons {
        $viewer = $state.Viewer
        if ($null -eq $viewer) { return }
        $idle = -not $viewer.Busy
        $viewer.Back.Enabled = $idle -and $viewer.HistoryIndex -gt 0
        $viewer.Forward.Enabled = $idle -and $viewer.HistoryIndex -lt ($viewer.History.Count - 1)
        $viewer.Up.Enabled = $idle -and $viewer.Directory -and $viewer.Directory -ne '/'
        $viewer.Refresh.Enabled = $idle
        $viewer.Save.Enabled = $idle -and ($viewer.List.SelectedItems.Count -gt 0 -or [bool]$viewer.FilePath)
        $viewer.ApExport.Enabled = $idle
        $viewer.Analyze.Enabled = $idle -and [bool]$viewer.FileName
    }

    function Set-ViewerStatus {
        param([string]$Text, [switch]$Failure, [switch]$Success)

        $viewer = $state.Viewer
        if ($null -eq $viewer) { return }
        $viewer.Status.ForeColor = if ($Failure) { $theme.Error } elseif ($Success) { $theme.Accent } else { $theme.Muted }
        $viewer.Status.Text = $Text
        $viewer.Status.Refresh()
    }

    function Set-ViewerDirectory {
        param(
            [string]$Path,
            # Moving with Back / Forward keeps the history as it is.
            [switch]$FromHistory,
            # On opening: go into the newest folder and show the newest file, so the latest log is on screen at once.
            [int]$OpenNewestDepth = 0
        )

        $viewer = $state.Viewer
        if ($null -eq $viewer -or $viewer.Busy) { return }
        $target = ConvertTo-RemotePath -Path $Path
        if (-not (Test-RemoteBrowsePath -Path $target)) {
            Set-ViewerStatus -Text $T.BadBrowsePath -Failure
            $viewer.Address.Box.Text = $viewer.Directory
            return
        }

        $newestFile = $null
        $newestFolder = $null
        $viewer.Busy = $true
        Update-ViewerButtons
        $viewer.Form.UseWaitCursor = $true
        try {
            Set-ViewerStatus -Text ($T.Loading -f $target)
            $command = "if cd '$target' 2>/dev/null; then find . -mindepth 1 -maxdepth 1 -exec stat -L -c '%F|%s|%Y|%n' {} + 2>/dev/null; else echo MISSING; fi"
            $result = Invoke-Adb -Arguments @('-s', $viewer.Device.Serial, 'shell', $command) -TimeoutSeconds 60
            if ($null -eq $state.Viewer) { return }
            if (Test-AdbFailed -Result $result) {
                Set-ViewerStatus -Text ($T.ListFailed -f (Get-AdbFailureText -Result $result)) -Failure
                $viewer.Address.Box.Text = $viewer.Directory
                return
            }
            if ($result.Output.Trim() -eq 'MISSING') {
                Set-ViewerStatus -Text ($T.FolderMissing -f $target) -Failure
                $viewer.Address.Box.Text = $viewer.Directory
                return
            }

            $entries = @(ConvertFrom-RemoteDirListing -Text $result.Output -Directory $target)
            $viewer.Directory = $target
            $viewer.Address.Box.Text = $target
            if (-not $FromHistory) {
                # Going somewhere new drops the forward history, as in Explorer.
                while ($viewer.History.Count -gt $viewer.HistoryIndex + 1) {
                    $viewer.History.RemoveAt($viewer.History.Count - 1)
                }
                if ($viewer.History.Count -eq 0 -or $viewer.History[$viewer.History.Count - 1] -ne $target) {
                    $viewer.History.Add($target)
                }
                $viewer.HistoryIndex = $viewer.History.Count - 1
            }

            $viewer.List.BeginUpdate()
            $viewer.List.Items.Clear()
            $folders = 0
            foreach ($entry in $entries) {
                $item = New-Object System.Windows.Forms.ListViewItem($entry.Name)
                $item.ImageKey = if ($entry.IsDirectory) { 'Folder' } else { 'File' }
                [void]$item.SubItems.Add($(if ($entry.IsDirectory) { '' } else { Format-ByteSize -Bytes $entry.Size }))
                [void]$item.SubItems.Add($entry.Modified.ToString('MM-dd HH:mm'))
                $item.ToolTipText = $entry.Path
                $item.Tag = $entry
                [void]$viewer.List.Items.Add($item)
                if ($entry.IsDirectory) {
                    $folders++
                    if ($null -eq $newestFolder) { $newestFolder = $entry }
                }
                elseif ($null -eq $newestFile) {
                    $newestFile = $entry
                }
            }
            $viewer.List.EndUpdate()
            Set-ViewerStatus -Text ($T.FolderCount -f $folders, ($entries.Count - $folders))
        }
        finally {
            if ($null -ne $state.Viewer) {
                $viewer.Busy = $false
                $viewer.Form.UseWaitCursor = $false
                Update-ViewerButtons
            }
        }

        if ($null -eq $state.Viewer) { return }
        # Keep the file on screen selected when its folder is shown again.
        foreach ($item in $viewer.List.Items) {
            if ($item.Tag.Path -eq $viewer.FilePath) {
                $item.Selected = $true
                $item.EnsureVisible()
                break
            }
        }
        if ($OpenNewestDepth -gt 0) {
            if ($null -ne $newestFile) {
                $viewer.List.Items[$entries.IndexOf($newestFile)].Selected = $true
                Request-ViewerFile -File $newestFile
            }
            elseif ($null -ne $newestFolder) {
                Set-ViewerDirectory -Path $newestFolder.Path -OpenNewestDepth ($OpenNewestDepth - 1)
            }
        }
    }

    function Move-ViewerHistory {
        param([int]$Step)

        $viewer = $state.Viewer
        if ($null -eq $viewer -or $viewer.Busy) { return }
        $index = $viewer.HistoryIndex + $Step
        if ($index -lt 0 -or $index -ge $viewer.History.Count) { return }
        $viewer.HistoryIndex = $index
        Set-ViewerDirectory -Path $viewer.History[$index] -FromHistory
    }

    function Open-ViewerParent {
        $viewer = $state.Viewer
        if ($null -eq $viewer -or -not $viewer.Directory) { return }
        $parent = Get-RemoteParentPath -Path $viewer.Directory
        if ($null -ne $parent) {
            Set-ViewerDirectory -Path $parent
        }
    }

    function Update-ViewerFolder {
        # Refresh: list the folder again and reload the file on screen, since logs keep growing.
        $viewer = $state.Viewer
        if ($null -eq $viewer -or $viewer.Busy -or -not $viewer.Directory) { return }
        Set-ViewerDirectory -Path $viewer.Directory -FromHistory
        if ($null -eq $state.Viewer) { return }
        foreach ($item in $viewer.List.Items) {
            if ($item.Tag.Path -eq $viewer.FilePath) {
                Request-ViewerFile -File $item.Tag -Force
                break
            }
        }
    }

    function Save-ViewerItem {
        # Copies the selected phone file or folder to this computer, as the phone stores it (not the filtered view).
        $viewer = $state.Viewer
        if ($null -eq $viewer -or $viewer.Busy) { return }
        $entry = $null
        if ($viewer.List.SelectedItems.Count -gt 0) {
            $entry = $viewer.List.SelectedItems[0].Tag
        }
        elseif ($viewer.FilePath) {
            $entry = [pscustomobject]@{ Name = $viewer.FileName; Path = $viewer.FilePath; IsDirectory = $false }
        }
        if ($null -eq $entry) {
            Set-ViewerStatus -Text $T.SaveNothing -Failure
            return
        }

        # Start where the last save went, else the export folder, else the desktop.
        $startFolder = [Environment]::GetFolderPath('Desktop')
        foreach ($candidate in @($settings.SaveFolder, $settings.ExportPath)) {
            if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Container)) { $startFolder = $candidate; break }
        }
        if ($entry.IsDirectory) {
            $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
            try {
                $dialog.Description = $T.SaveFolderDialog -f $entry.Name
                $dialog.SelectedPath = $startFolder
                if ($dialog.ShowDialog($viewer.Form) -ne [System.Windows.Forms.DialogResult]::OK) { return }
                $folder = $dialog.SelectedPath
            }
            finally {
                $dialog.Dispose()
            }
            # adb puts the folder itself inside the chosen one.
            $pullTarget = $folder
            $destination = Join-Path $folder $entry.Name
        }
        else {
            $dialog = New-Object System.Windows.Forms.SaveFileDialog
            try {
                $dialog.Title = $T.SaveToPc
                $dialog.FileName = $entry.Name
                $dialog.InitialDirectory = $startFolder
                $dialog.Filter = $T.AllFiles + '|*.*'
                $dialog.OverwritePrompt = $true
                if ($dialog.ShowDialog($viewer.Form) -ne [System.Windows.Forms.DialogResult]::OK) { return }
                $destination = $dialog.FileName
            }
            finally {
                $dialog.Dispose()
            }
            $pullTarget = $destination
            $folder = Split-Path -Parent $destination
        }
        $settings.SaveFolder = $folder
        try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }

        $viewer.Busy = $true
        Update-ViewerButtons
        $viewer.Form.UseWaitCursor = $true
        try {
            Set-ViewerStatus -Text ($T.Saving -f $entry.Name)
            $result = Invoke-Adb -Arguments @('-s', $viewer.Device.Serial, 'pull', $entry.Path, $pullTarget) -TimeoutSeconds 900
        }
        finally {
            if ($null -ne $state.Viewer) {
                $viewer.Busy = $false
                $viewer.Form.UseWaitCursor = $false
                Update-ViewerButtons
            }
        }
        if ($null -eq $state.Viewer) { return }
        if ($result.TimedOut -or $result.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $destination)) {
            $detail = if ($result.TimedOut) { $T.TimedOut -f $result.TimeoutSeconds } else { Get-AdbErrorDetail -Result $result }
            if (-not $detail) { $detail = 'exit code ' + $result.ExitCode }
            Set-ViewerStatus -Text ($T.SaveFailed -f $detail) -Failure
            return
        }
        Set-ViewerStatus -Text ($T.Saved -f $destination) -Success
        Start-Process -FilePath (Join-Path $env:WINDIR 'explorer.exe') -ArgumentList ('/select,"' + $destination + '"')
    }

    function Export-ApLogs {
        # Copies the AP logs the app downloaded from chargers (its private cache/charger_logs/<SN>/ folder) to this
        # computer. A private folder is readable only through run-as, which Android allows for debug builds only.
        $viewer = $state.Viewer
        if ($null -eq $viewer -or $viewer.Busy) { return }
        if (-not (Save-PathInputs -Title $T.ExportApLogs)) {
            Set-ViewerStatus -Text $statusLabel.Text.TrimStart([char]0x25CF, ' ') -Failure
            return
        }
        $package = Get-DevProjectValue -Settings $settings -Name 'ApLogPackage'
        $device = $viewer.Device
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.LabelPhone -Value (Get-DeviceLabel -Device $device)))
        $lines.Add((New-ResultLine -Label $T.LabelApp -Value $package -Style Code))
        $lines.Add((New-ResultLine -Label $T.LabelFrom -Value 'cache/charger_logs' -Style Code))
        $failure = $null
        $saved = 0
        $skipped = New-Object System.Collections.Generic.List[string]
        $target = Join-Path $settings.ExportPath (Join-Path (Get-DeviceFolderName -Model $device.Model -Serial $device.Serial) 'charger_logs')

        $viewer.Busy = $true
        Update-ViewerButtons
        $viewer.Form.UseWaitCursor = $true
        try {
            Set-ViewerStatus -Text $T.ApListing
            $list = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', "run-as $package find cache/charger_logs -type f -exec stat -c '%s %Y %n' {} +") -TimeoutSeconds 60
            if ($null -eq $state.Viewer) { return }
            $said = $list.Output + "`n" + $list.Error
            if ($list.TimedOut) { $failure = $T.TimedOut -f $list.TimeoutSeconds }
            elseif ($said -match '(?i)not debuggable') { $failure = $T.ApNotDebuggable -f $package }
            elseif ($said -match '(?i)unknown package|not installed|not an application') { $failure = $T.ApNotInstalled -f $package }
            elseif ($said -match '(?i)no such file') { $failure = $T.ApNoLogs }
            if ($null -eq $failure) {
                # A file still ending in .download is being written by the app; it is left out.
                $files = @(ConvertFrom-RemoteFileStat -Text $list.Output -Root 'cache/charger_logs' | Where-Object { -not $_.Name.EndsWith('.download') })
                if ($files.Count -eq 0) {
                    $failure = $T.ApNoLogs
                }
            }
            if ($null -eq $failure) {
                try {
                    New-Item -ItemType Directory -Path $target -Force | Out-Null
                }
                catch {
                    $failure = $T.CannotCreate -f $target
                }
            }
            if ($null -eq $failure) {
                $index = 0
                foreach ($file in $files) {
                    $index++
                    Set-ViewerStatus -Text ($T.ApCopying -f $index, $files.Count, $file.Name)
                    # The path goes into the phone command in single quotes; names that could break out are skipped.
                    if ($file.Path -match '[''"`$;&|<>\\]') { $skipped.Add($file.Name); continue }
                    $copy = Invoke-Adb -Arguments @('-s', $device.Serial, 'exec-out', "run-as $package cat '$($file.Path)'") -TimeoutSeconds 300
                    if ($null -eq $state.Viewer) { return }
                    # The size must match, so a cut-off transfer or an error message is never saved as a log.
                    if ($copy.TimedOut -or $copy.Bytes.Length -ne $file.Size) { $skipped.Add($file.Name); continue }
                    $local = Join-Path $target (ConvertTo-LocalRelativePath -Name $file.Name)
                    New-Item -ItemType Directory -Path (Split-Path -Parent $local) -Force | Out-Null
                    [IO.File]::WriteAllBytes($local, $copy.Bytes)
                    $saved++
                }
            }
        }
        finally {
            if ($null -ne $state.Viewer) {
                $viewer.Busy = $false
                $viewer.Form.UseWaitCursor = $false
                Update-ViewerButtons
            }
        }

        if ($null -ne $failure) {
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $failure -Style Error))
            Write-Result -Title $T.ExportApLogs -Lines $lines.ToArray() -Success $false -Summary $failure
            Set-ViewerStatus -Text $failure -Failure
            return
        }
        $summary = $T.ApExported -f $saved, $target
        $lines.Add((New-ResultLine -Label $T.LabelTo -Value $target -Style Code))
        $lines.Add((New-ResultLine -Label $T.LabelResult -Value ($T.ApExportedShort -f $saved) -Style $(if ($skipped.Count) { 'Error' } else { 'Strong' })))
        if ($skipped.Count) {
            $lines.Add((New-ResultLine -Label $T.LabelNote -Value ($T.ApSkipped -f $skipped.Count, ($skipped -join ', ')) -Style Error))
        }
        Write-Result -Title $T.ExportApLogs -Lines $lines.ToArray() -Success ($skipped.Count -eq 0) -Summary $summary
        if ($skipped.Count) {
            Set-ViewerStatus -Text ($summary + '  ' + ($T.ApSkipped -f $skipped.Count, ($skipped -join ', '))) -Failure
        }
        else {
            Set-ViewerStatus -Text $summary -Success
        }
        if ($saved -gt 0) {
            Start-Process -FilePath (Join-Path $env:WINDIR 'explorer.exe') -ArgumentList ('"' + $target + '"')
        }
    }

    function Request-ViewerFile {
        param($File, [switch]$Force)

        $viewer = $state.Viewer
        if ($null -eq $viewer -or $null -eq $File) { return }
        if (-not $Force -and ($File.Path -eq $viewer.LoadingPath -or ($File.Path -eq $viewer.FilePath -and -not $viewer.Busy))) { return }
        # Clicking through files quickly only loads the last one clicked.
        $viewer.Pending = $File
        if ($viewer.Busy) { return }
        $viewer.Busy = $true
        Update-ViewerButtons
        try {
            while ($null -ne $state.Viewer -and $null -ne $viewer.Pending) {
                $next = $viewer.Pending
                $viewer.Pending = $null
                $viewer.LoadingPath = $next.Path
                Show-ViewerFile -File $next
                $viewer.LoadingPath = ''
            }
        }
        finally {
            if ($null -ne $state.Viewer) {
                $viewer.Busy = $false
                Update-ViewerButtons
            }
        }
    }

    function Show-ViewerFile {
        param($File)

        $viewer = $state.Viewer
        if (-not (Test-RemoteLogPath -Path $File.Path)) {
            Set-ViewerStatus -Text ($T.ReadFailed -f $File.Name) -Failure
            return
        }
        if ($File.Size -gt 64MB) {
            Set-ViewerStatus -Text ($T.FileTooLarge -f $File.Name, (Format-ByteSize -Bytes $File.Size)) -Failure
            return
        }
        Set-ViewerStatus -Text ($T.Loading -f $File.Name)
        $result = Invoke-Adb -Arguments @('-s', $viewer.Device.Serial, 'exec-out', "cat '$($File.Path)'") -TimeoutSeconds 120
        if ($null -eq $state.Viewer) { return }
        if (Test-AdbFailed -Result $result) {
            Set-ViewerStatus -Text ($T.ReadFailed -f (Get-AdbFailureText -Result $result)) -Failure
            return
        }
        if (-not (Test-TextContent -Bytes $result.Bytes)) {
            Set-ViewerStatus -Text ($T.NotText -f $File.Name) -Failure
            return
        }
        $text = $result.Output.TrimEnd("`r", "`n")
        $viewer.Lines = [string[]](Format-LogLines -Lines ([string[]]($text -split "`r?`n")))
        $viewer.Text = [string]::Join("`r`n", $viewer.Lines)
        $viewer.FileName = $File.Name
        $viewer.FilePath = $File.Path
        Update-ViewerContent
    }

    function Update-ViewerContent {
        $viewer = $state.Viewer
        if ($null -eq $viewer -or -not $viewer.FileName) { return }
        $filter = $viewer.Filter.Box.Text.Trim()
        $total = $viewer.Lines.Count
        if ($filter) {
            $matched = [string[]]@(Select-LogLines -Lines $viewer.Lines -Filter $filter)
            $viewer.Content.Text = [string]::Join("`r`n", $matched)
            $summary = $T.ShowingFiltered -f $viewer.FileName, $total, $matched.Count, $filter
        }
        else {
            $viewer.Content.Text = $viewer.Text
            $summary = $T.Showing -f $viewer.FileName, $total
        }
        # Logs grow at the end, so show the latest lines first; the caret goes to the start of the last line
        # so the view does not also scroll sideways to the end of a long line.
        $shown = $viewer.Content.Text
        $viewer.Content.SelectionStart = $shown.LastIndexOf("`n") + 1
        $viewer.Content.SelectionLength = 0
        $viewer.Content.ScrollToCaret()
        Set-ViewerStatus -Text $summary
    }

    function Open-AiRecords {
        # Every Claude conversation of every project, grouped and searchable (read from Claude's own transcripts).
        . (Join-Path $PSScriptRoot 'ai-records.ps1')
        Initialize-AiRecords
        [Codex.AiRecords.AiRecordsWindow]::Prepare = { param($window) [Codex.DevTools.TaskbarLook]::Apply($window, $icons.AiRecords, 'Codex.DevTools.AiRecords') }
        Send-RecentTool -Tool 'AiRecords' -Window (Show-AiRecords -Owner $form)
    }

    function Initialize-FileSyncWindow {
        . (Join-Path $PSScriptRoot 'file-sync.ps1')
        Initialize-FileSync
        [Codex.FileSync.FileSyncWindow]::Prepare = { param($window) [Codex.DevTools.TaskbarLook]::Apply($window, $icons.FileSync, 'Codex.DevTools.FileSync') }
    }

    function Open-FileSync {
        # Files shared with the other computer: folders to drag files into, and what has come from there.
        Initialize-FileSyncWindow
        Send-RecentTool -Tool 'FileSync' -Window ([Codex.FileSync.FileSyncWindow]::Open($form))
        Set-Status -Text $T.Ready
    }

    function Add-FileSyncFiles {
        param([string[]]$Files)

        # Files dropped on the tile go into the folder used last, without the window.
        Initialize-FileSyncWindow
        [Codex.FileSync.FileSyncWindow]::Put($form, $Files, [Action[string, bool]]{
            param($text, $good)
            Set-Status -Text ($T.FileSync + '  ' + $text) -Kind $(if ($good) { 'Success' } else { 'Failure' })
        })
    }

    function Update-FileSyncTile {
        # The notes backend writes how it stands into a file, and only when that is different.
        try { $written = [IO.File]::GetLastWriteTimeUtc($fileSyncStatusPath) } catch { return }
        if ($written -eq $state.FileSyncWritten) { return }
        $state.FileSyncWritten = $written
        . (Join-Path $PSScriptRoot 'file-sync.ps1')
        $status = Read-FileSyncStatus -Path $fileSyncStatusPath
        $fileSyncTile.Tag.Count = $status.Fresh
        $fileSyncTile.Tag.Hint = if ($null -ne $status.Up) { $T.FileSyncUp -f $status.Up }
        elseif ($null -ne $status.Down) { $T.FileSyncDown -f $status.Down }
        elseif ($status.Fresh -gt 0) { $T.FileSyncFresh -f $status.Fresh }
        else { $T.FileSyncHint }
        $fileSyncTile.Invalidate()
    }

    function Open-BleAnalyzer {
        param(
            # Log lines to parse at once (the file open in the log viewer), and their file name.
            [string[]]$Lines = @(),
            [string]$Source = ''
        )

        if (-not $state.AdbPath) {
            $state.AdbPath = Find-AdbPath
        }
        $index = $phoneBox.SelectedIndex
        $serial = ''
        $deviceName = ''
        if ($index -ge 0 -and $index -lt $state.Devices.Count) {
            $device = $state.Devices[$index]
            if ($device.State -eq 'device') {
                $serial = $device.Serial
                $deviceName = Get-DeviceLabel -Device $device
            }
        }

        . (Join-Path $PSScriptRoot 'ble-analyzer.ps1')
        Initialize-BleAnalyzer
        # Also used by its protocol document window, which then sits on the same taskbar button.
        [Codex.Ble.AnalyzerWindow]::Prepare = { param($window) [Codex.DevTools.TaskbarLook]::Apply($window, $icons.Ble, 'Codex.DevTools.Ble') }
        # One current project for both windows: a project picked in the analyzer switches this window too.
        [Codex.Ble.AnalyzerWindow]::ProjectChanged = [Action[string]]{ param($key) Set-DevProject -Key $key -FromAnalyzer }
        Sync-BleProjectPackages
        Send-RecentTool -Tool 'AnalyzeBle' -Window (Show-BleAnalyzer -Owner $form -AdbPath ([string]$state.AdbPath) -Serial $serial -DeviceName $deviceName -Lines $Lines -Source $Source -Project (Get-DevProjectKey -Settings $settings))
    }

    function Open-NetLog {
        # The network log of the selected phone's app (HttpLog lines of mvvmBase's LogInterceptor), one window per phone.
        param(
            # Log lines to parse at once (a step handed over from the combined log), and where they came from.
            [string[]]$Lines = @(),
            [string]$Source = ''
        )

        if (-not $state.AdbPath) {
            $state.AdbPath = Find-AdbPath
        }
        $index = $phoneBox.SelectedIndex
        $serial = ''
        $deviceName = ''
        if ($index -ge 0 -and $index -lt $state.Devices.Count) {
            $device = $state.Devices[$index]
            if ($device.State -eq 'device') {
                $serial = $device.Serial
                $deviceName = Get-DeviceLabel -Device $device
            }
        }

        . (Join-Path $PSScriptRoot 'net-log.ps1')
        Initialize-NetLog
        [Codex.NetLog.NetLogWindow]::Prepare = { param($window) [Codex.DevTools.TaskbarLook]::Apply($window, $icons.Net, 'Codex.DevTools.Net') }
        # A project picked there switches this window and the BLE analyzer too.
        [Codex.NetLog.NetLogWindow]::ProjectChanged = [Action[string]]{ param($key) Set-DevProject -Key $key }
        Sync-BleProjectPackages
        Send-RecentTool -Tool 'NetLog' -Window (Show-NetLog -Owner $form -AdbPath ([string]$state.AdbPath) -Serial $serial -DeviceName $deviceName -Lines $Lines -Source $Source -Project (Get-DevProjectKey -Settings $settings))
    }

    function Open-CombinedLog {
        # The selected phone's app: its Bluetooth log and its network log in one flow, one window per phone.
        if (-not $state.AdbPath) {
            $state.AdbPath = Find-AdbPath
        }
        $index = $phoneBox.SelectedIndex
        $serial = ''
        $deviceName = ''
        if ($index -ge 0 -and $index -lt $state.Devices.Count) {
            $device = $state.Devices[$index]
            if ($device.State -eq 'device') {
                $serial = $device.Serial
                $deviceName = Get-DeviceLabel -Device $device
            }
        }

        . (Join-Path $PSScriptRoot 'combined-log.ps1')
        Initialize-CombinedLog
        [Codex.Combined.CombinedLogWindow]::Prepare = { param($window) [Codex.DevTools.TaskbarLook]::Apply($window, $icons.Combined, 'Codex.DevTools.Combined') }
        # A project picked there switches this window and the other log tools too.
        [Codex.Combined.CombinedLogWindow]::ProjectChanged = [Action[string]]{ param($key) Set-DevProject -Key $key }
        # A step looked at in its own tool: the BLE analyzer (fields, bytes, protocol text) or the network log.
        [Codex.Combined.CombinedLogWindow]::OpenInTool = [Action[string, [string[]], string]]{
            param($kind, $lines, $source)
            if ($kind -eq 'ble') { Open-BleAnalyzer -Lines $lines -Source $source }
            else { Open-NetLog -Lines $lines -Source $source }
        }
        Sync-BleProjectPackages
        Send-RecentTool -Tool 'CombinedLog' -Window (Show-CombinedLog -Owner $form -AdbPath ([string]$state.AdbPath) -Serial $serial -DeviceName $deviceName -Project (Get-DevProjectKey -Settings $settings))
    }

    function Open-LogViewer {
        $device = Get-UsableDevice -Title $T.ShowBle
        if ($null -eq $device -or -not (Save-PathInputs -Title $T.ShowBle)) {
            return
        }
        if ($null -eq $state.Viewer) {
            $state.Viewer = New-LogViewer
        }
        $viewer = $state.Viewer
        $label = Get-DeviceLabel -Device $device
        $viewer.Device = $device
        $viewer.History.Clear()
        $viewer.HistoryIndex = -1
        $viewer.Directory = ''
        $viewer.FilePath = ''
        $viewer.FileName = ''
        $viewer.Content.Clear()
        $viewer.List.Items.Clear()
        $viewer.Form.Text = $T.ViewerTitle -f $label
        if (-not $viewer.Form.Visible) {
            # Wide enough for whole log lines: most of the screen the tool window is on, centred on it.
            $area = [System.Windows.Forms.Screen]::FromControl($form).WorkingArea
            $viewer.Form.Size = New-Object System.Drawing.Size([Math]::Min(1720, $area.Width - 40), [Math]::Min(920, $area.Height - 40))
            $viewer.Form.Location = New-Object System.Drawing.Point(($area.Left + [int](($area.Width - $viewer.Form.Width) / 2)), ($area.Top + [int](($area.Height - $viewer.Form.Height) / 2)))
            $viewer.Form.Show()
            Update-ViewerLayout
            $viewer.Split.SplitterDistance = 380
            Update-ViewerColumns
        }
        if ($viewer.Form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) {
            $viewer.Form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        }
        $viewer.Form.Activate()
        $openedLines = @(
            (New-ResultLine -Label $T.LabelPhone -Value $label),
            (New-ResultLine -Label $T.LabelFrom -Value (Get-DevProjectValue -Settings $settings -Name 'RemoteLogPath') -Style Code)
        )
        Write-Result -Title $T.ShowBle -Lines $openedLines -Success $true -Summary ($T.ViewerOpened -f $label)
        Set-ViewerDirectory -Path (Get-DevProjectValue -Settings $settings -Name 'RemoteLogPath') -OpenNewestDepth 3
    }

    # ---------------- APK install ----------------

    function Test-ApkDrop {
        param($Data)

        # Only a dragged .apk file is accepted.
        if (-not $Data.GetDataPresent([System.Windows.Forms.DataFormats]::FileDrop)) { return $null }
        $files = @($Data.GetData([System.Windows.Forms.DataFormats]::FileDrop))
        $apk = @($files | Where-Object { [IO.Path]::GetExtension([string]$_) -ieq '.apk' -and (Test-Path -LiteralPath $_ -PathType Leaf) }) | Select-Object -First 1
        return $apk
    }

    $apkDragEnter = {
        param($sender, $eventArgs)
        $eventArgs.Effect = if (Test-ApkDrop -Data $eventArgs.Data) { [System.Windows.Forms.DragDropEffects]::Copy } else { [System.Windows.Forms.DragDropEffects]::None }
    }
    $apkDragDrop = {
        param($sender, $eventArgs)
        $apk = Test-ApkDrop -Data $eventArgs.Data
        if ($apk) { Open-InstallWindow -ApkPath $apk }
    }

    function Enable-ApkDrop {
        param($Control)

        # Dropping an APK anywhere on the window (or on the tool window) picks it for installing. The tile for shared
        # files takes every file itself.
        if ([object]::ReferenceEquals($Control, $fileSyncTile)) { return }
        $Control.AllowDrop = $true
        $Control.Add_DragEnter($apkDragEnter)
        $Control.Add_DragDrop($apkDragDrop)
        foreach ($child in $Control.Controls) { Enable-ApkDrop -Control $child }
    }

    $dropZonePaint = {
        param($sender, $eventArgs)

        $graphics = $eventArgs.Graphics
        $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.Clear($theme.Page)
        $hover = [bool]$sender.Tag
        $path = New-RoundedPath -X 1 -Y 1 -Width ($sender.Width - 3) -Height ($sender.Height - 3) -Radius 12
        $fill = New-Object System.Drawing.SolidBrush($(if ($hover) { $theme.AccentSoft } else { $theme.Card }))
        $pen = New-Object System.Drawing.Pen($(if ($hover) { $theme.Accent } else { $theme.AccentBorder }), 2)
        $pen.DashStyle = [System.Drawing.Drawing2D.DashStyle]::Dash
        try {
            $graphics.FillPath($fill, $path)
            $graphics.DrawPath($pen, $path)
        }
        finally {
            $pen.Dispose(); $fill.Dispose(); $path.Dispose()
        }
        $center = [System.Windows.Forms.TextFormatFlags]'HorizontalCenter, VerticalCenter, NoPadding, NoPrefix'
        [System.Windows.Forms.TextRenderer]::DrawText($graphics, [string][char]0xE7B8, $fonts.DropIcon, [System.Drawing.Rectangle]::new(0, 16, $sender.Width, 40), $theme.Accent, $center)
        [System.Windows.Forms.TextRenderer]::DrawText($graphics, $T.ApkDrop, $fonts.TileTitle, [System.Drawing.Rectangle]::new(0, 60, $sender.Width, 24), $theme.Text, $center)
        [System.Windows.Forms.TextRenderer]::DrawText($graphics, $T.ApkDropHint, $fonts.TileHint, [System.Drawing.Rectangle]::new(0, 86, $sender.Width, 20), $theme.Muted, $center)
    }

    function New-InstallWindow {
        $installForm = New-Object System.Windows.Forms.Form
        $installForm.Font = $fonts.Body
        $installForm.BackColor = $theme.Page
        $installForm.ForeColor = $theme.Text
        $installForm.ClientSize = New-Object System.Drawing.Size(600, 766)
        $installForm.MinimumSize = New-Object System.Drawing.Size(520, 620)
        $installForm.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $installForm.Icon = $form.Icon

        $target = New-Caption -Text ''
        $drop = New-Object System.Windows.Forms.Panel
        $drop.Cursor = [System.Windows.Forms.Cursors]::Hand
        $drop.Tag = $false
        $doubleBuffered.SetValue($drop, $true, $null)
        $drop.Add_Paint($dropZonePaint)
        $info = New-Object System.Windows.Forms.Label
        $info.ForeColor = $theme.Text
        $info.AutoEllipsis = $true
        $info.Font = $fonts.Body
        $warning = New-Object System.Windows.Forms.Label
        $warning.ForeColor = $theme.Error
        $warning.AutoEllipsis = $true

        $optionsCaption = New-Caption -Text $T.ApkOptions
        $boxes = @{}
        foreach ($flag in 'r', 'c', 't', 'd') {
            $box = New-Object System.Windows.Forms.CheckBox
            $box.Text = $T.('ApkFlag' + $flag.ToUpper())
            $box.Font = $fonts.Body
            $box.AutoSize = $false
            $box.Checked = $settings.InstallFlags.Contains($flag)
            $box.Cursor = [System.Windows.Forms.Cursors]::Hand
            $boxes[$flag] = $box
        }
        $command = New-Object System.Windows.Forms.Label
        $command.Font = $fonts.ResultCode
        $command.ForeColor = $theme.Muted
        # Two lines, so the uninstall-then-install command is shown in full.
        $installButton = New-PrimaryButton -Text $T.ApkInstall
        $installButton.Font = $fonts.TileTitle
        $result = New-FramedRichText

        $installForm.Controls.AddRange([System.Windows.Forms.Control[]]@($target, $drop, $info, $warning, $optionsCaption, $boxes['r'], $boxes['c'], $boxes['t'], $boxes['d'], $command, $installButton, $result.Frame))
        $window = [pscustomobject]@{
            Form = $installForm; Target = $target; Drop = $drop; Info = $info; Warning = $warning; OptionsCaption = $optionsCaption; Options = $boxes; Command = $command
            Install = $installButton; Result = $result.Box; Apk = $null; Badge = $null; Installed = $null; Busy = $false
        }

        $drop.Add_Click({ Select-ApkFile })
        $drop.Add_MouseEnter({ param($sender, $eventArgs) $sender.Tag = $true; $sender.Invalidate() })
        $drop.Add_MouseLeave({ param($sender, $eventArgs) $sender.Tag = $false; $sender.Invalidate() })
        foreach ($box in $boxes.Values) { $box.Add_CheckedChanged({ Save-InstallOptions; Update-InstallWindow }) }
        $installButton.Add_Click({ Invoke-ApkInstall })
        $installForm.Add_Resize({ Update-InstallLayout })
        $installForm.Add_Activated({ Update-InstallWindow })
        $installForm.Add_FormClosed({ $state.Install = $null })
        Enable-ApkDrop -Control $installForm
        return $window
    }

    function Update-InstallLayout {
        $window = $state.Install
        if ($null -eq $window) { return }
        $width = $window.Form.ClientSize.Width
        $height = $window.Form.ClientSize.Height
        $pad = 18
        $inner = $width - 2 * $pad
        $window.Target.SetBounds($pad, 12, $inner, 22)
        $window.Drop.SetBounds($pad, 40, $inner, 120)
        $window.Info.SetBounds($pad, 168, $inner, 62)
        $window.Warning.SetBounds($pad, 230, $inner, 22)
        $window.OptionsCaption.SetBounds($pad, 258, $inner, 22)
        $y = 284
        foreach ($flag in 'r', 'c', 't', 'd') {
            $window.Options[$flag].SetBounds($pad + 4, $y, $inner - 4, 26)
            $y += 28
        }
        $window.Command.SetBounds($pad, $y + 4, $inner, 38)
        $window.Install.SetBounds($pad, $y + 48, $inner, 44)
        $top = $y + 104
        $window.Result.Parent.Parent.SetBounds($pad, $top, $inner, [Math]::Max(80, $height - $top - $pad))
    }

    function Get-InstallFlags {
        $window = $state.Install
        return ((@('r', 'c', 't', 'd') | Where-Object { $window.Options[$_].Checked }) -join '')
    }

    function Save-InstallOptions {
        if ($null -eq $state.Install) { return }
        $settings.InstallFlags = Get-InstallFlags
        try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
    }

    function Update-InstallWindow {
        # Target phone, the chosen APK with its version against the one on the phone, and the exact command.
        $window = $state.Install
        if ($null -eq $window) { return }
        $device = $null
        $index = $phoneBox.SelectedIndex
        if ($index -ge 0 -and $index -lt @($state.Devices).Count) { $device = @($state.Devices)[$index] }
        $phone = if ($null -ne $device) { Get-DeviceLabel -Device $device } else { $T.NoPhone }
        $window.Form.Text = $T.ApkWindowTitle -f $phone
        $window.Target.Text = $T.ApkTarget -f $phone
        if ($null -eq $window.Apk) {
            $window.Info.ForeColor = $theme.Muted
            $window.Info.Text = $T.ApkNone
        }
        else {
            $file = Get-Item -LiteralPath $window.Apk
            $lines = New-Object System.Collections.Generic.List[string]
            $lines.Add(($T.ApkFileLine -f $file.Name, (Format-ByteSize -Bytes $file.Length)))
            if ($null -ne $window.Badge -and $window.Badge.Package) {
                $name = if ($window.Badge.Label) { $window.Badge.Label + '  ' } else { '' }
                $lines.Add(($T.ApkAppLine -f $name, $window.Badge.Package, $window.Badge.VersionName, $window.Badge.VersionCode))
                if ($null -ne $window.Installed) {
                    $lines.Add(($T.ApkInstalledLine -f $window.Installed.VersionName, $window.Installed.VersionCode))
                }
                elseif ($null -ne $device) {
                    $lines.Add($T.ApkNotInstalledLine)
                }
            }
            $window.Info.ForeColor = $theme.Text
            $window.Info.Text = $lines -join [Environment]::NewLine
        }
        # Options this APK needs on this phone but that are not ticked, said before installing.
        $needed = @(Get-InstallWarnings -Apk $window.Badge -Installed $window.Installed -Flags (Get-InstallFlags))
        $window.Warning.Text = (($needed | ForEach-Object { $T.('ApkWarn' + $_.ToUpper()) }) -join ([string][char]0xFF1B))
        $serial = if ($null -ne $device) { $device.Serial } else { '<phone>' }
        $apkName = if ($null -ne $window.Apk) { Split-Path -Leaf $window.Apk } else { '<app.apk>' }
        $flags = Get-InstallFlags
        # Keeping the data (-r) and clearing it are opposites: with clearing ticked, -r does not apply.
        $window.Options['r'].Enabled = -not $flags.Contains('c')
        $install = 'adb -s ' + $serial + ' ' + ((Get-InstallArguments -Flags $flags -ApkPath $apkName) -join ' ')
        if ($flags.Contains('c')) {
            $package = if ($null -ne $window.Badge -and $window.Badge.Package) { $window.Badge.Package } else { '<package>' }
            $install = 'adb -s ' + $serial + ' uninstall ' + $package + '  ' + [char]0x2192 + '  ' + $install
        }
        $window.Command.Text = $install
        $window.Install.Enabled = -not $window.Busy -and $null -ne $window.Apk
    }

    function Select-ApkFile {
        $dialog = New-Object System.Windows.Forms.OpenFileDialog
        try {
            $dialog.Title = $T.ApkChoose
            $dialog.Filter = $T.ApkFilter + '|*.apk'
            if ($settings.ApkFolder -and (Test-Path -LiteralPath $settings.ApkFolder -PathType Container)) { $dialog.InitialDirectory = $settings.ApkFolder }
            if ($dialog.ShowDialog($state.Install.Form) -eq [System.Windows.Forms.DialogResult]::OK) {
                Set-InstallApk -ApkPath $dialog.FileName
            }
        }
        finally {
            $dialog.Dispose()
        }
    }

    function Set-InstallApk {
        param([string]$ApkPath)

        $window = $state.Install
        if ($null -eq $window -or $window.Busy) { return }
        $window.Apk = $ApkPath
        $window.Badge = $null
        $window.Installed = $null
        $settings.ApkFolder = Split-Path -Parent $ApkPath
        try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
        Update-InstallWindow
        # Package and version from the APK, and the version already on the phone, when the tools allow it.
        if (-not $state.AaptPath) { $state.AaptPath = Find-AaptPath -AdbPath $state.AdbPath }
        if ($state.AaptPath) {
            $badging = Invoke-Adb -FileName $state.AaptPath -Arguments @('dump', 'badging', $ApkPath) -TimeoutSeconds 30
            if ($null -eq $state.Install) { return }
            $window.Badge = ConvertFrom-ApkBadging -Text $badging.Output
            $manifest = Invoke-Adb -FileName $state.AaptPath -Arguments @('dump', 'xmltree', $ApkPath, 'AndroidManifest.xml') -TimeoutSeconds 30
            if ($null -eq $state.Install) { return }
            if (Test-ApkTestOnly -Text $manifest.Output) { $window.Badge.TestOnly = $true }
            $index = $phoneBox.SelectedIndex
            if ($window.Badge.Package -and (Test-AndroidPackageName -Name $window.Badge.Package) -and $index -ge 0 -and $index -lt @($state.Devices).Count -and @($state.Devices)[$index].State -eq 'device') {
                $installed = Invoke-Adb -Arguments @('-s', @($state.Devices)[$index].Serial, 'shell', "dumpsys package $($window.Badge.Package) | grep -E 'versionCode=|versionName='") -TimeoutSeconds 20
                if ($null -eq $state.Install) { return }
                $window.Installed = ConvertFrom-InstalledPackage -Text $installed.Output
            }
        }
        Update-InstallWindow
    }

    function Open-InstallWindow {
        param([string]$ApkPath = '')

        if ($null -eq $state.Install) {
            $state.Install = New-InstallWindow
        }
        $window = $state.Install
        if (-not $window.Form.Visible) {
            Move-OverToolWindow -Child $window.Form
            $window.Form.Show()
            Update-InstallLayout
        }
        if ($window.Form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) {
            $window.Form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        }
        $window.Form.Activate()
        Update-InstallWindow
        if ($ApkPath) { Set-InstallApk -ApkPath $ApkPath }
    }

    function Invoke-ApkInstall {
        $window = $state.Install
        if ($null -eq $window -or $window.Busy -or $null -eq $window.Apk) { return }
        $device = Get-UsableDevice -Title $T.ApkTitle
        if ($null -eq $device) {
            Write-Result -Title $T.ApkTitle -Lines @($statusLabel.Text.TrimStart([char]0x25CF, ' ')) -Success $false -Summary '' -Box $window.Result -NoStatus
            return
        }
        if (-not (Test-Path -LiteralPath $window.Apk -PathType Leaf)) {
            Write-Result -Title $T.ApkTitle -Lines @(($T.ApkMissingFile -f $window.Apk)) -Success $false -Summary ($T.ApkMissingFile -f $window.Apk)
            Write-Result -Title $T.ApkTitle -Lines @(($T.ApkMissingFile -f $window.Apk)) -Success $false -Summary '' -Box $window.Result -NoStatus
            return
        }
        $flags = Get-InstallFlags
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.LabelPhone -Value (Get-DeviceLabel -Device $device)))
        $lines.Add((New-ResultLine -Label $T.LabelFile -Value $window.Apk -Style Code))
        if ($null -ne $window.Badge -and $window.Badge.Package) {
            $lines.Add((New-ResultLine -Label $T.LabelApp -Value ($T.ApkAppValue -f $window.Badge.Package, $window.Badge.VersionName, $window.Badge.VersionCode) -Style Code))
        }
        $clear = $flags.Contains('c')
        $parts = @($flags.ToCharArray() | Where-Object { -not ($_ -eq 'r' -and $clear) } | ForEach-Object { if ($_ -eq 'c') { $T.ApkOptionClear } else { '-' + $_ } })
        $options = if ($parts.Count) { $parts -join ' ' } else { $T.ApkNoOptions }
        if ($clear -and -not ($null -ne $window.Badge -and (Test-AndroidPackageName -Name $window.Badge.Package))) {
            # Uninstalling needs the package name, which comes from aapt.
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.ApkClearNoPackage -Style Error))
            Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $false -Summary $T.ApkClearNoPackage
            Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $false -Summary '' -Box $window.Result -NoStatus
            return
        }
        $lines.Add((New-ResultLine -Label $T.ApkLabelOptions -Value $options -Style Code))

        $window.Busy = $true
        Update-InstallWindow
        $window.Form.UseWaitCursor = $true
        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        $stopped = $null
        $cleared = $false
        $result = $null
        try {
            if ($clear) {
                # Clearing the data: the old version is uninstalled first, which deletes everything the app stored.
                # That cannot be undone, so it is confirmed first, naming the app and the version on the phone.
                $package = $window.Badge.Package
                $query = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', "dumpsys package $package | grep -E 'versionCode=|versionName='") -TimeoutSeconds 20
                $current = ConvertFrom-InstalledPackage -Text $query.Output
                if ($null -eq $current) {
                    $lines.Add((New-ResultLine -Label $T.ApkLabelUninstall -Value $T.ApkNothingToUninstall))
                    $window.Installed = $null
                }
                else {
                    $name = if ($window.Badge.Label) { $window.Badge.Label } else { $package }
                    $answer = [System.Windows.Forms.MessageBox]::Show($window.Form, ($T.ApkClearConfirm -f $name, $package, $current.VersionName, $current.VersionCode), $T.ApkClearTitle, [System.Windows.Forms.MessageBoxButtons]::YesNo, [System.Windows.Forms.MessageBoxIcon]::Warning, [System.Windows.Forms.MessageBoxDefaultButton]::Button2)
                    if ($answer -ne [System.Windows.Forms.DialogResult]::Yes) {
                        $stopped = 'Cancelled'
                    }
                    else {
                        $window.Install.Text = $T.ApkUninstalling
                        Set-Status -Text $T.ApkUninstalling
                        $removal = Invoke-Adb -Arguments @('-s', $device.Serial, 'uninstall', $package) -TimeoutSeconds 120
                        $removed = if ($removal.TimedOut) { [pscustomobject]@{ Result = 'Failed'; Code = 'TIMEOUT'; Message = ($T.TimedOut -f $removal.TimeoutSeconds) } } else { ConvertFrom-UninstallOutput -Text ($removal.Output + "`n" + $removal.Error) -ExitCode $removal.ExitCode }
                        if ($removed.Result -eq 'Failed') {
                            $known = $T.UninstallErrors.PSObject.Properties[$removed.Code]
                            $explain = if ($null -ne $known) { $known.Value } else { @($T.UninstallErrorUnknown, $T.ApkErrorUnknownHint) }
                            $lines.Add((New-ResultLine -Label $T.LabelResult -Value ($T.ApkUninstallFailed -f $explain[0]) -Style Error))
                            $lines.Add((New-ResultLine -Label $T.ApkLabelHint -Value $explain[1]))
                            $lines.Add((New-ResultLine -Label $T.ApkLabelCode -Value $removed.Code -Style Code))
                            $lines.Add((New-ResultLine -Label $T.ApkLabelEnglish -Value $removed.Message -Style Code))
                            $stopped = 'Failed'
                        }
                        elseif ($removed.Result -eq 'Removed') {
                            $lines.Add((New-ResultLine -Label $T.ApkLabelUninstall -Value ($T.ApkUninstalled -f $current.VersionName, $current.VersionCode)))
                            $window.Installed = $null
                            $cleared = $true
                        }
                        else {
                            $lines.Add((New-ResultLine -Label $T.ApkLabelUninstall -Value $T.ApkNothingToUninstall))
                        }
                    }
                }
            }
            if ($null -eq $stopped) {
                $window.Install.Text = $T.ApkInstalling
                Set-Status -Text $T.ApkInstallingStatus
                $result = Invoke-Adb -Arguments (@('-s', $device.Serial) + (Get-InstallArguments -Flags $flags -ApkPath $window.Apk)) -TimeoutSeconds 600
            }
        }
        finally {
            if ($null -ne $state.Install) {
                $window.Busy = $false
                $window.Form.UseWaitCursor = $false
                $window.Install.Text = $T.ApkInstall
            }
        }
        if ($null -eq $state.Install) { return }
        if ($stopped -eq 'Cancelled') {
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.ApkClearCancelled -Style Muted))
            Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $false -Summary $T.ApkClearCancelled -Word $T.Cancelled
            Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $false -Summary '' -Word $T.Cancelled -Box $window.Result -NoStatus
            Update-InstallWindow
            return
        }
        if ($stopped -eq 'Failed') {
            $summary = $lines[$lines.Count - 4].Value
            Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $false -Summary $summary
            Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $false -Summary $summary -Box $window.Result -NoStatus
            Update-InstallWindow
            return
        }
        $seconds = $watch.Elapsed.TotalSeconds.ToString('0.0')
        $outcome = if ($result.TimedOut) { [pscustomobject]@{ Success = $false; Code = 'TIMEOUT'; Message = ($T.TimedOut -f $result.TimeoutSeconds) } } else { ConvertFrom-InstallOutput -Text ($result.Output + "`n" + $result.Error) -ExitCode $result.ExitCode }

        if ($outcome.Success) {
            $before = $window.Installed
            $summary = if ($cleared) { $T.ApkFreshAfterClear } elseif ($null -ne $before) { $T.ApkUpdated -f $before.VersionName, $before.VersionCode } else { $T.ApkInstalledNew }
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Strong))
            $lines.Add((New-ResultLine -Label $T.ApkLabelTime -Value ($T.ApkSeconds -f $seconds)))
            $lines.Add((New-ResultLine -Label $T.ApkLabelEnglish -Value $outcome.Message -Style Muted))
        }
        else {
            # A plain explanation and what to do, then Android's own error name and English message.
            $known = $T.ApkErrors.PSObject.Properties[$outcome.Code]
            $explain = if ($null -ne $known) { $known.Value } else { @(($T.ApkErrorUnknown -f $outcome.Code), $T.ApkErrorUnknownHint) }
            $summary = $T.ApkFailed -f $explain[0]
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Error))
            $lines.Add((New-ResultLine -Label $T.ApkLabelHint -Value $explain[1]))
            $lines.Add((New-ResultLine -Label $T.ApkLabelCode -Value $outcome.Code -Style Code))
            $lines.Add((New-ResultLine -Label $T.ApkLabelEnglish -Value $outcome.Message -Style Code))
        }
        Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $outcome.Success -Summary $summary
        Write-Result -Title $T.ApkTitle -Lines $lines.ToArray() -Success $outcome.Success -Summary $summary -Box $window.Result -NoStatus
        # The phone now has a new version: read it again for the next install.
        if ($outcome.Success -and $null -ne $window.Badge -and $window.Badge.Package) {
            $installed = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', "dumpsys package $($window.Badge.Package) | grep -E 'versionCode=|versionName='") -TimeoutSeconds 20
            if ($null -ne $state.Install) { $window.Installed = ConvertFrom-InstalledPackage -Text $installed.Output }
        }
        Update-InstallWindow
    }

    # ---------------- Task stacks ----------------

    $stackLayout = [pscustomobject]@{ CardWidth = 420; Header = 72; Block = 48; Gap = 6; ContainerLeft = 66 }

    function Get-TaskCardHeight {
        param([int]$Count)

        return $stackLayout.Header + 10 + $Count * ($stackLayout.Block + $stackLayout.Gap) - $stackLayout.Gap + 10 + 18
    }

    function Add-Pill {
        param($Graphics, [string]$Text, [int]$X, [int]$Y, [System.Drawing.Color]$Fill, [System.Drawing.Color]$Color, [switch]$AlignRight)

        $size = [System.Windows.Forms.TextRenderer]::MeasureText($Text, $fonts.Badge)
        $width = $size.Width + 8
        $left = if ($AlignRight) { $X - $width } else { $X }
        $path = New-RoundedPath -X $left -Y $Y -Width $width -Height 20 -Radius 10
        $brush = New-Object System.Drawing.SolidBrush($Fill)
        try {
            $Graphics.FillPath($brush, $path)
            [System.Windows.Forms.TextRenderer]::DrawText($Graphics, $Text, $fonts.Badge, [System.Drawing.Rectangle]::new($left, $Y, $width, 20), $Color, [System.Windows.Forms.TextFormatFlags]'HorizontalCenter, VerticalCenter, NoPadding')
        }
        finally {
            $brush.Dispose()
            $path.Dispose()
        }
        return $width
    }

    $taskCardPaint = {
        param($sender, $eventArgs)

        $task = $sender.Tag
        $graphics = $eventArgs.Graphics
        $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.Clear($theme.Page)
        $width = $sender.Width
        $height = $sender.Height
        $line = [System.Windows.Forms.TextFormatFlags]'Left, VerticalCenter, EndEllipsis, NoPadding, NoPrefix'

        # The card; the task on screen gets a blue edge.
        $card = New-RoundedPath -X 0.5 -Y 0.5 -Width ($width - 1.5) -Height ($height - 1.5) -Radius 12
        $cardPen = New-Object System.Drawing.Pen($(if ($task.Visible) { $theme.Accent } else { $theme.Border }), $(if ($task.Visible) { 2 } else { 1 }))
        try {
            $graphics.FillPath([System.Drawing.Brushes]::White, $card)
            $graphics.DrawPath($cardPen, $card)
        }
        finally {
            $cardPen.Dispose()
            $card.Dispose()
        }

        # Heading: task id and size, then the app with a badge for foreground, home or recents.
        [System.Windows.Forms.TextRenderer]::DrawText($graphics, ('#' + $task.Id + '   ' + ($T.TaskCount -f $task.Activities.Count)), $fonts.ResultSmall, [System.Drawing.Rectangle]::new(16, 10, $width - 32, 20), $theme.Muted, $line)
        $badgeWidth = 0
        if ($task.Visible) { $badgeWidth = Add-Pill -Graphics $graphics -Text $T.TaskVisible -X ($width - 16) -Y 34 -Fill $theme.Accent -Color ([System.Drawing.Color]::White) -AlignRight }
        elseif ($task.Type -eq 'home') { $badgeWidth = Add-Pill -Graphics $graphics -Text $T.TaskHome -X ($width - 16) -Y 34 -Fill $theme.Page -Color $theme.Muted -AlignRight }
        elseif ($task.Type -eq 'recents') { $badgeWidth = Add-Pill -Graphics $graphics -Text $T.TaskRecents -X ($width - 16) -Y 34 -Fill $theme.Page -Color $theme.Muted -AlignRight }
        [System.Windows.Forms.TextRenderer]::DrawText($graphics, $task.Affinity, $fonts.TileTitle, [System.Drawing.Rectangle]::new(16, 32, $width - 32 - $badgeWidth - 8, 24), $theme.Text, $line)

        # The stack: an open-top container with the activities stacked inside, the top of the stack first.
        $left = $stackLayout.ContainerLeft
        $right = $width - 18
        $top = $stackLayout.Header
        $count = $task.Activities.Count
        $bottom = $top + 10 + $count * ($stackLayout.Block + $stackLayout.Gap) - $stackLayout.Gap + 10
        $container = New-Object System.Drawing.Drawing2D.GraphicsPath
        $container.AddLine($left, $top, $left, $bottom - 10)
        $container.AddArc($left, $bottom - 20, 20, 20, 180, -90)
        $container.AddLine($left + 10, $bottom, $right - 10, $bottom)
        $container.AddArc($right - 20, $bottom - 20, 20, 20, 90, -90)
        $container.AddLine($right, $bottom - 10, $right, $top)
        $containerPen = New-Object System.Drawing.Pen($theme.AccentBorder, 2)
        try {
            $graphics.DrawPath($containerPen, $container)
        }
        finally {
            $containerPen.Dispose()
            $container.Dispose()
        }

        $blockLeft = $left + 9
        $blockWidth = $right - $left - 18
        for ($i = 0; $i -lt $count; $i++) {
            $entry = $task.Activities[$i]
            $y = $top + 10 + $i * ($stackLayout.Block + $stackLayout.Gap)
            $block = New-RoundedPath -X $blockLeft -Y $y -Width $blockWidth -Height $stackLayout.Block -Radius 8
            $fill = New-Object System.Drawing.SolidBrush($(if ($entry.Resumed) { $theme.Accent } else { [System.Drawing.Color]::FromArgb(246, 248, 252) }))
            $edge = New-Object System.Drawing.Pen($(if ($entry.Resumed) { $theme.AccentDark } else { $theme.Border }))
            try {
                $graphics.FillPath($fill, $block)
                $graphics.DrawPath($edge, $block)
            }
            finally {
                $edge.Dispose()
                $fill.Dispose()
                $block.Dispose()
            }
            $nameColor = if ($entry.Resumed) { [System.Drawing.Color]::White } else { $theme.Text }
            $classColor = if ($entry.Resumed) { [System.Drawing.Color]::FromArgb(219, 234, 254) } else { $theme.Muted }
            [System.Windows.Forms.TextRenderer]::DrawText($graphics, $entry.ShortName, $fonts.StackName, [System.Drawing.Rectangle]::new($blockLeft + 12, $y + 5, $blockWidth - 24, 20), $nameColor, $line)
            [System.Windows.Forms.TextRenderer]::DrawText($graphics, $entry.ClassName, $fonts.StackClass, [System.Drawing.Rectangle]::new($blockLeft + 12, $y + 26, $blockWidth - 24, 17), $classColor, $line)
        }

        # "Top" beside the first block and "bottom" beside the last, joined by a line along the stack.
        $firstY = $top + 10
        $lastY = $top + 10 + ($count - 1) * ($stackLayout.Block + $stackLayout.Gap)
        $topLabelY = if ($count -eq 1) { $firstY + 2 } else { $firstY + 14 }
        $bottomLabelY = if ($count -eq 1) { $lastY + $stackLayout.Block - 22 } else { $lastY + 14 }
        if ($bottomLabelY - $topLabelY -gt 24) {
            $guide = New-Object System.Drawing.Pen($theme.Border, 2)
            $guide.DashStyle = [System.Drawing.Drawing2D.DashStyle]::Dot
            try { $graphics.DrawLine($guide, 36, $topLabelY + 22, 36, $bottomLabelY - 2) } finally { $guide.Dispose() }
        }
        [void](Add-Pill -Graphics $graphics -Text $T.TaskTop -X 14 -Y $topLabelY -Fill $theme.AccentSoft -Color $theme.Accent)
        [void](Add-Pill -Graphics $graphics -Text $T.TaskBottom -X 14 -Y $bottomLabelY -Fill $theme.Page -Color $theme.Muted)
    }

    function New-TaskWindow {
        $taskForm = New-Object System.Windows.Forms.Form
        $taskForm.Font = $fonts.Body
        $taskForm.BackColor = $theme.Page
        $taskForm.ForeColor = $theme.Text
        $taskForm.MinimumSize = New-Object System.Drawing.Size(520, 420)
        $taskForm.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $taskForm.Icon = $form.Icon

        $summary = New-Object System.Windows.Forms.Label
        $summary.ForeColor = $theme.Muted
        $summary.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $summary.AutoEllipsis = $true
        $refresh = New-SmallButton -Text $T.Refresh
        $board = New-Object System.Windows.Forms.FlowLayoutPanel
        $board.AutoScroll = $true
        $board.WrapContents = $true
        $board.BackColor = $theme.Page
        $doubleBuffered.SetValue($board, $true, $null)
        $taskStatus = New-Object System.Windows.Forms.Label
        $taskStatus.ForeColor = $theme.Muted
        $taskStatus.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $taskStatus.AutoEllipsis = $true
        $tips = New-Object System.Windows.Forms.ToolTip

        $taskForm.Controls.AddRange([System.Windows.Forms.Control[]]@($summary, $refresh, $board, $taskStatus))
        $window = [pscustomobject]@{ Form = $taskForm; Summary = $summary; Refresh = $refresh; Board = $board; Status = $taskStatus; Tips = $tips; Device = $null; Busy = $false }
        $taskForm.Add_Resize({ Update-TaskWindowLayout })
        $refresh.Add_Click({ [void](Update-TaskWindow) })
        $board.Add_MouseEnter({ $state.Tasks.Board.Focus() })
        $taskForm.Add_KeyDown({ param($sender, $eventArgs) if ($eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::F5) { [void](Update-TaskWindow) } })
        $taskForm.KeyPreview = $true
        $taskForm.Add_FormClosed({
            $state.Tasks.Tips.Dispose()
            $state.Tasks = $null
        })
        return $window
    }

    function Update-TaskWindowLayout {
        $window = $state.Tasks
        if ($null -eq $window) { return }
        $width = $window.Form.ClientSize.Width
        $height = $window.Form.ClientSize.Height
        $pad = 16
        $window.Refresh.SetBounds($width - $pad - 86, 14, 86, 32)
        $window.Summary.SetBounds($pad, 14, [Math]::Max(60, $width - 2 * $pad - 96), 32)
        $window.Board.SetBounds($pad, 58, $width - $pad, [Math]::Max(60, $height - 58 - 40))
        $window.Status.SetBounds($pad, $height - 34, $width - 2 * $pad, 26)
    }

    function Update-TaskWindow {
        # Reads the task stacks of the window's phone again and redraws them. Returns how many there are.
        $window = $state.Tasks
        if ($null -eq $window -or $window.Busy) { return [pscustomobject]@{ Count = 0; Error = '' } }
        $window.Busy = $true
        $window.Refresh.Enabled = $false
        $window.Form.UseWaitCursor = $true
        try {
            $window.Status.ForeColor = $theme.Muted
            $window.Status.Text = $T.TaskLoading
            $window.Status.Refresh()
            $result = Invoke-Adb -Arguments @('-s', $window.Device.Serial, 'shell', "dumpsys activity activities | grep -E 'ResumedActivity|Task\{|TaskRecord\{|Hist +#'") -TimeoutSeconds 20
            if ($null -eq $state.Tasks) { return [pscustomobject]@{ Count = 0; Error = '' } }
            if (Test-AdbFailed -Result $result) {
                $message = Get-AdbFailureText -Result $result
                $window.Status.ForeColor = $theme.Error
                $window.Status.Text = $message
                return [pscustomobject]@{ Count = 0; Error = $message }
            }
            $tasks = @(ConvertFrom-TaskDump -Text $result.Output)

            $window.Board.SuspendLayout()
            foreach ($old in @($window.Board.Controls)) { $old.Dispose() }
            $window.Board.Controls.Clear()
            foreach ($task in $tasks) {
                $card = New-Object System.Windows.Forms.Panel
                $card.Size = New-Object System.Drawing.Size($stackLayout.CardWidth, (Get-TaskCardHeight -Count $task.Activities.Count))
                $card.Margin = New-Object System.Windows.Forms.Padding(0, 0, 16, 16)
                $card.Tag = $task
                $doubleBuffered.SetValue($card, $true, $null)
                $card.Add_Paint($taskCardPaint)
                # Long class names are cut on the card; hovering shows them in full.
                $names = New-Object System.Collections.Generic.List[string]
                foreach ($entry in $task.Activities) { $names.Add([string]$entry.ClassName) }
                [string]$tip = [string]::Join([Environment]::NewLine, $names.ToArray())
                $window.Tips.SetToolTip([System.Windows.Forms.Control]$card, $tip)
                $window.Board.Controls.Add($card)
            }
            $window.Board.ResumeLayout()

            $window.Summary.Text = $T.TaskSummary -f $tasks.Count
            if ($tasks.Count -eq 0) {
                $window.Status.ForeColor = $theme.Error
                $window.Status.Text = $T.TaskNone
                return [pscustomobject]@{ Count = 0; Error = $T.TaskNone }
            }
            $window.Status.Text = $T.TaskUpdated -f (Get-Date -Format 'HH:mm:ss')
            return [pscustomobject]@{ Count = $tasks.Count; Error = '' }
        }
        finally {
            if ($null -ne $state.Tasks) {
                $window.Busy = $false
                $window.Refresh.Enabled = $true
                $window.Form.UseWaitCursor = $false
            }
        }
    }

    function Open-TaskWindow {
        $device = Get-UsableDevice -Title $T.TaskStacks
        if ($null -eq $device) {
            return
        }
        if ($null -eq $state.Tasks) {
            $state.Tasks = New-TaskWindow
        }
        $window = $state.Tasks
        $label = Get-DeviceLabel -Device $device
        $window.Device = $device
        $window.Form.Text = $T.TaskWindowTitle -f $label
        if (-not $window.Form.Visible) {
            # Room for three stacks side by side where the screen allows, centred on the tool window's screen.
            $area = [System.Windows.Forms.Screen]::FromControl($form).WorkingArea
            $window.Form.Size = New-Object System.Drawing.Size([Math]::Min(1400, $area.Width - 40), [Math]::Min(900, $area.Height - 40))
            $window.Form.Location = New-Object System.Drawing.Point(($area.Left + [int](($area.Width - $window.Form.Width) / 2)), ($area.Top + [int](($area.Height - $window.Form.Height) / 2)))
            $window.Form.Show()
            Update-TaskWindowLayout
        }
        if ($window.Form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) {
            $window.Form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        }
        $window.Form.Activate()
        $outcome = Update-TaskWindow
        $lines = @((New-ResultLine -Label $T.LabelPhone -Value $label))
        if ($outcome.Error) {
            $lines += New-ResultLine -Label $T.LabelResult -Value $outcome.Error -Style Error
            Write-Result -Title $T.TaskStacks -Lines $lines -Success $false -Summary $outcome.Error
            return
        }
        $message = $T.TaskOpened -f $outcome.Count
        $lines += New-ResultLine -Label $T.LabelResult -Value $message
        Write-Result -Title $T.TaskStacks -Lines $lines -Success $true -Summary $message
    }

    # ---------------- Installer and evchargo accounts ----------------

    # In the order of the app box. The device id is the one of the script this came from (delete-account.js), so a
    # server that already trusts that "device" does not ask for an email code again.
    $accountApps = @('installer', 'evchargo')
    $evchargoDeviceId = 'evchargo-delete-account-tool'

    function New-DangerButton {
        param([string]$Text)

        # Red, for the one step that cannot be undone.
        $button = New-SmallButton -Text $Text
        $button.BackColor = $theme.Error
        $button.ForeColor = [System.Drawing.Color]::White
        $button.FlatAppearance.BorderSize = 0
        $button.FlatAppearance.MouseOverBackColor = [System.Drawing.Color]::FromArgb(185, 28, 28)
        $button.FlatAppearance.MouseDownBackColor = [System.Drawing.Color]::FromArgb(153, 27, 27)
        $button.Add_EnabledChanged({
            param($sender, $eventArgs)
            $sender.BackColor = if ($sender.Enabled) { $theme.Error } else { [System.Drawing.Color]::FromArgb(252, 165, 165) }
        })
        return $button
    }

    function New-FieldLabel {
        param([string]$Text)

        $label = New-Object System.Windows.Forms.Label
        $label.Text = $Text
        $label.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        return $label
    }

    function Show-TextPrompt {
        param([string]$Title, [string]$Text, $Owner)

        # A small question with one input box over the owner window. Returns what was typed, or $null when cancelled.
        $dialog = New-Object System.Windows.Forms.Form
        try {
            $dialog.Text = $Title
            $dialog.Font = $fonts.Body
            $dialog.BackColor = $theme.Page
            $dialog.ForeColor = $theme.Text
            $dialog.Icon = $form.Icon
            $dialog.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedDialog
            $dialog.MinimizeBox = $false
            $dialog.MaximizeBox = $false
            $dialog.ShowInTaskbar = $false
            $dialog.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterParent
            $label = New-Object System.Windows.Forms.Label
            $label.Text = $Text
            $label.UseMnemonic = $false
            $wrap = [System.Windows.Forms.TextFormatFlags]::WordBreak -bor [System.Windows.Forms.TextFormatFlags]::TextBoxControl
            $textHeight = [System.Windows.Forms.TextRenderer]::MeasureText($Text, $fonts.Body, (New-Object System.Drawing.Size(384, 2000)), $wrap).Height + 8
            $label.SetBounds(18, 16, 384, $textHeight)
            $field = New-InputField
            $field.Frame.SetBounds(18, 24 + $textHeight, 384, 32)
            $okButton = New-PrimaryButton -Text $T.AccountOk
            $okButton.SetBounds(202, 72 + $textHeight, 96, 32)
            $okButton.DialogResult = [System.Windows.Forms.DialogResult]::OK
            $cancelButton = New-SmallButton -Text $T.AccountCancel
            $cancelButton.SetBounds(306, 72 + $textHeight, 96, 32)
            $cancelButton.DialogResult = [System.Windows.Forms.DialogResult]::Cancel
            $dialog.ClientSize = New-Object System.Drawing.Size(420, (120 + $textHeight))
            $dialog.Controls.AddRange([System.Windows.Forms.Control[]]@($label, $field.Frame, $okButton, $cancelButton))
            $dialog.AcceptButton = $okButton
            $dialog.CancelButton = $cancelButton
            $dialog.ActiveControl = $field.Box
            if ($dialog.ShowDialog($Owner) -ne [System.Windows.Forms.DialogResult]::OK) { return $null }
            return $field.Box.Text.Trim()
        }
        finally {
            $dialog.Dispose()
        }
    }

    function Invoke-AccountRequest {
        param(
            # 'installer' or 'evchargo': whose headers the request carries.
            [string]$App,
            [string]$Method,
            [string]$Url,
            # Form fields, sent as application/x-www-form-urlencoded.
            $Form = $null,
            # Or a JSON body.
            [string]$Json = '',
            [string]$Token = '',
            [int]$TimeoutSeconds = 30
        )

        # Sent in the background while the window keeps responding, like adb. A reply with any HTTP status
        # comes back as Status and Text; Error is set only when no reply arrived.
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        $client = New-Object System.Net.Http.HttpClient
        $client.Timeout = [TimeSpan]::FromSeconds($TimeoutSeconds)
        $request = New-Object System.Net.Http.HttpRequestMessage([System.Net.Http.HttpMethod]::new($Method), $Url)
        try {
            $headers = Get-AccountApiHeaders -App $App
            foreach ($name in $headers.Keys) {
                [void]$request.Headers.TryAddWithoutValidation($name, [string]$headers[$name])
            }
            if ($Token) {
                [void]$request.Headers.TryAddWithoutValidation('satoken', $Token)
            }
            if ($null -ne $Form) {
                $pairs = New-Object 'System.Collections.Generic.Dictionary[string,string]'
                foreach ($name in $Form.Keys) { $pairs[$name] = [string]$Form[$name] }
                $request.Content = [System.Net.Http.FormUrlEncodedContent]::new($pairs)
            }
            elseif ($Json) {
                $request.Content = [System.Net.Http.StringContent]::new($Json, [Text.Encoding]::UTF8, 'application/json')
            }
            $send = $client.SendAsync($request)
            while (-not $send.IsCompleted) {
                if ($state.Closing) { $client.CancelPendingRequests() }
                [System.Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 20
            }
            if ($send.IsCanceled) {
                return [pscustomobject]@{ Status = 0; Text = ''; Error = ($T.TimedOut -f $TimeoutSeconds) }
            }
            if ($send.IsFaulted) {
                return [pscustomobject]@{ Status = 0; Text = ''; Error = $send.Exception.GetBaseException().Message }
            }
            $response = $send.Result
            try {
                $read = $response.Content.ReadAsStringAsync()
                while (-not $read.IsCompleted) {
                    [System.Windows.Forms.Application]::DoEvents()
                    Start-Sleep -Milliseconds 20
                }
                $text = if ($read.IsFaulted -or $read.IsCanceled) { '' } else { [string]$read.Result }
                return [pscustomobject]@{ Status = [int]$response.StatusCode; Text = $text; Error = '' }
            }
            finally {
                $response.Dispose()
            }
        }
        finally {
            $request.Dispose()
            $client.Dispose()
        }
    }

    function Send-AccountRequest {
        param([string]$App, [string]$Method, [string]$Url, $Form = $null, [string]$Json = '', [string]$Token = '')

        # The server's reply, read; Error says why there was none.
        try {
            $response = Invoke-AccountRequest -App $App -Method $Method -Url $Url -Form $Form -Json $Json -Token $Token
        }
        catch {
            $response = [pscustomobject]@{ Status = 0; Text = ''; Error = $_.Exception.Message }
        }
        $reply = ConvertFrom-InstallerResponse -Text $response.Text -StatusCode $response.Status
        $reply | Add-Member -NotePropertyName Error -NotePropertyValue ([string]$response.Error)
        return $reply
    }

    function Get-AccountReason {
        param($Reply)

        # Why a request did not work, in a few words.
        if ($Reply.Error) { return $T.AccountRequestFailed -f $Reply.Error }
        if ($Reply.Message) { return $Reply.Message }
        return $T.AccountNoMessage
    }

    function Get-AccountAppName {
        param([string]$App)

        if ($App -eq 'evchargo') { return [string]$T.AccountAppEvchargo }
        return [string]$T.AccountAppInstaller
    }

    function Get-AccountSettingName {
        param([string]$App, [string]$Name)

        if ($App -eq 'evchargo') { return 'Evchargo' + $Name }
        return 'Installer' + $Name
    }

    function New-AccountWindow {
        $accountForm = New-Object System.Windows.Forms.Form
        $accountForm.Text = $T.AccountTitle
        $accountForm.Font = $fonts.Body
        $accountForm.BackColor = $theme.Page
        $accountForm.ForeColor = $theme.Text
        $accountForm.ClientSize = New-Object System.Drawing.Size(580, 684)
        $accountForm.MinimumSize = New-Object System.Drawing.Size(500, 604)
        $accountForm.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $accountForm.Icon = $form.Icon

        # Which app's account: each app has its own servers, encryption, remembered account and phone log.
        $appLabel = New-FieldLabel -Text $T.AccountApp
        $appBox = New-Object System.Windows.Forms.ComboBox
        $appBox.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
        $appBox.FlatStyle = [System.Windows.Forms.FlatStyle]::Flat
        $appBox.BackColor = $theme.Card
        $appBox.Font = $fonts.Body
        [void]$appBox.Items.AddRange([object[]]@($T.AccountAppInstaller, $T.AccountAppEvchargo))
        $appBox.SelectedIndex = [Math]::Max(0, [Array]::IndexOf($accountApps, [string]$settings.AccountApp))
        $envLabel = New-FieldLabel -Text $T.AccountEnv
        $envBox = New-Object System.Windows.Forms.ComboBox
        $envBox.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
        $envBox.FlatStyle = [System.Windows.Forms.FlatStyle]::Flat
        $envBox.BackColor = $theme.Card
        $envBox.Font = $fonts.Body

        $hostLabel = New-Object System.Windows.Forms.Label
        $hostLabel.Font = $fonts.ResultCode
        $hostLabel.ForeColor = $theme.Muted
        $hostLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft
        $hostLabel.AutoEllipsis = $true

        $loginCaption = New-Caption -Text $T.AccountLoginGroup
        $emailLabel = New-FieldLabel -Text $T.AccountEmail
        $emailField = New-InputField

        $passwordLabel = New-FieldLabel -Text $T.AccountPassword
        $passwordField = New-InputField
        $passwordField.Box.UseSystemPasswordChar = $true

        $loginButton = New-PrimaryButton -Text $T.AccountLogin
        $remember = New-Object System.Windows.Forms.Label
        $remember.Text = $T.AccountRemember
        $remember.Font = $fonts.TileHint
        $remember.ForeColor = $theme.Muted
        $remember.AutoEllipsis = $true

        $tokenCaption = New-Caption -Text $T.AccountTokenGroup
        $tokenLabel = New-FieldLabel -Text $T.AccountToken
        $tokenField = New-InputField
        $readButton = New-SmallButton -Text $T.AccountReadPhone
        $tips = New-Object System.Windows.Forms.ToolTip
        $readTip = [string]$T.AccountReadTip
        $tips.SetToolTip($readButton, $readTip)
        $whoLabel = New-Object System.Windows.Forms.Label
        $whoLabel.AutoEllipsis = $true
        $whoLabel.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft

        $deleteButton = New-DangerButton -Text $T.AccountDelete
        $deleteButton.Font = $fonts.TileTitle
        # Only for evchargo: an account that still has chargers or LBCs bound cannot be deregistered.
        $unbindButton = New-SmallButton -Text $T.AccountUnbind
        $unbindButton.Font = $fonts.TileTitle
        $unbindTip = [string]$T.AccountUnbindTip
        $tips.SetToolTip($unbindButton, $unbindTip)
        $result = New-FramedRichText

        $accountForm.Controls.AddRange([System.Windows.Forms.Control[]]@(
            $unbindButton, $appLabel, $appBox, $envLabel, $envBox, $hostLabel,
            $loginCaption, $emailLabel, $emailField.Frame, $passwordLabel, $passwordField.Frame, $loginButton, $remember,
            $tokenCaption, $tokenLabel, $tokenField.Frame, $readButton, $whoLabel,
            $deleteButton, $result.Frame
        ))
        $window = [pscustomobject]@{
            Form = $accountForm; AppLabel = $appLabel; AppBox = $appBox; EnvLabel = $envLabel; Env = $envBox; HostLabel = $hostLabel
            # The chosen app ('installer' or 'evchargo'); Changing while the fields are being filled for it.
            App = $accountApps[$appBox.SelectedIndex]; Changing = $false
            LoginCaption = $loginCaption; EmailLabel = $emailLabel; Email = $emailField; PasswordLabel = $passwordLabel; Password = $passwordField; Login = $loginButton; Remember = $remember
            TokenCaption = $tokenCaption; TokenLabel = $tokenLabel; Token = $tokenField; Read = $readButton; Who = $whoLabel
            Delete = $deleteButton; Unbind = $unbindButton; Result = $result.Box; Tips = $tips
            # The account the token in the box belongs to (Token, Text and Email), when it came from signing in or the phone.
            Known = $null
            Busy = $false
        }

        $appBox.Add_SelectedIndexChanged({
            if ($null -eq $state.Account) { return }
            $state.Account.App = $accountApps[$state.Account.AppBox.SelectedIndex]
            $settings.AccountApp = $state.Account.App
            try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
            Reset-AccountFields -Window $state.Account
            Update-AccountLayout
            Update-AccountWindow
        })
        $envBox.Add_SelectedIndexChanged({
            if ($null -eq $state.Account -or $state.Account.Changing) { return }
            # The live server has to be chosen again each time; only the test servers are remembered.
            $chosen = [string]$state.Account.Env.SelectedItem
            if ($chosen -ne 'release') {
                $settings.(Get-AccountSettingName -App $state.Account.App -Name 'Env') = $chosen
                try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
            }
            Update-AccountWindow
        })
        $loginButton.Add_Click({ Invoke-AccountLogin })
        $enterSignsIn = {
            param($sender, $eventArgs)
            if ($eventArgs.KeyCode -eq [System.Windows.Forms.Keys]::Enter) {
                $eventArgs.SuppressKeyPress = $true
                Invoke-AccountLogin
            }
        }
        $emailField.Box.Add_KeyDown($enterSignsIn)
        $passwordField.Box.Add_KeyDown($enterSignsIn)
        $readButton.Add_Click({ Read-AccountToken })
        $deleteButton.Add_Click({ Invoke-AccountDelete })
        $unbindButton.Add_Click({ Invoke-AccountUnbind })
        $tokenField.Box.Add_TextChanged({ Update-AccountWindow })
        $accountForm.Add_Resize({ Update-AccountLayout })
        $accountForm.Add_FormClosed({
            if ($null -ne $state.Account) { $state.Account.Tips.Dispose() }
            $state.Account = $null
        })
        Reset-AccountFields -Window $window
        return $window
    }

    function Reset-AccountFields {
        param($Window)

        # The chosen app's servers and remembered account; a token or result of the other app does not stay.
        $Window.Changing = $true
        try {
            $Window.Env.Items.Clear()
            foreach ($name in (Get-AccountApiHosts -App $Window.App).Keys) { [void]$Window.Env.Items.Add($name) }
            $Window.Env.SelectedItem = [string]$settings.(Get-AccountSettingName -App $Window.App -Name 'Env')
            if ($Window.Env.SelectedIndex -lt 0) { $Window.Env.SelectedIndex = 0 }
            $Window.Email.Box.Text = [string]$settings.(Get-AccountSettingName -App $Window.App -Name 'Email')
            $Window.Password.Box.Text = Unprotect-DevToolsSecret -Text ([string]$settings.(Get-AccountSettingName -App $Window.App -Name 'Password'))
            $Window.Known = $null
            $Window.Token.Box.Text = ''
            $Window.Result.Clear()
        }
        finally {
            $Window.Changing = $false
        }
    }

    function Update-AccountLayout {
        $window = $state.Account
        if ($null -eq $window) { return }
        $width = $window.Form.ClientSize.Width
        $height = $window.Form.ClientSize.Height
        $pad = 18
        $inner = $width - 2 * $pad
        $labelWidth = 56
        $buttonWidth = 120
        $fieldLeft = $pad + $labelWidth
        $fieldWidth = $inner - $labelWidth
        $shortWidth = $fieldWidth - $buttonWidth - 10

        $window.AppLabel.SetBounds($pad, 14, $labelWidth, 30)
        $window.AppBox.SetBounds($fieldLeft, 17, 130, 26)
        $window.EnvLabel.SetBounds($fieldLeft + 154, 14, 44, 30)
        $window.Env.SetBounds($fieldLeft + 198, 17, 110, 26)
        $window.HostLabel.SetBounds($fieldLeft, 46, $fieldWidth, 24)

        $window.LoginCaption.SetBounds($pad, 84, $inner, 20)
        $window.EmailLabel.SetBounds($pad, 110, $labelWidth, 32)
        $window.Email.Frame.SetBounds($fieldLeft, 110, $fieldWidth, 32)
        $window.PasswordLabel.SetBounds($pad, 150, $labelWidth, 32)
        $window.Password.Frame.SetBounds($fieldLeft, 150, $shortWidth, 32)
        $window.Login.SetBounds($width - $pad - $buttonWidth, 150, $buttonWidth, 32)
        $window.Remember.SetBounds($fieldLeft, 186, $fieldWidth, 20)

        $window.TokenCaption.SetBounds($pad, 220, $inner, 20)
        $window.TokenLabel.SetBounds($pad, 246, $labelWidth, 32)
        $window.Token.Frame.SetBounds($fieldLeft, 246, $shortWidth, 32)
        $window.Read.SetBounds($width - $pad - $buttonWidth, 246, $buttonWidth, 32)
        $window.Who.SetBounds($fieldLeft, 282, $fieldWidth, 24)

        $window.Unbind.Visible = $window.App -eq 'evchargo'
        $unbindWidth = if ($window.App -eq 'evchargo') { 150 } else { 0 }
        $window.Unbind.SetBounds($pad, 318, 140, 44)
        $window.Delete.SetBounds($pad + $unbindWidth, 318, $inner - $unbindWidth, 44)
        $window.Result.Parent.Parent.SetBounds($pad, 378, $inner, [Math]::Max(80, $height - 378 - $pad))
    }
    function Update-AccountWindow {
        # The server address, whose account the token belongs to, and which buttons can be used now.
        $window = $state.Account
        if ($null -eq $window -or $window.Changing) { return }
        $envName = [string]$window.Env.SelectedItem
        $server = [string](Get-AccountApiHosts -App $window.App)[$envName]
        $live = $envName -eq 'release'
        $window.HostLabel.ForeColor = if ($live) { $theme.Error } else { $theme.Muted }
        $window.HostLabel.Text = if ($live) { $T.AccountLive -f $server } else { $server }
        $token = $window.Token.Box.Text.Trim()
        if (-not $token) {
            $window.Who.ForeColor = $theme.Muted
            $window.Who.Text = $T.AccountNone
        }
        elseif ($null -ne $window.Known -and $window.Known.Token -eq $token) {
            $window.Who.ForeColor = $theme.Text
            $window.Who.Text = $window.Known.Text
        }
        else {
            $window.Who.ForeColor = $theme.Muted
            $window.Who.Text = $T.AccountManual
        }
        $window.AppBox.Enabled = -not $window.Busy
        $window.Env.Enabled = -not $window.Busy
        $window.Login.Enabled = -not $window.Busy
        $window.Read.Enabled = -not $window.Busy
        $window.Delete.Enabled = -not $window.Busy -and [bool]$token
        $window.Unbind.Enabled = -not $window.Busy -and [bool]$token
    }

    function Write-AccountResult {
        param([object[]]$Lines, [bool]$Success, [string]$Summary, [string]$Word = '', [string]$Title = $T.AccountTitle)

        Write-Result -Title $Title -Lines $Lines -Success $Success -Summary $Summary -Word $Word
        if ($null -ne $state.Account) {
            Write-Result -Title $Title -Lines $Lines -Success $Success -Summary $Summary -Word $Word -Box $state.Account.Result -NoStatus
        }
    }

    function Add-AccountServerLines {
        param($Lines, $Answer)

        # The server's own code and reply, for when the reason is not clear.
        if ($Answer.Code) {
            $Lines.Add((New-ResultLine -Label $T.ApkLabelCode -Value $Answer.Code -Style Code))
        }
        if ($Answer.Raw) {
            $raw = if ($Answer.Raw.Length -gt 600) { $Answer.Raw.Substring(0, 600) + [char]0x2026 } else { $Answer.Raw }
            $Lines.Add((New-ResultLine -Label $T.AccountLabelServer -Value $raw -Style Muted))
        }
    }

    function Set-AccountBusy {
        param([bool]$Busy, $Button = $null, [string]$Text = '')

        $window = $state.Account
        if ($null -eq $window) { return }
        $window.Busy = $Busy
        $window.Form.UseWaitCursor = $Busy
        if ($null -ne $Button) { $Button.Text = $Text }
        if ($Busy) { Set-Status -Text $Text }
        Update-AccountWindow
    }

    function Confirm-EvchargoSignIn {
        param($Window, [string]$Server, [string]$Email, [string]$Code)

        # evchargo asks for a code sent by email after a long absence (80113) or on a device it does not know (80114),
        # as the app's own sign-in does. Returns the reply that carries the token, or why there is none (Failure).
        $failed = { param([string]$Text) [pscustomobject]@{ Ok = $false; Token = ''; Failure = $Text } }
        $eventType = if ($Code -eq '80113') { 'LONG_TERM_INACTIVITY' } else { 'UNRECOGNIZED_DEVICE' }
        $reason = if ($Code -eq '80113') { $T.AccountCodeInactive } else { $T.AccountCodeDevice }
        $sent = Send-AccountRequest -App 'evchargo' -Method 'POST' -Url ($Server + 'app/v1/user/sendVerifyCode') -Form ([ordered]@{
            account = ConvertTo-EvchargoCipherText -Text $Email
            eventType = $eventType
            countryCode = ''
            encrypt = 'true'
        })
        if ($null -eq $state.Account) { return & $failed '' }
        if (-not $sent.Ok) { return & $failed ($T.AccountCodeSendFailed -f (Get-AccountReason -Reply $sent)) }

        $question = $T.AccountCodePrompt -f $reason, $Email
        for ($left = 2; $left -ge 0; $left--) {
            $typed = Show-TextPrompt -Title $T.AccountCodeTitle -Text $question -Owner $Window.Form
            if (-not $typed) { return & $failed $T.AccountCodeCancelled }
            $reply = Send-AccountRequest -App 'evchargo' -Method 'POST' -Url ($Server + 'app/v1/user/login/security/verify') -Json ([ordered]@{
                eventType = $eventType
                email = ConvertTo-EvchargoCipherText -Text $Email
                verifyCode = $typed
                trustDevice = $true
                deviceId = $evchargoDeviceId
                deviceModel = 'Dev tools'
            } | ConvertTo-Json -Compress)
            if ($null -eq $state.Account) { return & $failed '' }
            if ($reply.Ok -and $reply.Token) {
                $reply | Add-Member -NotePropertyName Failure -NotePropertyValue ''
                return $reply
            }
            $question = $T.AccountCodeWrong -f (Get-AccountReason -Reply $reply), $left
        }
        return & $failed ($T.AccountCodeFailed -f (Get-AccountReason -Reply $reply))
    }

    function Invoke-AccountLogin {
        $window = $state.Account
        if ($null -eq $window -or $window.Busy) { return }
        $app = $window.App
        $email = $window.Email.Box.Text.Trim()
        $password = $window.Password.Box.Text
        $envName = [string]$window.Env.SelectedItem
        $server = (Get-AccountApiHosts -App $app)[$envName]
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.AccountLabelApp -Value (Get-AccountAppName -App $app)))
        $lines.Add((New-ResultLine -Label $T.AccountLabelEnv -Value ($envName + '  ' + $server) -Style Code))
        if (-not $email -or -not $password) {
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.AccountNeedLogin -Style Error))
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $T.AccountNeedLogin
            return
        }
        $lines.Add((New-ResultLine -Label $T.AccountLabelAccount -Value $email -Style Code))

        Set-AccountBusy -Busy $true -Button $window.Login -Text $T.AccountLoggingIn
        $answer = $null
        $failure = ''
        try {
            # The email and password are encrypted with the server's public key, as the app does.
            $body = [ordered]@{
                email = ConvertTo-AccountCipherText -App $app -Text $email
                password = ConvertTo-AccountCipherText -App $app -Text $password
            }
            $path = 'app/installer/user/login'
            if ($app -eq 'evchargo') {
                $path = 'app/v1/user/login'
                $body.loginType = 'EMAIL'
                $body.deviceId = $evchargoDeviceId
                $body.clientType = 'ANDROID'
                $body.encrypt = 'true'
            }
            $answer = Send-AccountRequest -App $app -Method 'POST' -Url ($server + $path) -Form $body
            if ($app -eq 'evchargo' -and $null -ne $state.Account -and $answer.Code -in @('80113', '80114')) {
                $answer = Confirm-EvchargoSignIn -Window $window -Server $server -Email $email -Code $answer.Code
                $failure = $answer.Failure
            }
        }
        catch {
            $failure = $T.AccountRequestFailed -f $_.Exception.Message
        }
        finally {
            Set-AccountBusy -Busy $false -Button $window.Login -Text $T.AccountLogin
        }
        if ($null -eq $state.Account) { return }

        if (-not $failure -and $answer.Error) { $failure = Get-AccountReason -Reply $answer }
        if ($failure) {
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $failure -Style Error))
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $failure
            return
        }
        if ($answer.Ok -and $answer.Token) {
            $window.Known = [pscustomobject]@{ Token = $answer.Token; Text = ($T.AccountFromLogin -f $envName, $answer.UserId, $email); Email = $email }
            $window.Token.Box.Text = $answer.Token
            # Remembered for next time; the password only in encrypted form.
            $settings.(Get-AccountSettingName -App $app -Name 'Email') = $email
            $settings.(Get-AccountSettingName -App $app -Name 'Password') = Protect-DevToolsSecret -Text $password
            try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.AccountLoginOk -Style Strong))
            $lines.Add((New-ResultLine -Label 'userId' -Value $answer.UserId -Style Code))
            $lines.Add((New-ResultLine -Label $T.AccountLabelToken -Value (Format-TokenPreview -Token $answer.Token) -Style Code))
            Write-AccountResult -Lines $lines.ToArray() -Success $true -Summary $T.AccountLoginOk
        }
        else {
            $summary = $T.AccountLoginFailed -f (Get-AccountReason -Reply $answer)
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Error))
            Add-AccountServerLines -Lines $lines -Answer $answer
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $summary
        }
        Update-AccountWindow
    }
    function Read-AccountToken {
        $window = $state.Account
        if ($null -eq $window -or $window.Busy) { return }
        $device = Get-UsableDevice -Title $T.AccountTitle
        if ($null -eq $device) {
            Write-Result -Title $T.AccountTitle -Lines @($statusLabel.Text.TrimStart([char]0x25CF, ' ')) -Success $false -Summary '' -Box $window.Result -NoStatus
            return
        }
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.AccountLabelApp -Value (Get-AccountAppName -App $window.App)))
        $lines.Add((New-ResultLine -Label $T.LabelPhone -Value (Get-DeviceLabel -Device $device)))

        Set-AccountBusy -Busy $true -Button $window.Read -Text $T.AccountReading
        try {
            # Only the app's HTTP log lines are sent over; the whole log can be many megabytes.
            $log = Invoke-Adb -Arguments @('-s', $device.Serial, 'shell', 'logcat -d | grep -F HttpLog-Response-') -TimeoutSeconds 60
        }
        finally {
            Set-AccountBusy -Busy $false -Button $window.Read -Text $T.AccountReadPhone
        }
        if ($null -eq $state.Account) { return }

        if (Test-AdbFailed -Result $log) {
            $message = Get-AdbFailureText -Result $log
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $message
            return
        }
        $found = ConvertFrom-InstallerLogcat -Text $log.Output -App $window.App
        if ($null -eq $found) {
            $message = $T.AccountNoLog -f (Get-AccountAppName -App $window.App)
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Error))
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $message
            return
        }
        $userId = if ($found.UserId) { $found.UserId } else { $T.AccountUnknown }
        $email = if ($found.Email) { $found.Email } else { $T.AccountUnknown }
        $window.Known = [pscustomobject]@{ Token = $found.Token; Text = ($T.AccountFromPhone -f $userId, $email); Email = $found.Email }
        $window.Token.Box.Text = $found.Token
        $message = $T.AccountRead -f $userId, $email
        $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Strong))
        $lines.Add((New-ResultLine -Label $T.AccountLabelToken -Value (Format-TokenPreview -Token $found.Token) -Style Code))
        # A token only works on the server that gave it; the app's log says which one that was.
        if ($found.Env) {
            $window.Env.SelectedItem = $found.Env
            $lines.Add((New-ResultLine -Label $T.AccountLabelEnv -Value ($T.AccountReadEnv -f $found.Env)))
        }
        elseif ($found.Url) {
            $lines.Add((New-ResultLine -Label $T.AccountLabelEnv -Value ($T.AccountReadOther -f ([Uri]$found.Url).Authority) -Style Error))
        }
        Write-AccountResult -Lines $lines.ToArray() -Success $true -Summary $message
        Update-AccountWindow
    }

    function Confirm-AccountDelete {
        param($Window, [string]$EnvName, [string]$Who, [string]$Token)

        # Evchargo accounts on the test servers are deregistered at once, without a question. On the live server, whose
        # accounts are real customers', the account's email (or DELETE when it is not known) has to be typed; an
        # installer account is asked about with yes or no.
        # Returns 'yes', 'no' or 'wrong' (something else was typed).
        $name = Get-AccountAppName -App $Window.App
        if ($Window.App -eq 'evchargo' -and $EnvName -ne 'release') { return 'yes' }
        if ($Window.App -ne 'evchargo') {
            $answer = [System.Windows.Forms.MessageBox]::Show($Window.Form, ($T.AccountConfirm -f $EnvName, $Who, (' ' + $name + ' ')), $T.AccountConfirmTitle, [System.Windows.Forms.MessageBoxButtons]::YesNo, [System.Windows.Forms.MessageBoxIcon]::Warning, [System.Windows.Forms.MessageBoxDefaultButton]::Button2)
            if ($answer -eq [System.Windows.Forms.DialogResult]::Yes) { return 'yes' }
            return 'no'
        }
        $expected = Get-AccountConfirmWord -Window $Window -Token $Token
        $typed = Show-TextPrompt -Title $T.AccountConfirmTitle -Text ($T.AccountConfirmType -f $EnvName, $Who, (' ' + $name + ' '), $expected) -Owner $Window.Form
        if ($null -eq $typed) { return 'no' }
        if ($typed -eq $expected) { return 'yes' }
        return 'wrong'
    }

    function Get-AccountConfirmWord {
        param($Window, [string]$Token)

        # What has to be typed on the live server: the account's email, or DELETE when it is not known.
        if ($null -ne $Window.Known -and $Window.Known.Token -eq $Token -and $Window.Known.Email) { return $Window.Known.Email }
        return 'DELETE'
    }

    function Remove-AccountChargers {
        param([string]$Server, [string]$Token, $Lines)

        # Unbinds every charger of an evchargo account, as the app's unbind page does, with a line for each. Returns
        # how many were unbound (Done) and not (Left), and why the list could not be read (Failure).
        $outcome = [pscustomobject]@{ Done = 0; Left = 0; Failure = '' }
        $send = { param([string]$Method, [string]$Path) Send-AccountRequest -App 'evchargo' -Method $Method -Url ($Server + 'app/v1/home/' + $Path) -Token $Token }
        $list = & $send 'GET' 'cp/list'
        if (-not $list.Ok) {
            $outcome.Failure = $T.AccountListFailed -f (Get-AccountReason -Reply $list)
            return $outcome
        }
        foreach ($charger in @(ConvertFrom-EvchargoChargerList -Data $list.Data)) {
            if ($null -eq $state.Account) { return $outcome }
            $id = [Uri]::EscapeDataString($charger.Id)
            $reason = ''
            $details = New-Object System.Collections.Generic.List[object]
            foreach ($connector in $charger.Connectors) {
                $detail = & $send 'GET' ('cp/' + $id + '/detail?connectorNum=' + $connector)
                if (-not $detail.Ok) { $reason = Get-AccountReason -Reply $detail; break }
                $details.Add($detail.Data)
            }
            if (-not $reason) {
                $rule = Get-EvchargoUnbindRule -Details $details.ToArray()
                if ($rule -eq 'charging') { $reason = $T.AccountChargerCharging }
                elseif ($rule -eq 'firmware') {
                    $firmware = & $send 'GET' ('cp/' + $id + '/checkFirmwareFunction')
                    if (-not $firmware.Ok) { $reason = Get-AccountReason -Reply $firmware }
                    elseif ((Get-JsonValue -Object $firmware.Data -Name 'enableRemoteUnbindWifi') -ne $true) { $reason = $T.AccountChargerBluetooth }
                }
            }
            if (-not $reason) {
                $removed = & $send 'DELETE' ('cp/bind/' + $id + '?configThirdPlatform=false&restoreFactorySettings=false')
                if (-not $removed.Ok) { $reason = Get-AccountReason -Reply $removed }
            }
            if ($reason) {
                $outcome.Left++
                $Lines.Add((New-ResultLine -Label $T.AccountChargerLabel -Value ($T.AccountChargerFailed -f $charger.Id, $reason) -Style Error))
            }
            else {
                $outcome.Done++
                $Lines.Add((New-ResultLine -Label $T.AccountChargerLabel -Value ($T.AccountChargerOk -f $charger.Id)))
            }
        }
        return $outcome
    }

    function Remove-AccountLbcs {
        param([string]$Server, [string]$Token, $Lines)

        # Unbinds every LBC of an evchargo account, as the app's unbind entry does, with a line for each; the outcome
        # is that of Remove-AccountChargers.
        $outcome = [pscustomobject]@{ Done = 0; Left = 0; Failure = '' }
        $list = Send-AccountRequest -App 'evchargo' -Method 'GET' -Url ($Server + 'app/v1/home/lbc/list') -Token $Token
        if (-not $list.Ok) {
            $outcome.Failure = $T.AccountLbcListFailed -f (Get-AccountReason -Reply $list)
            return $outcome
        }
        foreach ($lbc in @(ConvertFrom-EvchargoLbcList -Data $list.Data)) {
            if ($null -eq $state.Account) { return $outcome }
            $reason = ''
            if ($lbc.Transferring) { $reason = $T.AccountLbcTransferring }
            else {
                $removed = Send-AccountRequest -App 'evchargo' -Method 'POST' -Url ($Server + 'app/v1/user/lbc/' + [Uri]::EscapeDataString($lbc.Id) + '/del') -Token $Token
                if (-not $removed.Ok) { $reason = Get-AccountReason -Reply $removed }
            }
            if ($reason) {
                $outcome.Left++
                $Lines.Add((New-ResultLine -Label $T.AccountLbcLabel -Value ($T.AccountChargerFailed -f $lbc.Id, $reason) -Style Error))
            }
            else {
                $outcome.Done++
                $Lines.Add((New-ResultLine -Label $T.AccountLbcLabel -Value ($T.AccountChargerOk -f $lbc.Id)))
            }
        }
        return $outcome
    }

    function Invoke-AccountUnbind {
        $window = $state.Account
        if ($null -eq $window -or $window.Busy -or $window.App -ne 'evchargo') { return }
        $token = $window.Token.Box.Text.Trim()
        if (-not $token) { return }
        $envName = [string]$window.Env.SelectedItem
        $server = (Get-AccountApiHosts -App $window.App)[$envName]
        $who = $window.Who.Text
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.AccountLabelApp -Value (Get-AccountAppName -App $window.App)))
        $lines.Add((New-ResultLine -Label $T.AccountLabelEnv -Value ($envName + '  ' + $server) -Style Code))
        $lines.Add((New-ResultLine -Label $T.AccountLabelAccount -Value $who))

        # Asked about only on the live server, like deregistering.
        if ($envName -eq 'release') {
            $expected = Get-AccountConfirmWord -Window $window -Token $token
            $typed = Show-TextPrompt -Title $T.AccountUnbindConfirmTitle -Text ($T.AccountUnbindConfirmType -f $envName, $who, $expected) -Owner $window.Form
            if ($typed -ne $expected) {
                $message = if ($null -eq $typed) { $T.AccountUnbindCancelled } else { $T.AccountUnbindWrong }
                $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Muted))
                Write-AccountResult -Title $T.AccountUnbind -Lines $lines.ToArray() -Success $false -Summary $message -Word $T.Cancelled
                return
            }
        }

        Set-AccountBusy -Busy $true -Button $window.Unbind -Text $T.AccountUnbinding
        try {
            $outcome = Remove-AccountChargers -Server $server -Token $token -Lines $lines
            if ($null -ne $state.Account) {
                $lbcs = Remove-AccountLbcs -Server $server -Token $token -Lines $lines
                $outcome.Done += $lbcs.Done
                $outcome.Left += $lbcs.Left
                $outcome.Failure = @(@($outcome.Failure, $lbcs.Failure) | Where-Object { $_ }) -join [string]$T.AccountReasonJoin
            }
        }
        finally {
            Set-AccountBusy -Busy $false -Button $window.Unbind -Text $T.AccountUnbind
        }
        if ($null -eq $state.Account) { return }
        $success = -not $outcome.Failure -and $outcome.Left -eq 0
        $summary = if ($outcome.Failure) { $outcome.Failure }
            elseif ($outcome.Left) { $T.AccountUnbindPart -f $outcome.Done, $outcome.Left }
            elseif ($outcome.Done) { $T.AccountUnbindDone -f $outcome.Done }
            else { $T.AccountUnbindNone }
        $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style $(if ($success) { 'Strong' } else { 'Error' })))
        Write-AccountResult -Title $T.AccountUnbind -Lines $lines.ToArray() -Success $success -Summary $summary
    }

    function Invoke-AccountDelete {
        $window = $state.Account
        if ($null -eq $window -or $window.Busy) { return }
        $app = $window.App
        $token = $window.Token.Box.Text.Trim()
        $envName = [string]$window.Env.SelectedItem
        $server = (Get-AccountApiHosts -App $app)[$envName]
        $lines = New-Object System.Collections.Generic.List[object]
        $lines.Add((New-ResultLine -Label $T.AccountLabelApp -Value (Get-AccountAppName -App $app)))
        $lines.Add((New-ResultLine -Label $T.AccountLabelEnv -Value ($envName + '  ' + $server) -Style Code))
        if (-not $token) {
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $T.AccountNeedToken -Style Error))
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $T.AccountNeedToken
            return
        }
        $who = $window.Who.Text
        $lines.Add((New-ResultLine -Label $T.AccountLabelAccount -Value $who))
        $lines.Add((New-ResultLine -Label $T.AccountLabelToken -Value (Format-TokenPreview -Token $token) -Style Code))

        $answer = Confirm-AccountDelete -Window $window -EnvName $envName -Who $who -Token $token
        if ($answer -ne 'yes') {
            $message = if ($answer -eq 'wrong') { $T.AccountConfirmWrong } else { $T.AccountCancelled }
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Muted))
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $message -Word $T.Cancelled
            return
        }

        Set-AccountBusy -Busy $true -Button $window.Delete -Text $T.AccountDeleting
        # What was unbound on the way, by the server's refusal code: 80057 chargers, 7047 LBCs.
        $unbound = @{}
        try {
            $path = if ($app -eq 'evchargo') { 'app/v1/user/delete' } else { 'app/installer/user/delete' }
            $reply = Send-AccountRequest -App $app -Method 'DELETE' -Url ($server + $path) -Token $token
            # Devices still bound: on the test servers they are unbound and the account is tried again. The server names
            # one kind at a time; each kind is unbound once.
            while ($app -eq 'evchargo' -and $envName -ne 'release' -and $reply.Code -in @('80057', '7047') -and -not $unbound.ContainsKey($reply.Code) -and $null -ne $state.Account) {
                $window.Delete.Text = $T.AccountUnbinding
                $outcome = if ($reply.Code -eq '7047') { Remove-AccountLbcs -Server $server -Token $token -Lines $lines } else { Remove-AccountChargers -Server $server -Token $token -Lines $lines }
                $unbound[$reply.Code] = $outcome
                if ($outcome.Done -eq 0 -or $outcome.Left -gt 0 -or $null -eq $state.Account) { break }
                $window.Delete.Text = $T.AccountDeleting
                $reply = Send-AccountRequest -App $app -Method 'DELETE' -Url ($server + $path) -Token $token
            }
        }
        finally {
            Set-AccountBusy -Busy $false -Button $window.Delete -Text $T.AccountDelete
        }
        if ($null -eq $state.Account) { return }

        if ($reply.Error) {
            $summary = Get-AccountReason -Reply $reply
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Error))
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $summary
            return
        }
        if ($reply.Ok) {
            $window.Known = $null
            $window.Token.Box.Text = ''
            $count = 0
            foreach ($outcome in $unbound.Values) { $count += $outcome.Done }
            $message = if ($count) { $T.AccountDeletedUnbound -f $count } else { $T.AccountDeleted }
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $message -Style Strong))
            $lines.Add((New-ResultLine -Label $T.ApkLabelHint -Value $T.AccountDeletedHint))
            Write-AccountResult -Lines $lines.ToArray() -Success $true -Summary $message
        }
        else {
            $reason = Get-AccountReason -Reply $reply
            # The refusals that name what is in the way.
            if ($app -eq 'evchargo' -and $reply.Code -eq '80056') { $reason = $T.AccountHasOrder -f $(if ($reply.OrderId) { $reply.OrderId } else { $T.AccountUnknown }) }
            elseif ($app -eq 'evchargo' -and $reply.Code -in @('80057', '7047')) {
                $device = if ($reply.Code -eq '7047') { $T.AccountLbcLabel } else { $T.AccountChargerLabel }
                $outcome = $unbound[$reply.Code]
                $reason = if ($null -eq $outcome) { $T.AccountHasDevice -f $device }
                    elseif ($outcome.Failure) { $outcome.Failure }
                    elseif ($outcome.Left) { $T.AccountDevicesLeft -f $device }
                    elseif ($outcome.Done -eq 0) { $T.AccountNoDeviceFound -f $device }
                    else { $T.AccountHasDevice -f $device }
            }
            $summary = $T.AccountDeleteFailed -f $reason
            $lines.Add((New-ResultLine -Label $T.LabelResult -Value $summary -Style Error))
            Add-AccountServerLines -Lines $lines -Answer $reply
            Write-AccountResult -Lines $lines.ToArray() -Success $false -Summary $summary
        }
        Update-AccountWindow
    }
    function Open-AccountWindow {
        if ($null -eq $state.Account) {
            $state.Account = New-AccountWindow
        }
        $window = $state.Account
        if (-not $window.Form.Visible) {
            Move-OverToolWindow -Child $window.Form
            $window.Form.Show()
            Update-AccountLayout
            $window.Form.ActiveControl = $window.Login
        }
        if ($window.Form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized) {
            $window.Form.WindowState = [System.Windows.Forms.FormWindowState]::Normal
        }
        $window.Form.Activate()
        Update-AccountWindow
    }
    # ---------------- Remote connection (RustDesk) ----------------

    function Save-RemoteComputers {
        param([object[]]$Computers = @())

        $settings.RemoteComputers = [object[]]@($Computers)
        try { Save-DevToolsSettings -Path $settingsPath -Settings $settings }
        catch {
            $message = $T.RemoteNotSaved -f $_.Exception.Message
            Write-Result -Title $T.Remote -Lines @($message) -Success $false -Summary $message
        }
        Update-RemoteTile
    }

    function Get-RemoteLabel {
        param($Computer)

        if ($Computer.Name) { return $Computer.Name }
        return (Format-RemoteId -Id $Computer.Id)
    }

    function Update-RemoteTile {
        $computers = @($settings.RemoteComputers | Where-Object { $null -ne $_ })
        $remoteTile.Tag.Hint = switch ($computers.Count) {
            0 { $T.RemoteHintNone }
            1 { $(if ($computers[0].Mode -eq 'mstsc') { $T.RemoteHintRdp } else { $T.RemoteHintOne }) -f (Get-RemoteLabel -Computer $computers[0]) }
            default { $T.RemoteHintMany -f $computers.Count }
        }
        $remoteTile.Invalidate()
    }

    function Import-RemoteShortcuts {
        # Until a computer has been saved here, those of the RustDesk shortcuts on the desktop are taken over.
        if ($null -eq $settings.RemoteComputers) {
            $found = @(Read-RemoteShortcuts)
            if ($found.Count -gt 0) { Save-RemoteComputers -Computers $found }
        }
        Update-RemoteTile
    }

    function Start-RemoteComputer {
        param($Computer)

        $program = Find-RustDesk
        if (-not $program) {
            Write-Result -Title $T.Remote -Lines @($T.RustDeskMissing) -Success $false -Summary $T.RustDeskMissing
            return
        }
        $label = Get-RemoteLabel -Computer $Computer
        try {
            Start-Process -FilePath $program -ArgumentList (ConvertTo-ProcessArgumentString -Arguments (Get-RustDeskArguments -Computer $Computer)) -WorkingDirectory (Split-Path -Parent $program)
        }
        catch {
            $message = $T.RemoteFailed -f $_.Exception.Message
            Write-Result -Title $T.Remote -Lines @($message) -Success $false -Summary $message
            return
        }
        # Whether the other computer answers is seen in RustDesk's own window, so this is not called a success.
        $lines = @((New-ResultLine -Label $T.RemoteComputer -Value $label -Style Strong))
        if ($Computer.Mode -eq 'mstsc') {
            $summary = $T.RemoteRdpStarted -f $label
            foreach ($note in $T.RemoteRdpNotes) { $lines += New-ResultLine -Label $T.LabelNote -Value $note }
        }
        else {
            $summary = $T.RemoteStarted -f $label
            $lines += New-ResultLine -Label $T.LabelNote -Value $T.RemotePassword
        }
        Write-Result -Title $T.Remote -Lines $lines -Success $true -Summary $summary -Word $T.RemoteOpened
    }

    function Connect-RemoteComputer {
        # One computer is connected to at once, several are offered in a menu, none are asked for.
        Import-RemoteShortcuts
        $computers = @($settings.RemoteComputers | Where-Object { $null -ne $_ })
        if ($computers.Count -eq 0) {
            if (-not (Open-RemoteSettings -Connect)) { return }
            $computers = @($settings.RemoteComputers)
        }
        if ($computers.Count -eq 1) {
            Invoke-DevAction -Title $T.Remote -Body { Start-RemoteComputer -Computer $computers[0] }
            return
        }
        if ($null -eq $state.RemoteMenu) {
            $state.RemoteMenu = New-Object System.Windows.Forms.ContextMenuStrip
            $state.RemoteMenu.Font = $fonts.Body
            $state.RemoteMenu.ShowImageMargin = $false
        }
        $menu = $state.RemoteMenu
        $menu.Items.Clear()
        foreach ($computer in $computers) {
            $label = Get-RemoteLabel -Computer $computer
            if ($computer.Mode -eq 'mstsc') { $label = $T.RemoteMenuRdp -f $label }
            $item = $menu.Items.Add($label.Replace('&', '&&'))
            $item.Tag = $computer
            if ($computer.Name) { $item.ShortcutKeyDisplayString = Format-RemoteId -Id $computer.Id }
            $item.Add_Click({
                param($sender, $eventArgs)
                Invoke-DevAction -Title $T.Remote -Body { Start-RemoteComputer -Computer $sender.Tag }
            })
        }
        [void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
        $menu.Items.Add($T.RemoteSettings).Add_Click({ [void](Open-RemoteSettings) })
        $menu.Show($remoteTile, (New-Object System.Drawing.Point(0, $remoteTile.Height)))
    }

    function Get-RemoteEntryText {
        # An entry of the settings window, which may still be half typed.
        param($Entry)

        if ($Entry.Name.Trim()) { return $Entry.Name.Trim() }
        if ($Entry.Id.Trim()) { return (Format-RemoteId -Id ($Entry.Id -replace '\s', '')) }
        return $T.RemoteNew
    }

    function Show-RemoteEntry {
        param($Editor, [int]$Index)

        # Fills the fields with one entry of the list, without taking that for typing.
        $Editor.Loading = $true
        try {
            $Editor.List.SelectedIndex = $Index
            $entry = $Editor.Entries[$Index]
            $Editor.IdBox.Text = $entry.Id
            $Editor.NameBox.Text = $entry.Name
            $Editor.RdpBox.Checked = $entry.Mode -eq 'mstsc'
            $Editor.DeskBox.Checked = -not $Editor.RdpBox.Checked
            $Editor.ModeNote.Text = if ($Editor.RdpBox.Checked) { $T.RemoteModeRdpNote } else { $T.RemoteModeDeskNote }
            $Editor.RelayBox.Checked = $entry.Relay
            $Editor.Problem.Text = ''
        }
        finally { $Editor.Loading = $false }
    }

    function Add-RemoteEntry {
        param($Editor, [string]$Name = '', [string]$Id = '', [string]$Mode = 'rustdesk', [bool]$Relay = $false)

        $entry = [pscustomobject]@{ Name = $Name; Id = $Id; Mode = $Mode; Relay = $Relay }
        $Editor.Entries.Add($entry)
        [void]$Editor.List.Items.Add((Get-RemoteEntryText -Entry $entry))
    }

    function Update-RemoteEntry {
        # What is typed goes to the entry chosen in the list, and shows there.
        param($Editor)

        $index = $Editor.List.SelectedIndex
        if ($Editor.Loading -or $index -lt 0) { return }
        $entry = $Editor.Entries[$index]
        $entry.Id = $Editor.IdBox.Text
        $entry.Name = $Editor.NameBox.Text
        $entry.Mode = if ($Editor.RdpBox.Checked) { 'mstsc' } else { 'rustdesk' }
        $entry.Relay = $Editor.RelayBox.Checked
        $Editor.ModeNote.Text = if ($Editor.RdpBox.Checked) { $T.RemoteModeRdpNote } else { $T.RemoteModeDeskNote }
        $Editor.Problem.Text = ''
        $Editor.Loading = $true
        try {
            $Editor.List.Items[$index] = Get-RemoteEntryText -Entry $entry
            $Editor.List.SelectedIndex = $index
        }
        finally { $Editor.Loading = $false }
    }

    function Save-RemoteEntries {
        # True when all entries could be saved; the first that could not is shown with the reason.
        param($Editor)

        $computers = @()
        for ($index = 0; $index -lt $Editor.Entries.Count; $index++) {
            $entry = $Editor.Entries[$index]
            if (-not $entry.Id.Trim() -and -not $entry.Name.Trim()) { continue }
            $computer = ConvertTo-RemoteComputer -Name $entry.Name -Id $entry.Id -Mode $entry.Mode -Relay $entry.Relay
            if ($null -eq $computer) {
                Show-RemoteEntry -Editor $Editor -Index $index
                $Editor.Problem.Text = if ($entry.Id.Trim()) { $T.RemoteBadId } else { $T.RemoteNoId }
                [void]$Editor.IdBox.Focus()
                return $false
            }
            $computers += $computer
        }
        if ($computers.Count -eq 0 -and $Editor.Connect) {
            $Editor.Problem.Text = $T.RemoteNoId
            [void]$Editor.IdBox.Focus()
            return $false
        }
        Save-RemoteComputers -Computers $computers
        return $true
    }

    function New-RemoteSettings {
        param([bool]$Connect)

        $dialog = New-Object System.Windows.Forms.Form
        $dialog.Text = $T.RemoteSettingsTitle
        $dialog.Font = $fonts.Body
        $dialog.BackColor = $theme.Page
        $dialog.ForeColor = $theme.Text
        $dialog.Icon = $form.Icon
        $dialog.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedDialog
        $dialog.MinimizeBox = $false
        $dialog.MaximizeBox = $false
        $dialog.ShowInTaskbar = $false
        $dialog.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterParent
        $dialog.ClientSize = New-Object System.Drawing.Size(580, 372)

        $help = New-Object System.Windows.Forms.Label
        $help.Text = $T.RemoteHelp
        $help.ForeColor = $theme.Muted
        $help.SetBounds(18, 14, 544, 42)

        $listFrame = New-Object System.Windows.Forms.Panel
        $listFrame.BackColor = $theme.Border
        $listFrame.Padding = New-Object System.Windows.Forms.Padding(1)
        $listFrame.SetBounds(18, 66, 190, 242)
        $list = New-Object System.Windows.Forms.ListBox
        $list.BorderStyle = [System.Windows.Forms.BorderStyle]::None
        $list.IntegralHeight = $false
        $list.BackColor = $theme.Card
        $list.ForeColor = $theme.Text
        $list.Dock = [System.Windows.Forms.DockStyle]::Fill
        $listFrame.Controls.Add($list)
        $addButton = New-SmallButton -Text $T.RemoteAdd
        $addButton.SetBounds(18, 322, 90, 32)
        $removeButton = New-SmallButton -Text $T.RemoteRemove
        $removeButton.SetBounds(118, 322, 90, 32)

        $idLabel = New-FieldLabel -Text $T.RemoteId
        $idLabel.SetBounds(228, 66, 70, 32)
        $idField = New-InputField
        $idField.Frame.SetBounds(298, 66, 264, 32)
        $nameLabel = New-FieldLabel -Text $T.RemoteName
        $nameLabel.SetBounds(228, 108, 70, 32)
        $nameField = New-InputField
        $nameField.Frame.SetBounds(298, 108, 264, 32)
        $modeLabel = New-FieldLabel -Text $T.RemoteMode
        $modeLabel.SetBounds(228, 150, 70, 24)
        $deskBox = New-Object System.Windows.Forms.RadioButton
        $deskBox.Text = $T.RemoteModeDesk
        $deskBox.Cursor = [System.Windows.Forms.Cursors]::Hand
        $deskBox.SetBounds(298, 150, 86, 24)
        $rdpBox = New-Object System.Windows.Forms.RadioButton
        $rdpBox.Text = $T.RemoteModeRdp
        $rdpBox.Cursor = [System.Windows.Forms.Cursors]::Hand
        $rdpBox.SetBounds(384, 150, 178, 24)
        $modeNote = New-Object System.Windows.Forms.Label
        $modeNote.Font = $fonts.TileHint
        $modeNote.ForeColor = $theme.Muted
        $modeNote.SetBounds(298, 174, 264, 20)
        $relay = New-Object System.Windows.Forms.CheckBox
        $relay.Text = $T.RemoteRelay
        $relay.Cursor = [System.Windows.Forms.Cursors]::Hand
        $relay.SetBounds(298, 206, 264, 24)
        $relayNote = New-Object System.Windows.Forms.Label
        $relayNote.Text = $T.RemoteRelayNote
        $relayNote.Font = $fonts.TileHint
        $relayNote.ForeColor = $theme.Muted
        $relayNote.SetBounds(298, 230, 264, 20)
        $problem = New-Object System.Windows.Forms.Label
        $problem.ForeColor = $theme.Error
        $problem.SetBounds(228, 262, 334, 46)

        $saveButton = New-PrimaryButton -Text $(if ($Connect) { $T.RemoteSaveConnect } else { $T.RemoteSave })
        $saveButton.SetBounds(356, 322, 100, 32)
        $cancelButton = New-SmallButton -Text $T.AccountCancel
        $cancelButton.SetBounds(466, 322, 96, 32)
        $cancelButton.DialogResult = [System.Windows.Forms.DialogResult]::Cancel
        $dialog.Controls.AddRange([System.Windows.Forms.Control[]]@($help, $idLabel, $idField.Frame, $nameLabel, $nameField.Frame, $modeLabel, $deskBox, $rdpBox, $modeNote, $relay, $relayNote, $problem, $listFrame, $addButton, $removeButton, $saveButton, $cancelButton))
        $dialog.AcceptButton = $saveButton
        $dialog.CancelButton = $cancelButton

        # Entries are copies: nothing changes until they are saved.
        $editor = [pscustomobject]@{
            Form = $dialog
            Entries = (New-Object System.Collections.Generic.List[object])
            List = $list
            IdBox = $idField.Box
            NameBox = $nameField.Box
            DeskBox = $deskBox
            RdpBox = $rdpBox
            ModeNote = $modeNote
            RelayBox = $relay
            Problem = $problem
            Add = $addButton
            Remove = $removeButton
            Save = $saveButton
            Connect = $Connect
            Loading = $false
        }
        foreach ($control in $list, $idField.Box, $nameField.Box, $rdpBox, $relay, $addButton, $removeButton, $saveButton) { $control.Tag = $editor }
        $list.Add_SelectedIndexChanged({
            param($sender, $eventArgs)
            if (-not $sender.Tag.Loading -and $sender.SelectedIndex -ge 0) { Show-RemoteEntry -Editor $sender.Tag -Index $sender.SelectedIndex }
        })
        $idField.Box.Add_TextChanged({ param($sender, $eventArgs) Update-RemoteEntry -Editor $sender.Tag })
        $nameField.Box.Add_TextChanged({ param($sender, $eventArgs) Update-RemoteEntry -Editor $sender.Tag })
        # One of the two changes with the other, so listening to one is enough.
        $rdpBox.Add_CheckedChanged({ param($sender, $eventArgs) Update-RemoteEntry -Editor $sender.Tag })
        $relay.Add_CheckedChanged({ param($sender, $eventArgs) Update-RemoteEntry -Editor $sender.Tag })
        $addButton.Add_Click({
            param($sender, $eventArgs)
            Add-RemoteEntry -Editor $sender.Tag
            Show-RemoteEntry -Editor $sender.Tag -Index ($sender.Tag.Entries.Count - 1)
            [void]$sender.Tag.IdBox.Focus()
        })
        $removeButton.Add_Click({
            param($sender, $eventArgs)
            $editor = $sender.Tag
            $index = $editor.List.SelectedIndex
            if ($index -lt 0) { return }
            $editor.Loading = $true
            $editor.Entries.RemoveAt($index)
            $editor.List.Items.RemoveAt($index)
            # The fields always belong to an entry; an empty one is not saved.
            if ($editor.Entries.Count -eq 0) { Add-RemoteEntry -Editor $editor }
            Show-RemoteEntry -Editor $editor -Index ([Math]::Min($index, $editor.Entries.Count - 1))
        })
        $saveButton.Add_Click({
            param($sender, $eventArgs)
            if (Save-RemoteEntries -Editor $sender.Tag) { $sender.Tag.Form.DialogResult = [System.Windows.Forms.DialogResult]::OK }
        })

        foreach ($computer in @($settings.RemoteComputers | Where-Object { $null -ne $_ })) {
            Add-RemoteEntry -Editor $editor -Name $computer.Name -Id (Format-RemoteId -Id $computer.Id) -Mode $computer.Mode -Relay $computer.Relay
        }
        if ($editor.Entries.Count -eq 0) { Add-RemoteEntry -Editor $editor }
        Show-RemoteEntry -Editor $editor -Index 0
        $dialog.ActiveControl = $idField.Box
        return $editor
    }

    function Open-RemoteSettings {
        # The computers to connect to. True when they were saved.
        param([switch]$Connect)

        $editor = New-RemoteSettings -Connect ([bool]$Connect)
        try { return ($editor.Form.ShowDialog($form) -eq [System.Windows.Forms.DialogResult]::OK) }
        finally { $editor.Form.Dispose() }
    }

    # ---------------- Events ----------------

    $refreshButton.Add_Click({
        Invoke-DevAction -Title $T.Refresh -Body {
            Update-DeviceList
            Set-Status -Text $T.Ready
        }
    })
    $phoneBox.Add_SelectedIndexChanged({
        if ($state.Populating) { return }
        $index = $phoneBox.SelectedIndex
        if ($index -ge 0 -and $index -lt @($state.Devices).Count) {
            $settings.Serial = @($state.Devices)[$index].Serial
            try { Save-DevToolsSettings -Path $settingsPath -Settings $settings } catch { }
        }
    })
    $defaultButton.Add_Click({
        $remoteField.Box.Text = Get-DevProjectDefault -Name 'RemoteLogPath' -Project (Get-DevProjectKey -Settings $settings)
        [void](Save-PathInputs -Title $T.PathGroup -Quiet)
    })
    $projectBox.Add_SelectedIndexChanged({
        if ($state.ProjectChanging -or $projectBox.SelectedIndex -lt 0) { return }
        Set-DevProject -Key $projectKeys[$projectBox.SelectedIndex]
    })
    $browseButton.Add_Click({
        $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
        try {
            $dialog.Description = $T.SelectFolder
            if (Test-Path -LiteralPath $exportField.Box.Text -PathType Container) {
                $dialog.SelectedPath = $exportField.Box.Text
            }
            if ($dialog.ShowDialog($form) -eq [System.Windows.Forms.DialogResult]::OK) {
                $exportField.Box.Text = $dialog.SelectedPath
                [void](Save-PathInputs -Title $T.PathGroup -Quiet)
            }
        }
        finally {
            $dialog.Dispose()
        }
    })
    $packageDefaultButton.Add_Click({
        $packageField.Box.Text = Get-DevProjectDefault -Name 'ApLogPackage' -Project (Get-DevProjectKey -Settings $settings)
        [void](Save-PathInputs -Title $T.PathGroup -Quiet)
    })
    $packageField.Box.Add_Leave({ [void](Save-PathInputs -Title $T.PathGroup -Quiet) })
    $remoteField.Box.Add_Leave({ [void](Save-PathInputs -Title $T.PathGroup -Quiet) })
    $exportField.Box.Add_Leave({ [void](Save-PathInputs -Title $T.PathGroup -Quiet) })
    $clearButton.Add_Click({
        $output.Box.Clear()
        Set-Status -Text $T.Ready
    })
    $form.Add_Resize({ Update-MainLayout })
    $form.Add_Shown({
        if ($Tool) {
            Open-RecentTool -Tool $Tool
            return
        }
        # Started from a toolbar click: come to the front once, then behave like a normal window.
        $form.TopMost = $true
        $form.Activate()
        $form.TopMost = $false
        # Nothing is focused at first, so the path box does not open with all of its text selected.
        $form.ActiveControl = $null
        $remoteField.Box.Select(0, 0)
        Invoke-DevAction -Title $T.Refresh -Body {
            Update-DeviceList
            Set-Status -Text $T.Ready
        }
    })
    # The close button tucks the window away (minimized), so the next click on the tool button shows it at once with
    # everything as it was. It closes for good with Shift held while clicking it, with Alt+F4, with the toolbar's
    # quit item (a named signal, checked a few times a second) and when Windows shuts down.
    $quitSignal = New-Object System.Threading.EventWaitHandle($false, [System.Threading.EventResetMode]::AutoReset, 'Local\CodexDevToolsQuit')
    # The toolbar signals this one when the window has been tucked away for a while (its menu has the choice).
    $idleSignal = New-Object System.Threading.EventWaitHandle($false, [System.Threading.EventResetMode]::AutoReset, 'Local\CodexDevToolsIdle')
    $quitTimer = New-Object System.Windows.Forms.Timer
    $quitTimer.Interval = 300
    $quitTimer.Add_Tick({
        if ($quitSignal.WaitOne(0)) {
            $state.Quit = $true
            $form.Close()
        }
        elseif ($idleSignal.WaitOne(0) -and $state.Minimized -and -not $state.Busy) {
            # A log or preview window that is still open keeps the tools running, with its capture.
            $others = @([System.Windows.Forms.Application]::OpenForms | Where-Object { $_.Visible -and $_ -ne $form })
            if ($others.Count -eq 0) {
                $state.Quit = $true
                $form.Close()
            }
        }
    })
    $form.Add_Shown({ $quitTimer.Start() })
    # Phones may have been plugged in or out while the window was tucked away; the list is read again when it returns.
    $form.Add_Resize({
        $minimized = $form.WindowState -eq [System.Windows.Forms.FormWindowState]::Minimized
        if ($state.Minimized -and -not $minimized -and -not $state.Busy) {
            Invoke-DevAction -Title $T.Refresh -Body {
                Update-DeviceList
                Set-Status -Text $T.Ready
            }
        }
        $state.Minimized = $minimized
    })
    $form.Add_FormClosing({
        param($sender, $eventArgs)
        $keys = [System.Windows.Forms.Control]::ModifierKeys
        $forGood = $state.Quit -or $eventArgs.CloseReason -ne [System.Windows.Forms.CloseReason]::UserClosing -or
            ($keys -band [System.Windows.Forms.Keys]::Shift) -or ($keys -band [System.Windows.Forms.Keys]::Alt)
        if (-not $forGood) {
            $eventArgs.Cancel = $true
            $form.WindowState = [System.Windows.Forms.FormWindowState]::Minimized
            return
        }
        $quitTimer.Stop()
        $state.Closing = $true
        # Every other window stands on its own and would only be cut off: closed, the log tools also stop reading the phone.
        foreach ($other in @([System.Windows.Forms.Application]::OpenForms | Where-Object { $_ -ne $form })) {
            $other.Close()
        }
    })

    # An APK dropped anywhere on the tool window opens the install window with it.
    Enable-ApkDrop -Control $form

    # Files dropped on their tile are shared with the other computer.
    $fileSyncDrag = {
        param($sender, $eventArgs)
        $fits = $eventArgs.Data.GetDataPresent([System.Windows.Forms.DataFormats]::FileDrop)
        $eventArgs.Effect = if ($fits) { [System.Windows.Forms.DragDropEffects]::Copy } else { [System.Windows.Forms.DragDropEffects]::None }
        $sender.Tag.Over = $fits
        $sender.Invalidate()
    }
    $fileSyncTile.AllowDrop = $true
    $fileSyncTile.Add_DragEnter($fileSyncDrag)
    $fileSyncTile.Add_DragLeave({ param($sender, $eventArgs) $sender.Tag.Over = $false; $sender.Invalidate() })
    $fileSyncTile.Add_DragDrop({
        param($sender, $eventArgs)
        $sender.Tag.Over = $false
        $sender.Invalidate()
        $state.Dropped = [string[]]@($eventArgs.Data.GetData([System.Windows.Forms.DataFormats]::FileDrop))
        # The program the files come from waits until this ends, so the work begins right after it.
        [void]$form.BeginInvoke([Action]{
            $dropped = $state.Dropped
            $state.Dropped = $null
            if ($dropped) { Invoke-DevAction -Title $T.FileSync -Body { Add-FileSyncFiles -Files $dropped } }
        })
    })
    $fileSyncStatusPath = Join-Path $(if ($env:TNOTES_DATA) { $env:TNOTES_DATA } else { Join-Path $env:LOCALAPPDATA 'TNotes' }) 'files-status.json'
    $fileSyncTimer = New-Object System.Windows.Forms.Timer
    $fileSyncTimer.Interval = 1000
    $fileSyncTimer.Add_Tick({ if (-not $state.Minimized) { Update-FileSyncTile } })
    $form.Add_Shown({ $fileSyncTimer.Start() })
    $form.Add_FormClosed({ $fileSyncTimer.Stop() })
    Update-FileSyncTile

    if ($null -ne $taskbarLook) {
        [Codex.DevTools.ToolbarLink]::Listen($form, [Func[bool]]{ [bool]$state.Busy }, [Action[string]]{ param($wanted) Open-RecentTool -Tool $wanted })
    }
    if ($Tool) {
        $form.WindowState = [System.Windows.Forms.FormWindowState]::Minimized
        $state.Minimized = $true
    }

    Import-RemoteShortcuts
    Update-MainLayout
    $anchorParts = @()
    if ($Anchor -and (Get-Command -Name 'ConvertFrom-TNotesAnchor' -CommandType Function -ErrorAction SilentlyContinue)) {
        $anchorParts = @(ConvertFrom-TNotesAnchor -Anchor $Anchor)
    }
    if ($anchorParts.Count -eq 4) {
        $area = [System.Windows.Forms.Screen]::FromPoint([System.Drawing.Point]::new($anchorParts[0], $anchorParts[1])).WorkingArea
        $location = Get-TNotesAnchoredLocation -Anchor $anchorParts -Width $form.Width -Height $form.Height -WorkingArea $area
        $form.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $form.Location = [System.Drawing.Point]::new($location[0], $location[1])
    }

    [System.Windows.Forms.Application]::Run($form)
}
catch {
    $errorText = $_ | Out-String
    try {
        $directory = Join-Path $env:LOCALAPPDATA 'TNotes'
        New-Item -ItemType Directory -Path $directory -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $directory 'dev-tools-error.log') -Value $errorText -Encoding UTF8
    }
    catch {
    }
    try {
        [System.Windows.Forms.MessageBox]::Show($errorText, 'Dev Tools', [System.Windows.Forms.MessageBoxButtons]::OK, [System.Windows.Forms.MessageBoxIcon]::Error) | Out-Null
    }
    catch {
    }
}
finally {
    try { $mutex.ReleaseMutex() } catch { }
    $mutex.Dispose()
}
