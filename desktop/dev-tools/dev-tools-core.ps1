Set-StrictMode -Version Latest

# Functions behind the tool button: they parse adb output, pick Gradle processes and keep the settings.
# Dot-source this file; it defines functions only and starts nothing.
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')

# desktop-android.exe can do the parsing below as well, but starting a program for each small text takes about
# 70 ms (more with a virus scanner) against 2 ms in this process, and the window waits for it. It is used only
# when asked for, as the comparison in desktop-rust\android\tests does.
$script:DevToolsRustAndroidPath = $null
if ($env:DESKTOP_RUST_BIN -and $env:DESKTOP_RUST_ANDROID -eq '1') {
    $candidate = Join-Path $env:DESKTOP_RUST_BIN 'desktop-android.exe'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { $script:DevToolsRustAndroidPath = $candidate }
}

# One UTF-8 JSON line per request. Screenshots follow it as raw BGRA. An adb
# command returns unmodified stdout bytes and a separate JSON status on stderr.
function Invoke-AndroidCore {
    param(
        [Parameter(Mandatory = $true)][hashtable]$Request,
        [byte[]]$Pixels,
        $UiState
    )

    $isCommand = $Request.op -eq 'run'
    $utf8 = New-Object Text.UTF8Encoding($false)
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $script:DevToolsRustAndroidPath
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardErrorEncoding = $utf8
    $header = $utf8.GetBytes((ConvertTo-Json -InputObject $Request -Compress -Depth 8) + [char]10)
    $process = [Diagnostics.Process]::Start($info)
    $buffer = New-Object IO.MemoryStream
    try {
        $readOutput = $process.StandardOutput.BaseStream.CopyToAsync($buffer)
        $readError = $process.StandardError.ReadToEndAsync()
        $pipe = $process.StandardInput.BaseStream
        $pipe.Write($header, 0, $header.Length)
        if ($null -ne $Pixels) { $pipe.Write($Pixels, 0, $Pixels.Length) }
        $pipe.Flush()
        if (-not $isCommand) { $process.StandardInput.Close() }
        while (-not $process.WaitForExit(20)) {
            if ($isCommand) {
                [System.Windows.Forms.Application]::DoEvents()
                if ($UiState.Closing) { $process.StandardInput.Close() }
            }
        }
        $readOutput.GetAwaiter().GetResult() | Out-Null
        $diagnostic = $readError.GetAwaiter().GetResult()
        if ($process.ExitCode -ne 0) { throw ('Android worker failed: ' + $diagnostic.Trim()) }
        $bytes = $buffer.ToArray()
        if ($isCommand) {
            $status = ConvertFrom-Json -InputObject $diagnostic
            return [pscustomobject]@{
                ExitCode = $status.ExitCode
                TimedOut = $status.TimedOut
                TimeoutSeconds = $status.TimeoutSeconds
                Bytes = $bytes
                Output = $utf8.GetString($bytes)
                Error = $status.Error
            }
        }
        return (ConvertFrom-Json -InputObject $utf8.GetString($bytes)).value
    }
    finally {
        $process.StandardInput.Close()
        $process.Dispose()
        $buffer.Dispose()
    }
}

function Get-DevToolsDefaultSettings {
    $exportPath = 'E:\BLELogs'
    if (-not (Test-Path -LiteralPath 'E:\' -PathType Container)) {
        $exportPath = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'BLELogs'
    }

    return [pscustomobject]@{
        RemoteLogPath = '/sdcard/Android/data/com.enplus.caro_sdk/files/BLEBluetoothLog'
        ExportPath = $exportPath
        Serial = ''
        # Where "save to computer" in the log viewer last saved; empty until the first save.
        SaveFolder = ''
        # Whether phone screenshots are also kept as files, and in which folder; empty is the desktop.
        ScreenshotSave = $false
        ScreenshotFolder = ''
        # The app whose downloaded AP logs (cache/charger_logs) the log viewer exports.
        ApLogPackage = 'energy.octopus.installer'
        # The project the Bluetooth tools work for: 'octopus' (RemoteLogPath / ApLogPackage above) or 'evchargo'
        # (its own two values below). The BLE analyzer shares this choice.
        BleProject = 'octopus'
        EvchargoRemoteLogPath = '/sdcard/Android/data/cn.enplus.chargein/files/BLEBluetoothLog'
        EvchargoApLogPackage = 'cn.enplus.chargein'
        # APK installs: the options chosen last ("r", "t", "d" for adb install, "c" for clearing the app's data by
        # uninstalling it first, in any mix) and the folder last picked from.
        InstallFlags = 'r'
        ApkFolder = ''
        # Account tool: the app chosen last ('installer' or 'evchargo'), and for each app the server ("dev" or "pre";
        # evchargo's live server is never remembered) and the account it signs in with. The passwords are kept
        # encrypted for the current Windows user (DPAPI), never as plain text.
        AccountApp = 'installer'
        InstallerEnv = 'dev'
        InstallerEmail = ''
        InstallerPassword = ''
        EvchargoEnv = 'dev'
        EvchargoEmail = ''
        EvchargoPassword = ''
        # Remote connection: the computers to connect to with RustDesk (Name, Id, Mode, Relay), never their passwords.
        # Null until the first are saved, so the shortcuts on the desktop are looked at only that long.
        RemoteComputers = $null
    }
}

function Find-AaptPath {
    param(
        [AllowEmptyString()]
        [string]$AdbPath = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='find-aapt'; adb=$AdbPath} }
    # aapt reads an APK's package name and version. It ships with the SDK build-tools; the newest one wins.
    $roots = @()
    if ($AdbPath) { $roots += Split-Path -Parent (Split-Path -Parent $AdbPath) }
    $roots += @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, (Join-Path $env:LOCALAPPDATA 'Android\Sdk'))
    foreach ($root in $roots) {
        if (-not $root) { continue }
        $tools = Join-Path $root 'build-tools'
        if (-not (Test-Path -LiteralPath $tools -PathType Container)) { continue }
        $found = Get-ChildItem -LiteralPath $tools -Directory -ErrorAction SilentlyContinue |
            Sort-Object -Property @{ Expression = { $version = $null; if ([version]::TryParse(($_.Name -replace '-.*$', ''), [ref]$version)) { $version } else { [version]'0.0' } }; Descending = $true } |
            ForEach-Object { Join-Path $_.FullName 'aapt.exe' } |
            Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
            Select-Object -First 1
        if ($found) { return $found }
    }
    return $null
}

function ConvertFrom-ApkBadging {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='badging'; text=$Text} }
    # From "aapt dump badging app.apk".
    $info = [pscustomobject]@{ Package = ''; VersionCode = ''; VersionName = ''; Label = ''; MinSdk = ''; Debuggable = $false; TestOnly = $false }
    foreach ($line in ($Text -split "`r?`n")) {
        if ($line -match "^package: name='([^']*)'") {
            $info.Package = $Matches[1]
            if ($line -match "versionCode='([^']*)'") { $info.VersionCode = $Matches[1] }
            if ($line -match "versionName='([^']*)'") { $info.VersionName = $Matches[1] }
        }
        elseif ($line -match "^application-label:'(.*)'\s*$" -and -not $info.Label) { $info.Label = $Matches[1] }
        elseif ($line -match "^sdkVersion:'(\d+)'") { $info.MinSdk = $Matches[1] }
        elseif ($line -match '^application-debuggable') { $info.Debuggable = $true }
        elseif ($line -match "^testOnly='?-?1'?|testOnly='-1'") { $info.TestOnly = $true }
    }
    return $info
}

function Test-ApkTestOnly {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='test-only'; text=$Text} }
    # From "aapt dump xmltree app.apk AndroidManifest.xml": Android Studio's run builds set android:testOnly to
    # true, which "dump badging" does not show; such an APK installs only with -t.
    return ($Text -match 'android:testOnly\(0x[0-9a-fA-F]+\)=\(type 0x12\)0xffffffff')
}

function Get-InstallWarnings {
    param(
        [AllowNull()]
        $Apk,

        [AllowNull()]
        $Installed,

        [AllowEmptyString()]
        [string]$Flags = ''
    )

    if ($script:DevToolsRustAndroidPath) {
        return Invoke-AndroidCore @{op='install-warnings'; flags=$Flags; apk=$Apk; installed=$Installed}
    }
    # Options this APK needs on this phone but that are not ticked: "t", "r" or "d".
    # Clearing the data uninstalls the old version first, so -r and -d are not needed then.
    $needed = @()
    if ($null -ne $Apk -and $Apk.TestOnly -and -not $Flags.Contains('t')) { $needed += 't' }
    if ($Flags.Contains('c')) { return $needed }
    if ($null -ne $Installed -and -not $Flags.Contains('r')) { $needed += 'r' }
    $apkCode = 0L
    $phoneCode = 0L
    if ($null -ne $Apk -and $null -ne $Installed -and [long]::TryParse([string]$Apk.VersionCode, [ref]$apkCode) -and
        [long]::TryParse([string]$Installed.VersionCode, [ref]$phoneCode) -and $apkCode -lt $phoneCode -and -not $Flags.Contains('d')) {
        $needed += 'd'
    }
    return $needed
}

function ConvertFrom-InstalledPackage {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='installed'; text=$Text} }
    # From "dumpsys package <name> | grep -E 'versionCode=|versionName='"; empty when the app is not installed.
    $code = ''
    $name = ''
    foreach ($line in ($Text -split "`r?`n")) {
        if (-not $code -and $line -match 'versionCode=(\d+)') { $code = $Matches[1] }
        if (-not $name -and $line -match 'versionName=(\S+)') { $name = $Matches[1] }
    }
    if (-not $code) { return $null }
    return [pscustomobject]@{ VersionCode = $code; VersionName = $name }
}

function Get-InstallArguments {
    param(
        [AllowEmptyString()]
        [string]$Flags = '',

        [Parameter(Mandatory = $true)]
        [string]$ApkPath
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='install-arguments'; flags=$Flags; apk=$ApkPath} }
    # "adb install" with the chosen options, always in the order -r -t -d. With "c" the old version is uninstalled first,
    # so keeping its data (-r) does not apply.
    $arguments = @('install')
    foreach ($flag in 'r', 't', 'd') {
        if ($Flags.Contains($flag) -and -not ($flag -eq 'r' -and $Flags.Contains('c'))) { $arguments += '-' + $flag }
    }
    return @($arguments + $ApkPath)
}

function ConvertFrom-UninstallOutput {
    param(
        [AllowEmptyString()]
        [string]$Text = '',

        [int]$ExitCode = 0
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='outcome'; text=$Text; exit=$ExitCode; uninstall=$true} }
    # "adb uninstall <package>" prints "Success", or "Failure [DELETE_FAILED_INTERNAL_ERROR]", or
    # "Failure [not installed for 0]" when the phone does not have the app (nothing to remove, which is fine).
    $lines = @(($Text -split "`r?`n") | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('*') })
    if ($ExitCode -eq 0 -and ($lines -contains 'Success')) {
        return [pscustomobject]@{ Result = 'Removed'; Code = ''; Message = 'Success' }
    }
    $message = @($lines | Where-Object { $_ -match '(?i)failure|failed|error|exception' }) | Select-Object -First 1
    if (-not $message) { $message = if ($lines.Count) { $lines[-1] } else { 'exit code ' + $ExitCode } }
    if ($message -match '(?i)not installed|unknown package') {
        return [pscustomobject]@{ Result = 'NotInstalled'; Code = ''; Message = $message }
    }
    $code = 'UNKNOWN'
    if ($message -match '\[(DELETE_[A-Z_]+)') { $code = $Matches[1] }
    elseif ($message -match "(?i)device '.*' not found|device offline|no devices|unauthorized") { $code = 'DEVICE' }
    return [pscustomobject]@{ Result = 'Failed'; Code = $code; Message = $message }
}

function ConvertFrom-InstallOutput {
    param(
        [AllowEmptyString()]
        [string]$Text = '',

        [int]$ExitCode = 0
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='outcome'; text=$Text; exit=$ExitCode; uninstall=$false} }
    # adb prints "Success", or a line such as
    # "adb: failed to install app.apk: Failure [INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: ...]".
    # Code is the Android error name (or DEVICE / NO_FILE / UNKNOWN); Message is the English line to show as is.
    $lines = @(($Text -split "`r?`n") | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('*') -and $_ -notmatch '^Performing (Streamed|Push) Install' })
    $failure = @($lines | Where-Object { $_ -match '(?i)failure|failed|error|exception' }) | Select-Object -First 1
    if ($ExitCode -eq 0 -and -not $failure -and ($lines -contains 'Success')) {
        return [pscustomobject]@{ Success = $true; Code = ''; Message = 'Success' }
    }
    $message = if ($failure) { $failure } elseif ($lines.Count) { $lines[-1] } else { 'exit code ' + $ExitCode }
    $code = 'UNKNOWN'
    if ($message -match '\[(INSTALL_[A-Z_]+)') { $code = $Matches[1] }
    elseif ($message -match '\b(INSTALL_[A-Z_]+)\b') { $code = $Matches[1] }
    elseif ($message -match "(?i)device '.*' not found|device offline|no devices|device unauthorized|unauthorized") { $code = 'DEVICE' }
    elseif ($message -match '(?i)no such file|cannot stat|failed to stat|does not exist') { $code = 'NO_FILE' }
    return [pscustomobject]@{ Success = $false; Code = $code; Message = $message }
}

function Test-AndroidPackageName {
    param(
        [AllowEmptyString()]
        [string]$Name = ''
    )

    # It goes into a phone shell command, so only a real package name (letters, digits, _ and dots) passes.
    return ($Name -match '^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+$')
}

function ConvertTo-LocalRelativePath {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name
    )

    # "SN123/log 1.zip" from the phone -> "SN123\log 1.zip", with characters Windows refuses in names replaced.
    $parts = foreach ($part in ($Name -split '/')) {
        $clean = ($part -replace '[\\:*?"<>|\x00-\x1f]', '_').Trim().TrimEnd('.')
        if ($clean -and $clean -ne '..') { $clean }
    }
    return (@($parts) -join '\')
}

function Read-DevToolsSettings {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path
    )

    $settings = Get-DevToolsDefaultSettings
    try {
        $saved = [IO.File]::ReadAllText($Path, [Text.Encoding]::UTF8) | ConvertFrom-Json
        foreach ($name in 'RemoteLogPath', 'ExportPath', 'Serial', 'SaveFolder', 'ScreenshotFolder', 'ApLogPackage', 'InstallFlags', 'ApkFolder', 'AccountApp', 'InstallerEnv', 'InstallerEmail', 'InstallerPassword', 'EvchargoEnv', 'EvchargoEmail', 'EvchargoPassword', 'BleProject', 'EvchargoRemoteLogPath', 'EvchargoApLogPackage') {
            $property = $saved.PSObject.Properties[$name]
            if ($name -eq 'InstallFlags' -and $null -ne $property -and $property.Value -is [string] -and $property.Value -notmatch '^[rtdc]*$') {
                continue
            }
            if ($name -eq 'BleProject' -and $null -ne $property -and $property.Value -notin @('octopus', 'evchargo')) {
                continue
            }
            if ($name -in @('InstallerEnv', 'EvchargoEnv') -and $null -ne $property -and $property.Value -notin @('dev', 'pre')) {
                continue
            }
            if ($name -eq 'AccountApp' -and $null -ne $property -and $property.Value -notin @('installer', 'evchargo')) {
                continue
            }
            if ($null -ne $property -and $property.Value -is [string] -and ($name -in @('Serial', 'SaveFolder', 'InstallFlags', 'ApkFolder', 'InstallerEmail', 'InstallerPassword', 'EvchargoEmail', 'EvchargoPassword') -or $property.Value.Trim())) {
                $settings.$name = $property.Value.Trim()
            }
        }
        $property = $saved.PSObject.Properties['ScreenshotSave']
        if ($null -ne $property) { $settings.ScreenshotSave = $property.Value -eq $true -and $property.Value -is [bool] }
        $property = $saved.PSObject.Properties['RemoteComputers']
        if ($null -ne $property -and $property.Value -is [array]) {
            $settings.RemoteComputers = [object[]]@($property.Value | ForEach-Object {
                # Computers saved before there was a choice have no Mode.
                $mode = if ($null -ne $_.PSObject.Properties['Mode']) { [string]$_.Mode } else { '' }
                ConvertTo-RemoteComputer -Name $_.Name -Id $_.Id -Mode $mode -Relay ($_.Relay -eq $true)
            })
        }
    }
    catch {
    }

    return $settings
}

function Save-DevToolsSettings {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path,

        [Parameter(Mandatory = $true)]
        $Settings
    )

    $directory = Split-Path -Parent $Path
    New-Item -ItemType Directory -Path $directory -Force | Out-Null
    $computers = $null
    if ($null -ne $Settings.PSObject.Properties['RemoteComputers'] -and $null -ne $Settings.RemoteComputers) {
        $computers = [object[]]@($Settings.RemoteComputers)
    }
    $json = [pscustomobject]@{
        RemoteLogPath = [string]$Settings.RemoteLogPath
        ExportPath = [string]$Settings.ExportPath
        Serial = [string]$Settings.Serial
        SaveFolder = $(if ($null -ne $Settings.PSObject.Properties['SaveFolder']) { [string]$Settings.SaveFolder } else { '' })
        ScreenshotSave = ($null -ne $Settings.PSObject.Properties['ScreenshotSave'] -and $Settings.ScreenshotSave -eq $true)
        ScreenshotFolder = $(if ($null -ne $Settings.PSObject.Properties['ScreenshotFolder']) { [string]$Settings.ScreenshotFolder } else { '' })
        ApLogPackage = $(if ($null -ne $Settings.PSObject.Properties['ApLogPackage']) { [string]$Settings.ApLogPackage } else { 'energy.octopus.installer' })
        InstallFlags = $(if ($null -ne $Settings.PSObject.Properties['InstallFlags']) { [string]$Settings.InstallFlags } else { 'r' })
        ApkFolder = $(if ($null -ne $Settings.PSObject.Properties['ApkFolder']) { [string]$Settings.ApkFolder } else { '' })
        InstallerEnv = $(if ($null -ne $Settings.PSObject.Properties['InstallerEnv'] -and $Settings.InstallerEnv -in @('dev', 'pre')) { [string]$Settings.InstallerEnv } else { 'dev' })
        InstallerEmail = $(if ($null -ne $Settings.PSObject.Properties['InstallerEmail']) { [string]$Settings.InstallerEmail } else { '' })
        InstallerPassword = $(if ($null -ne $Settings.PSObject.Properties['InstallerPassword']) { [string]$Settings.InstallerPassword } else { '' })
        AccountApp = $(if ($null -ne $Settings.PSObject.Properties['AccountApp'] -and $Settings.AccountApp -eq 'evchargo') { 'evchargo' } else { 'installer' })
        EvchargoEnv = $(if ($null -ne $Settings.PSObject.Properties['EvchargoEnv'] -and $Settings.EvchargoEnv -in @('dev', 'pre')) { [string]$Settings.EvchargoEnv } else { 'dev' })
        EvchargoEmail = $(if ($null -ne $Settings.PSObject.Properties['EvchargoEmail']) { [string]$Settings.EvchargoEmail } else { '' })
        EvchargoPassword = $(if ($null -ne $Settings.PSObject.Properties['EvchargoPassword']) { [string]$Settings.EvchargoPassword } else { '' })
        BleProject = (Get-DevProjectKey -Settings $Settings)
        EvchargoRemoteLogPath = (Get-DevProjectValue -Settings $Settings -Name 'RemoteLogPath' -Project 'evchargo')
        EvchargoApLogPackage = (Get-DevProjectValue -Settings $Settings -Name 'ApLogPackage' -Project 'evchargo')
        RemoteComputers = $computers
    } | ConvertTo-Json -Depth 4
    [IO.File]::WriteAllText($Path, $json, (New-Object Text.UTF8Encoding($false)))
}

function Get-ScreenshotFolder {
    # Where phone screenshots are kept: the chosen folder, or the desktop.
    param([Parameter(Mandatory = $true)] $Settings)

    if ($Settings.ScreenshotFolder) { return $Settings.ScreenshotFolder }
    return [Environment]::GetFolderPath('Desktop')
}

function Get-DevProjectKey {
    param([Parameter(Mandatory = $true)] $Settings)

    $property = $Settings.PSObject.Properties['BleProject']
    if ($null -ne $property -and $property.Value -eq 'evchargo') { return 'evchargo' }
    return 'octopus'
}

function Get-DevProjectValue {
    # The Bluetooth log folder ('RemoteLogPath') or app package ('ApLogPackage') of a project, by default the
    # current one. Octopus keeps the original setting names; evchargo has its own, defaulting to its app.
    param(
        [Parameter(Mandatory = $true)] $Settings,
        [Parameter(Mandatory = $true)][ValidateSet('RemoteLogPath', 'ApLogPackage')][string]$Name,
        [string]$Project = ''
    )

    if (-not $Project) { $Project = Get-DevProjectKey -Settings $Settings }
    $field = if ($Project -eq 'evchargo') { 'Evchargo' + $Name } else { $Name }
    $property = $Settings.PSObject.Properties[$field]
    if ($null -ne $property -and [string]$property.Value) { return [string]$property.Value }
    return [string](Get-DevProjectDefault -Name $Name -Project $Project)
}

function Get-DevProjectDefault {
    param(
        [Parameter(Mandatory = $true)][ValidateSet('RemoteLogPath', 'ApLogPackage')][string]$Name,
        [string]$Project = 'octopus'
    )

    $defaults = Get-DevToolsDefaultSettings
    if ($Project -eq 'evchargo') { return $defaults.('Evchargo' + $Name) }
    return $defaults.$Name
}

function Set-DevProjectValue {
    param(
        [Parameter(Mandatory = $true)] $Settings,
        [Parameter(Mandatory = $true)][ValidateSet('RemoteLogPath', 'ApLogPackage')][string]$Name,
        [Parameter(Mandatory = $true)][string]$Value
    )

    $field = if ((Get-DevProjectKey -Settings $Settings) -eq 'evchargo') { 'Evchargo' + $Name } else { $Name }
    if ($null -eq $Settings.PSObject.Properties[$field]) {
        $Settings | Add-Member -NotePropertyName $field -NotePropertyValue $Value
    }
    else {
        $Settings.$field = $Value
    }
}

function Find-AdbPath {
    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='find-adb'} }
    $command = Get-Command -Name 'adb.exe' -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $command) {
        return $command.Source
    }

    foreach ($sdk in @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, (Join-Path $env:LOCALAPPDATA 'Android\Sdk'))) {
        if (-not $sdk) {
            continue
        }
        $candidate = Join-Path $sdk 'platform-tools\adb.exe'
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $candidate
        }
    }

    return $null
}

function ConvertTo-ProcessArgumentString {
    param(
        [AllowEmptyCollection()]
        [string[]]$Arguments = @()
    )

    # Windows splits a command line by its own quoting rules; quote each argument so paths with spaces stay whole.
    $quoted = foreach ($argument in $Arguments) {
        $text = [string]$argument
        if ($text -ne '' -and $text -notmatch '[\s"]') {
            $text
        }
        else {
            $escaped = [regex]::Replace($text, '(\\*)"', '$1$1\"')
            $escaped = [regex]::Replace($escaped, '(\\+)$', '$1$1')
            '"' + $escaped + '"'
        }
    }

    return (@($quoted) -join ' ')
}

function ConvertFrom-AdbDeviceList {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='devices'; text=$Text} }
    $devices = @()
    foreach ($line in ($Text -split "`r?`n")) {
        $trimmed = $line.Trim()
        if (-not $trimmed -or $trimmed.StartsWith('List of devices') -or $trimmed.StartsWith('*') -or $trimmed.StartsWith('adb ')) {
            continue
        }

        $parts = @($trimmed -split '\s+')
        if ($parts.Count -lt 2) {
            continue
        }

        $model = ''
        foreach ($part in @($parts | Select-Object -Skip 2)) {
            if ($part -match '^model:(.+)$') {
                $model = $Matches[1] -replace '_', ' '
            }
        }

        $devices += [pscustomobject]@{
            Serial = $parts[0]
            State = $parts[1]
            Model = $model
        }
    }

    return $devices
}

function Get-AndroidComponentFromRecord {
    param(
        [AllowEmptyString()]
        [string]$Line = ''
    )

    # ActivityRecord{7a812aa u0 com.example/.MainActivity t4452} and Window{3f2 u0 com.example/com.example.Main}
    if ($Line -match '\{\S+\s+u\d+\s+([^\s/{}]+)/([^\s{}]+)') {
        $package = $Matches[1]
        $class = $Matches[2]
        if ($class.StartsWith('.')) {
            $class = $package + $class
        }

        return [pscustomobject]@{
            Component = $Matches[1] + '/' + $Matches[2]
            Package = $package
            ClassName = $class
        }
    }

    return $null
}

function ConvertFrom-ActivityDump {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='activity'; text=$Text} }
    $lines = @($Text -split "`r?`n" | Where-Object { $_ -match '(?i)topResumedActivity|mResumedActivity|ResumedActivity' } | ForEach-Object { $_.Trim() })
    # The activity the user sees is the top resumed one; older Android versions only report mResumedActivity.
    foreach ($key in 'topResumedActivity', 'mResumedActivity', 'ResumedActivity') {
        foreach ($line in $lines) {
            if ($line -cmatch ('(?:^|[^A-Za-z])' + $key + '\b')) {
                $component = Get-AndroidComponentFromRecord -Line $line
                if ($null -ne $component) {
                    return [pscustomobject]@{ Lines = $lines; Activity = $component }
                }
            }
        }
    }

    return [pscustomobject]@{ Lines = $lines; Activity = $null }
}

function ConvertFrom-WindowFocusDump {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='focus'; text=$Text} }
    $lines = @($Text -split "`r?`n" | Where-Object { $_ -match '(?i)mCurrentFocus|mFocusedApp' } | ForEach-Object { $_.Trim() })
    foreach ($line in $lines) {
        $component = Get-AndroidComponentFromRecord -Line $line
        if ($null -ne $component) {
            return [pscustomobject]@{ Lines = $lines; Activity = $component }
        }
    }

    return [pscustomobject]@{ Lines = $lines; Activity = $null }
}

function ConvertFrom-TaskDump {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='tasks'; text=$Text} }
    # Task stacks from "dumpsys activity activities": each "Task{... #id ...}" (TaskRecord before Android 10)
    # is followed by its "Hist #n: ActivityRecord{...}" lines, top of the stack first. Tasks are listed most
    # recent first. Samsung prints the hierarchy a second time; a task seen before is not added again, and
    # tasks without activities (empty split-screen and freeform containers) are left out.
    $tasks = New-Object System.Collections.Generic.List[object]
    $byId = @{}
    $current = $null
    $resumed = ''
    foreach ($line in ($Text -split "`r?`n")) {
        if (-not $resumed -and $line -match '(?:topResumedActivity|mResumedActivity|ResumedActivity)[=:]\s*ActivityRecord\{(\S+)') {
            $resumed = $Matches[1]
        }
        if ($line -match '^\s*(?:\*\s+)?(?:Task|TaskRecord)\{\S+ #(\d+)\s*([^}]*)\}') {
            $id = [int]$Matches[1]
            $attributes = ' ' + $Matches[2]
            if ($byId.ContainsKey($id)) {
                $current = $byId[$id]
                continue
            }
            $affinity = ''
            if ($attributes -match '\sA=(?:\d+:)?([^\s}]+)') { $affinity = $Matches[1] }
            elseif ($attributes -match '\sI=([^/\s}]+)') { $affinity = $Matches[1] }
            $current = [pscustomobject]@{
                Id = $id
                Type = $(if ($attributes -match '\stype=(\S+)') { $Matches[1] } else { '' })
                Affinity = $affinity
                Visible = ($attributes -match '\svisible=true')
                Activities = (New-Object System.Collections.Generic.List[object])
            }
            $byId[$id] = $current
            $tasks.Add($current)
            continue
        }
        if ($null -ne $current -and $line -match '^\s*(?:\*\s+)?Hist\s+#\d+:\s+ActivityRecord\{(\S+)\s+u\d+\s+([^\s/{}]+)/([^\s{}]+)') {
            $package = $Matches[2]
            $class = $Matches[3]
            if ($class.StartsWith('.')) {
                $class = $package + $class
            }
            $current.Activities.Add([pscustomobject]@{
                Record = $Matches[1]
                Package = $package
                ClassName = $class
                ShortName = $class.Substring($class.LastIndexOf('.') + 1)
                Resumed = $false
            })
        }
    }

    foreach ($task in $tasks) {
        foreach ($activity in $task.Activities) {
            $activity.Resumed = ($resumed -ne '' -and $activity.Record -eq $resumed)
        }
    }
    return @($tasks | Where-Object { $_.Activities.Count -gt 0 })
}

function Find-SecureWindows {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='secure-windows'; text=$Text} }
    # Windows on screen that forbid screen capture (flag SECURE), from
    # "dumpsys window windows | grep -E '^  Window #|fl=|isOnScreen='". While one is shown, Xiaomi phones
    # refuse every screenshot; "InputMethod" is the keyboard, e.g. MIUI's security keyboard on a password box.
    $found = New-Object System.Collections.Generic.List[string]
    $name = $null
    $secure = $false
    foreach ($line in ($Text -split "`r?`n")) {
        if ($line -match '^\s*Window #\d+ Window\{\S+ u\d+ ([^}]+)\}') {
            $name = $Matches[1].Trim()
            $secure = $false
            continue
        }
        if ($null -eq $name) {
            continue
        }
        if ($line -match '^\s*fl=') {
            $secure = $line -match '(?:^|\s)SECURE(?:\s|$)'
        }
        elseif ($line -match 'isOnScreen=true' -and $secure -and -not $found.Contains($name)) {
            $found.Add($name)
        }
    }
    return $found.ToArray()
}

function Get-GradleUserHomes {
    # Where Gradle keeps its caches and daemon logs: GRADLE_USER_HOME (read from the registry too, in case it changed
    # after this tool started) and the default ~/.gradle.
    $homes = @()
    foreach ($scope in 'Process', 'User', 'Machine') {
        $value = [Environment]::GetEnvironmentVariable('GRADLE_USER_HOME', $scope)
        if ($value) { $homes += [Environment]::ExpandEnvironmentVariables($value) }
    }
    if ($env:USERPROFILE) { $homes += Join-Path $env:USERPROFILE '.gradle' }
    return @($homes | Select-Object -Unique)
}

function Get-GradleDaemonLogs {
    param(
        [AllowEmptyCollection()]
        [string[]]$GradleHomes = @()
    )

    # Every Gradle daemon writes daemon\<version>\daemon-<pid>.out.log in its Gradle user home as it starts. The file
    # names a daemon whose command line cannot be read: one started by an Android Studio that runs as administrator.
    $logs = @()
    foreach ($gradleHome in @($GradleHomes | Where-Object { $_ } | Select-Object -Unique)) {
        $daemonFolder = Join-Path $gradleHome 'daemon'
        if (-not (Test-Path -LiteralPath $daemonFolder -PathType Container)) {
            continue
        }
        foreach ($file in @(Get-ChildItem -LiteralPath $daemonFolder -Filter 'daemon-*.out.log' -Recurse -File -ErrorAction SilentlyContinue)) {
            if ($file.Name -match '^daemon-(\d{1,9})\.out\.log$') {
                $logs += [pscustomobject]@{
                    ProcessId = [int]$Matches[1]
                    Version = $(if ($file.Directory.Name -match '^\d+(?:\.\d+)+$') { $file.Directory.Name } else { '' })
                    Created = $file.CreationTime
                    GradleHome = $gradleHome
                }
            }
        }
    }
    return $logs
}

function Get-ProcessField {
    param($Process, [string]$Name)

    # Process records from tests carry only some fields.
    $property = $Process.PSObject.Properties[$Name]
    if ($null -eq $property) { return $null }
    return $property.Value
}

function Select-GradleProcesses {
    param(
        [AllowEmptyCollection()]
        [object[]]$Processes = @(),

        [AllowEmptyCollection()]
        [int[]]$ExcludeIds = @(),

        # Daemon log files (Get-GradleDaemonLogs), for daemons whose command line cannot be read.
        [AllowEmptyCollection()]
        [object[]]$DaemonLogs = @()
    )

    if ($script:DevToolsRustAndroidPath) {
        # Keep the original timestamps for the Windows PID reuse check. Only Java
        # command lines are needed by the classifier, not those of unrelated apps.
        $createdById = @{}
        $rows = @(foreach ($item in $Processes) {
            if ($null -eq $item) { continue }
            $created = Get-ProcessField $item 'CreationDate'
            $createdById[[int]$item.ProcessId] = $created
            $parent = Get-ProcessField $item 'ParentProcessId'
            $command = ''
            if ($item.Name -in @('java.exe','javaw.exe')) { $command = [string](Get-ProcessField $item 'CommandLine') }
            @{
                pid = [int]$item.ProcessId
                parent = $parent
                name = [string]$item.Name
                command = $command
                created = if ($null -ne $created) { ([datetime]$created).Ticks } else { $null }
            }
        })
        $logs = @(foreach ($log in $DaemonLogs) {
            $created = Get-ProcessField $log 'Created'
            @{
                pid = [int]$log.ProcessId
                version = [string]$log.Version
                home = [string](Get-ProcessField $log 'GradleHome')
                created = if ($null -ne $created) { ([datetime]$created).Ticks } else { $null }
            }
        })
        $targets = @(Invoke-AndroidCore @{op='gradle'; processes=$rows; logs=$logs; excluded=$ExcludeIds})
        foreach ($target in $targets) {
            Add-Member -InputObject $target -MemberType NoteProperty -Name Created -Value $createdById[[int]$target.ProcessId]
        }
        return $targets
    }

    # Only build processes: Gradle daemons, wrappers and workers, and the Kotlin compile daemon they start.
    # Android Studio itself and unrelated Java programs are left running.
    $selected = @()
    foreach ($process in $Processes) {
        if ($null -eq $process -or $ExcludeIds -contains [int]$process.ProcessId) {
            continue
        }

        $name = ([string]$process.Name).ToLowerInvariant()
        $commandLine = [string]$process.CommandLine
        $created = Get-ProcessField $process 'CreationDate'
        $logVersion = ''
        $logHome = ''
        $kind = $null
        if ($name -in @('java.exe', 'javaw.exe')) {
            if ($commandLine -match '(?i)KotlinCompileDaemon|org\.jetbrains\.kotlin\.daemon') {
                $kind = 'Kotlin'
            }
            elseif ($commandLine -match '(?i)GradleDaemon|org\.gradle\.launcher\.daemon') {
                $kind = 'Daemon'
            }
            elseif ($commandLine -match '(?i)GradleWrapperMain|org\.gradle\.wrapper') {
                $kind = 'Wrapper'
            }
            elseif ($commandLine -match '(?i)GradleWorkerMain|org\.gradle\.process\.internal\.worker') {
                $kind = 'Worker'
            }
            elseif ($commandLine -match '(?i)org\.gradle\.|gradle-launcher') {
                $kind = 'Gradle'
            }
            elseif ([string]::IsNullOrWhiteSpace($commandLine)) {
                # Unreadable: a daemon only if its log file was made as it started (seconds after the process), not
                # an old log of a process that had the same ID.
                foreach ($log in $DaemonLogs) {
                    if ([int]$log.ProcessId -ne [int]$process.ProcessId) { continue }
                    if ($null -ne $created -and $null -ne $log.Created) {
                        $delay = ([datetime]$log.Created - [datetime]$created).TotalSeconds
                        if ($delay -lt -5 -or $delay -gt 300) { continue }
                    }
                    $kind = 'Daemon'
                    $logVersion = [string]$log.Version
                    $logHome = [string](Get-ProcessField $log 'GradleHome')
                    break
                }
            }
        }
        elseif ($name -in @('gradle.exe', 'gradlew.exe')) {
            $kind = 'Gradle'
        }

        if ($null -eq $kind) {
            continue
        }

        $version = $logVersion
        if ($commandLine -match '(?i)GradleDaemon\s+(\d+(?:\.\d+)+)' -or
            $commandLine -match '(?i)gradle-launcher-(\d+(?:\.\d+)+)' -or
            $commandLine -match '(?i)kotlin-(?:compiler|daemon)[\w-]*?-(\d+(?:\.\d+)+)' -or
            $commandLine -match '(?i)gradle-(\d+(?:\.\d+)+)-(?:bin|all)') {
            $version = $Matches[1]
        }

        $selected += [pscustomobject]@{
            ProcessId = [int]$process.ProcessId
            Kind = $kind
            Version = $version
            Name = [string]$process.Name
            Created = $created
            GradleHome = $logHome
        }
    }

    # What those processes started, at any depth: aapt2, and the Kotlin daemon or workers of a daemon whose command
    # line cannot be read; they keep files in the build folders locked. Not adb (its server is shared with Android
    # Studio and this tool) and not the console host (it ends with its process).
    $parents = @{}
    foreach ($item in $selected) { $parents[$item.ProcessId] = $item.Created }
    do {
        $added = $false
        foreach ($process in $Processes) {
            if ($null -eq $process) { continue }
            $id = [int]$process.ProcessId
            $parentId = Get-ProcessField $process 'ParentProcessId'
            if ($parents.ContainsKey($id) -or $ExcludeIds -contains $id -or $null -eq $parentId -or -not $parents.ContainsKey([int]$parentId)) {
                continue
            }
            if (([string]$process.Name).ToLowerInvariant() -in @('adb.exe', 'conhost.exe', 'studio64.exe', 'studio.exe')) {
                continue
            }
            # A child is never older than its parent; an older one only has the ID of a parent that has ended.
            $created = Get-ProcessField $process 'CreationDate'
            $parentCreated = $parents[[int]$parentId]
            if ($null -ne $created -and $null -ne $parentCreated -and [datetime]$created -lt [datetime]$parentCreated) {
                continue
            }
            $selected += [pscustomobject]@{
                ProcessId = $id
                Kind = 'Child'
                Version = ''
                Name = [string]$process.Name
                Created = $created
                GradleHome = ''
            }
            $parents[$id] = $created
            $added = $true
        }
    } while ($added)

    return $selected
}

function Find-GradleLauncher {
    param(
        [AllowEmptyString()][string]$GradleHome = '',
        [AllowEmptyString()][string]$Version = ''
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='launcher'; home=$GradleHome; version=$Version} }
    # gradle.bat of exactly this version, as the Gradle wrapper unpacked it; empty when it is not there.
    if (-not $GradleHome -or $Version -notmatch '^\d+(?:\.\d+)+$') { return '' }
    $pattern = Join-Path $GradleHome ('wrapper\dists\gradle-' + $Version + '-*\*\gradle-' + $Version + '\bin\gradle.bat')
    $file = @(Get-ChildItem -Path $pattern -File -ErrorAction SilentlyContinue) | Select-Object -First 1
    if ($null -eq $file) { return '' }
    return $file.FullName
}

function Find-JavaHome {
    # A Java for gradle.bat: JAVA_HOME, else the one Android Studio brings. Empty leaves it to the java on the PATH.
    $candidates = @($env:JAVA_HOME)
    $studio = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Android Studio' -ErrorAction SilentlyContinue
    if ($null -ne $studio -and $null -ne $studio.PSObject.Properties['Path']) { $candidates += Join-Path ([string]$studio.Path) 'jbr' }
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath (Join-Path $candidate 'bin\java.exe') -PathType Leaf)) { return $candidate }
    }
    return ''
}

function Test-RemoteLogPath {
    param(
        [AllowEmptyString()]
        [string]$Path = ''
    )

    # The path goes into a phone shell command inside single quotes, so characters that could end the
    # quoting or start another command are refused.
    return ($Path -match '^/.' -and $Path -notmatch '[''"`$;&|<>\\\r\n*?]')
}

function Test-LocalExportPath {
    param(
        [AllowEmptyString()]
        [string]$Path = ''
    )

    if ($Path -notmatch '^(?:[A-Za-z]:\\|\\\\[^\\]+\\[^\\]+)') {
        return $false
    }
    return ($Path.IndexOfAny([IO.Path]::GetInvalidPathChars()) -lt 0 -and $Path.IndexOf('*') -lt 0 -and $Path.IndexOf('?') -lt 0)
}

function Get-DeviceFolderName {
    param(
        [AllowEmptyString()]
        [string]$Model = '',

        [Parameter(Mandatory = $true)]
        [string]$Serial
    )

    # One folder per phone, so logs from two phones exported to the same place never mix.
    $name = if ($Model) { $Model + '_' + $Serial } else { $Serial }
    $name = ($name -replace '[\\/:*?"<>|\s.]+', '_').Trim('_')
    if (-not $name) {
        $name = 'phone'
    }
    return $name
}

function ConvertFrom-RemoteFileStat {
    param(
        [AllowEmptyString()]
        [string]$Text = '',

        [Parameter(Mandatory = $true)]
        [string]$Root
    )

    if ($script:DevToolsRustAndroidPath) {
        $files = @(Invoke-AndroidCore @{op='file-listing'; text=$Text; directory=$Root; recursive=$true})
        foreach ($file in $files) { $file.Modified = [DateTimeOffset]::FromUnixTimeSeconds([int64]$file.Modified).LocalDateTime }
        return @($files | Sort-Object -Property Modified,Name -Descending)
    }
    # Lines from: find <root> -type f -exec stat -c '%s %Y %n' {} +
    # The root may be relative, as in an app's own folder read through run-as ("cache/charger_logs").
    $prefix = $Root.TrimEnd('/') + '/'
    $files = @()
    foreach ($line in ($Text -split "`r?`n")) {
        if ($line -notmatch '^(\d+)\s+(\d+)\s+(\S.*?)\s*$') {
            continue
        }

        $path = $Matches[3]
        $relative = if ($path.StartsWith($prefix)) { $path.Substring($prefix.Length) } else { $path }
        $files += [pscustomobject]@{
            Path = $path
            Name = $relative
            Leaf = $path.Substring($path.LastIndexOf('/') + 1)
            Size = [int64]$Matches[1]
            Modified = [DateTimeOffset]::FromUnixTimeSeconds([int64]$Matches[2]).LocalDateTime
        }
    }

    return @($files | Sort-Object -Property @{ Expression = 'Modified'; Descending = $true }, @{ Expression = 'Name'; Descending = $true })
}

function Test-RemoteBrowsePath {
    param(
        [AllowEmptyString()]
        [string]$Path = ''
    )

    # Browsing also allows the phone's root folder.
    return ($Path -eq '/' -or (Test-RemoteLogPath -Path $Path))
}

function ConvertTo-RemotePath {
    param(
        [AllowEmptyString()]
        [string]$Path = ''
    )

    # "/sdcard//Download/" -> "/sdcard/Download"; the root stays "/".
    $clean = ($Path.Trim() -replace '/{2,}', '/')
    if ($clean.Length -gt 1) {
        $clean = $clean.TrimEnd('/')
    }
    return $clean
}

function Get-RemoteParentPath {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Path
    )

    $clean = ConvertTo-RemotePath -Path $Path
    $cut = $clean.LastIndexOf('/')
    if ($clean -eq '/' -or $cut -lt 0) {
        return $null
    }
    if ($cut -eq 0) {
        return '/'
    }
    return $clean.Substring(0, $cut)
}

function Join-RemotePath {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Directory,

        [Parameter(Mandatory = $true)]
        [string]$Name
    )

    if ($Directory -eq '/') {
        return '/' + $Name
    }
    return $Directory.TrimEnd('/') + '/' + $Name
}

function ConvertFrom-RemoteDirListing {
    param(
        [AllowEmptyString()]
        [string]$Text = '',

        [Parameter(Mandatory = $true)]
        [string]$Directory
    )

    if ($script:DevToolsRustAndroidPath) {
        $entries = @(Invoke-AndroidCore @{op='file-listing'; text=$Text; directory=$Directory; recursive=$false})
        foreach ($entry in $entries) { $entry.Modified = [DateTimeOffset]::FromUnixTimeSeconds([int64]$entry.Modified).LocalDateTime }
        return @($entries | Sort-Object -Property @{ Expression='IsDirectory'; Descending=$true }, @{ Expression='Modified'; Descending=$true }, Name)
    }
    # Lines from: cd <dir> && find . -mindepth 1 -maxdepth 1 -exec stat -L -c '%F|%s|%Y|%n' {} +
    # Folders come first, then files; both newest first, as logs are usually read from the latest.
    $entries = @()
    foreach ($line in ($Text -split "`r?`n")) {
        $parts = $line.Split([char[]]@('|'), 4)
        if ($parts.Count -ne 4 -or $parts[1] -notmatch '^\d+$' -or $parts[2] -notmatch '^\d+$' -or -not $parts[3].StartsWith('./')) {
            continue
        }
        $name = $parts[3].Substring(2).TrimEnd()
        if (-not $name) {
            continue
        }
        $entries += [pscustomobject]@{
            Name = $name
            Path = Join-RemotePath -Directory $Directory -Name $name
            IsDirectory = ($parts[0] -eq 'directory')
            Size = [int64]$parts[1]
            Modified = [DateTimeOffset]::FromUnixTimeSeconds([int64]$parts[2]).LocalDateTime
        }
    }

    return @($entries | Sort-Object -Property @{ Expression = 'IsDirectory'; Descending = $true }, @{ Expression = 'Modified'; Descending = $true }, @{ Expression = 'Name'; Descending = $false })
}

function Test-TextContent {
    param(
        [byte[]]$Bytes = @()
    )

    # A NUL byte early in the file means it is not a text log (an image, a database, ...).
    $limit = [Math]::Min($Bytes.Length, 8192)
    for ($i = 0; $i -lt $limit; $i++) {
        if ($Bytes[$i] -eq 0) {
            return $false
        }
    }
    return $true
}

function Get-ImageRowHashes {
    param(
        [Parameter(Mandatory = $true)]
        [System.Drawing.Bitmap]$Bitmap
    )

    # One 64-bit fingerprint per pixel row. The right 7% is left out so a scroll bar fading at the edge does
    # not make otherwise identical rows look different; the left edge counts, so rounded corners drawn at the
    # edge of a list are noticed.
    $width = $Bitmap.Width
    $height = $Bitmap.Height
    $data = $Bitmap.LockBits([System.Drawing.Rectangle]::new(0, 0, $width, $height), [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    try {
        $stride = $data.Stride
        $bytes = New-Object byte[] ($stride * $height)
        [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
    }
    finally {
        $Bitmap.UnlockBits($data)
    }

    if ($script:DevToolsRustAndroidPath) {
        $query = @{op='hashes'; width=$width; height=$height; stride=$stride}
        return ,([long[]]@(Invoke-AndroidCore -Request $query -Pixels $bytes))
    }

    $left = 0
    $count = [Math]::Max(4, ([int]($width * 0.93)) * 4)
    $md5 = [System.Security.Cryptography.MD5]::Create()
    try {
        $hashes = New-Object long[] $height
        for ($y = 0; $y -lt $height; $y++) {
            $hashes[$y] = [BitConverter]::ToInt64($md5.ComputeHash($bytes, $y * $stride + $left, $count), 0)
        }
    }
    finally {
        $md5.Dispose()
    }
    return , $hashes
}

function Get-StaticBottomRows {
    param(
        [Parameter(Mandatory = $true)]
        [object[]]$RowHashes
    )

    if ($script:DevToolsRustAndroidPath) { return Invoke-AndroidCore @{op='bottom'; frames=$RowHashes} }
    # Rows at the bottom that never change between screens: the navigation bar, a bottom tab bar.
    $height = $RowHashes[0].Length
    $static = [int]($height / 3)
    for ($i = 1; $i -lt $RowHashes.Count; $i++) {
        $previous = $RowHashes[$i - 1]
        $next = $RowHashes[$i]
        $same = 0
        while ($same -lt $static -and $previous[$height - 1 - $same] -eq $next[$height - 1 - $same]) {
            $same++
        }
        $static = [Math]::Min($static, $same)
    }
    return $static
}

function Find-ScrollOffset {
    param(
        [Parameter(Mandatory = $true)]
        [long[]]$Previous,

        [Parameter(Mandatory = $true)]
        [long[]]$Next,

        # Rows from this one down are fixed (navigation bar) and take no part.
        [Parameter(Mandatory = $true)]
        [int]$ContentBottom,

        [int]$MinimumVotes = 8
    )

    if ($script:DevToolsRustAndroidPath) {
        return Invoke-AndroidCore @{op='offset'; previous=$Previous; next=$Next; bottom=$ContentBottom; minimum=$MinimumVotes}
    }
    # A row that occurs exactly once on the previous screen and again on the next screen tells how far the
    # page moved. Blank rows occur many times and are ignored. The distance most rows agree on wins.
    $positions = @{}
    for ($y = 0; $y -lt $ContentBottom; $y++) {
        $key = $Previous[$y]
        if ($positions.ContainsKey($key)) { $positions[$key] = -1 } else { $positions[$key] = $y }
    }
    $votes = @{}
    $total = 0
    for ($y = 0; $y -lt $ContentBottom; $y++) {
        $key = $Next[$y]
        if ($positions.ContainsKey($key) -and $positions[$key] -gt $y) {
            $distance = $positions[$key] - $y
            if ($votes.ContainsKey($distance)) { $votes[$distance]++ } else { $votes[$distance] = 1 }
            $total++
        }
    }
    if ($total -eq 0) {
        return 0
    }
    $best = $votes.GetEnumerator() | Sort-Object -Property Value -Descending | Select-Object -First 1
    if ($best.Value -lt $MinimumVotes -or $best.Value -lt ($total * 0.3)) {
        return 0
    }
    return [int]$best.Key
}

function Get-JoinRow {
    param(
        [Parameter(Mandatory = $true)]
        [long[]]$Previous,

        [Parameter(Mandatory = $true)]
        [long[]]$Next,

        [Parameter(Mandatory = $true)]
        [int]$Offset,

        # Rows from this one down are the fixed bottom bar.
        [Parameter(Mandatory = $true)]
        [int]$ContentBottom,

        [int]$Run = 6
    )

    if ($script:DevToolsRustAndroidPath) {
        return Invoke-AndroidCore @{op='join'; previous=$Previous; next=$Next; bottom=$ContentBottom; offset=$Offset; run=$Run}
    }
    # The row of the previous screen where the next screen takes over: just below the lowest stretch where
    # both screens show the same page rows. Rows under it can carry effects drawn at the edge of a list
    # (Samsung rounds the list's corners there), which are not part of the page.
    for ($row = $ContentBottom - 1; $row - $Offset - $Run -ge 0; $row--) {
        $same = $true
        for ($k = 0; $k -lt $Run; $k++) {
            if ($Previous[$row - $k] -ne $Next[$row - $k - $Offset]) {
                $same = $false
                break
            }
        }
        if ($same) {
            return $row + 1
        }
    }
    return $ContentBottom
}

function Join-ScrollFrames {
    param(
        [Parameter(Mandatory = $true)]
        [System.Drawing.Bitmap[]]$Frames,

        # Offsets[i] is how far frame i moved compared with frame i-1; Offsets[0] is unused.
        [Parameter(Mandatory = $true)]
        [int[]]$Offsets,

        # JoinRows[i] is the row of frame i-1 where frame i takes over; JoinRows[0] is unused.
        [Parameter(Mandatory = $true)]
        [int[]]$JoinRows
    )

    # The first screen down to the first join, then from each later screen the rows between its two joins,
    # and the last screen down to its bottom edge (which includes the fixed bottom bar once).
    $width = $Frames[0].Width
    $height = $Frames[0].Height
    $layout = $null
    if ($script:DevToolsRustAndroidPath) {
        $layout = Invoke-AndroidCore @{op='layout'; height=$height; offsets=$Offsets; joins=$JoinRows}
        $total = [int]$layout.Height
    }
    else {
        $total = $height
        for ($i = 1; $i -lt $Frames.Count; $i++) {
            $total += $Offsets[$i]
        }
    }
    $result = New-Object System.Drawing.Bitmap($width, $total, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [System.Drawing.Graphics]::FromImage($result)
    try {
        $graphics.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
        $pixel = [System.Drawing.GraphicsUnit]::Pixel
        $top = 0
        for ($i = 0; $i -lt $Frames.Count; $i++) {
            if ($layout) {
                $from = [int]$layout.Rows[$i].From
                $rows = [int]$layout.Rows[$i].Count
                $top = [int]$layout.Rows[$i].Top
            }
            else {
                $from = if ($i -eq 0) { 0 } else { $JoinRows[$i] - $Offsets[$i] }
                $to = if ($i -eq $Frames.Count - 1) { $height } else { $JoinRows[$i + 1] }
                $rows = $to - $from
            }
            if ($rows -gt 0) {
                $graphics.DrawImage($Frames[$i], [System.Drawing.Rectangle]::new(0, $top, $width, $rows), [System.Drawing.Rectangle]::new(0, $from, $width, $rows), $pixel)
                $top += $rows
            }
        }
    }
    finally {
        $graphics.Dispose()
    }
    return $result
}

function Format-ByteSize {
    param(
        [int64]$Bytes
    )

    if ($Bytes -ge 1MB) {
        return ('{0:N1} MB' -f ($Bytes / 1MB))
    }
    if ($Bytes -ge 1KB) {
        return ('{0:N0} KB' -f [Math]::Ceiling($Bytes / 1KB))
    }
    return ([string]$Bytes + ' B')
}

function Get-FastStartupState {
    param(
        [string]$Root = ($env:SystemDrive + '\'),

        # Windows' own switch for fast startup; it only counts while hibernation is on.
        $Boot = [Microsoft.Win32.Registry]::GetValue('HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Power', 'HiberbootEnabled', $null)
    )

    # Hibernation is on as long as its file is there. Listing the folder shows it without administrator rights.
    $files = @([IO.DirectoryInfo]::new($Root).GetFiles('hiberfil.sys'))
    $bytes = if ($files.Count) { $files[0].Length } else { 0 }
    return [pscustomobject]@{
        Hibernation = ($files.Count -gt 0)
        FastStartup = ($files.Count -gt 0 -and $Boot -ne 0)
        Drive = $Root.Substring(0, 1)
        Size = '{0:N1} GB' -f ($bytes / 1GB)
    }
}

function Format-LogLines {
    param(
        [AllowEmptyCollection()]
        [string[]]$Lines = @()
    )

    # "[time] [CONNECT] ..." and "[time] [DISCONNECT] ..." start their text at different columns, so the
    # boxes drawn after the tag do not line up. Padding every tag to the widest one in the file aligns them.
    $pattern = New-Object System.Text.RegularExpressions.Regex('^(\[[^\]]*\]) (\[[A-Za-z][A-Za-z0-9_]{0,15}\]) ?(.*)$')
    $width = 0
    foreach ($line in $Lines) {
        $match = $pattern.Match($line)
        if ($match.Success -and $match.Groups[2].Length -gt $width) {
            $width = $match.Groups[2].Length
        }
    }
    if ($width -eq 0) {
        return $Lines
    }

    $formatted = New-Object System.Collections.Generic.List[string]
    foreach ($line in $Lines) {
        $match = $pattern.Match($line)
        if ($match.Success) {
            $formatted.Add($match.Groups[1].Value + ' ' + $match.Groups[2].Value.PadRight($width) + ' ' + $match.Groups[3].Value)
        }
        else {
            $formatted.Add($line)
        }
    }
    return $formatted.ToArray()
}

function Select-LogLines {
    param(
        [AllowEmptyCollection()]
        [string[]]$Lines = @(),

        [AllowEmptyString()]
        [string]$Filter = ''
    )

    if (-not $Filter) {
        return $Lines
    }
    # A plain loop: logs reach tens of thousands of lines and the pipeline is several times slower.
    $matched = New-Object System.Collections.Generic.List[string]
    foreach ($line in $Lines) {
        if ($line.IndexOf($Filter, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            $matched.Add($line)
        }
    }
    return $matched.ToArray()
}

# ---------------- Installer account ----------------

function Get-InstallerApiHosts {
    # The installer app's servers; the account tool signs in and deregisters against one of them.
    return [ordered]@{
        dev = 'https://oversea.dev.en-plus.cn/EuChargeApp/'
        pre = 'https://oversea.pre.en-plus.cn/EuChargeApp/'
    }
}

function Get-InstallerApiHeaders {
    # The headers the installer app sends with every request.
    return [ordered]@{
        fromApp = 'Installer'
        clientType = 'ANDROID'
        'Accept-Language' = 'en'
        timeZoneId = 'Asia/Shanghai'
        appVersion = '1.1.0'
    }
}

function Get-InstallerServerPoint {
    # The server's public key (an uncompressed P-256 point, 65 bytes) from its certificate for sensitive data,
    # the same certificate the app uses to encrypt the email and password.
    $certificate = @(
        'MIIC5TCCAougAwIBAgIUEHHTgZYI5h2GuNX8XEutOWJlR50wCgYIKoZIzj0EAwIw'
        'gcYxCzAJBgNVBAYTAkNOMRIwEAYDVQQIDAlHYXVuZ2RvbmcxETAPBgNVBAcMCFNo'
        'ZW56aGVuMSUwIwYDVQQKDBxTaGVuemhlbiBFTiBQbHVzIFRlY2ggQ28gTHRkMQsw'
        'CQYDVQQLDAJJVDEzMDEGA1UEAwwqRW5wbHVzIGluc3RhbGxlciBzZW5zaXRpdmUg'
        'ZGF0YSBlbmNyeXB0aW9uMScwJQYJKoZIhvcNAQkBFhhjaGFvLmRlbmdAZW4tcGx1'
        'cy5jb20uY24wIBcNMjYwNjE1MDYyNTUwWhgPMjA2NjA2MTUwNjI1NTBaMIHGMQsw'
        'CQYDVQQGEwJDTjESMBAGA1UECAwJR2F1bmdkb25nMREwDwYDVQQHDAhTaGVuemhl'
        'bjElMCMGA1UECgwcU2hlbnpoZW4gRU4gUGx1cyBUZWNoIENvIEx0ZDELMAkGA1UE'
        'CwwCSVQxMzAxBgNVBAMMKkVucGx1cyBpbnN0YWxsZXIgc2Vuc2l0aXZlIGRhdGEg'
        'ZW5jcnlwdGlvbjEnMCUGCSqGSIb3DQEJARYYY2hhby5kZW5nQGVuLXBsdXMuY29t'
        'LmNuMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEsptSiTz9COauaEwfXm3yBv2w'
        'M99iax7uqLM9ADEMLEUSGB9KFGn16KAOS9vKBEuWj6QVZu6OHt2M8BuPqVhd0qNT'
        'MFEwHQYDVR0OBBYEFByMHKshRDRjbaxhf6MYZVc6R1YaMB8GA1UdIwQYMBaAFByM'
        'HKshRDRjbaxhf6MYZVc6R1YaMA8GA1UdEwEB/wQFMAMBAf8wCgYIKoZIzj0EAwID'
        'SAAwRQIhAKnm5x4zNWb2wdSYBLDQEGnpC1n1NQasnZVkX++TPshFAiB54QAQmOtA'
        'PMZb9vUAIZQJKZHX/cGj4e7m7VNbZwFP6g=='
    ) -join ''
    $cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2(, [Convert]::FromBase64String($certificate))
    try {
        return , $cert.PublicKey.EncodedKeyValue.RawData
    }
    finally {
        $cert.Dispose()
    }
}

function Initialize-InstallerEcc {
    if ('InstallerEcc' -as [type]) { return }
    # The app's encryption: an ephemeral ECDH P-256 key, HKDF-SHA256, then AES-256-GCM.
    # Output: base64(ephemeral public point 65 + IV 12 + ciphertext + tag 16). .NET Framework has no AesGcm,
    # so GCM is built from AES-ECB blocks.
    Import-CSharp -Name 'Codex.InstallerEcc' -Path (Join-Path $PSScriptRoot 'InstallerEcc.cs.txt') -Reference @('System.dll', 'System.Core.dll')
}

function ConvertTo-InstallerCipherText {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Text,

        # The server's public point; the installer server's own key by default.
        [byte[]]$ServerPoint = $null
    )

    Initialize-InstallerEcc
    if ($null -eq $ServerPoint) { $ServerPoint = Get-InstallerServerPoint }
    return [InstallerEcc]::Encrypt($Text, $ServerPoint)
}

function ConvertFrom-InstallerResponse {
    param(
        [AllowEmptyString()]
        [string]$Text = '',

        [int]$StatusCode = 200
    )

    # The server answers {"code":2000,"message":"...","data":{...}}; 2000 means success.
    $result = [pscustomobject]@{ Ok = $false; Status = $StatusCode; Code = ''; Message = ''; Token = ''; UserId = ''; OrderId = ''; Data = $null; Raw = $Text.Trim() }
    $json = $null
    try { $json = $Text | ConvertFrom-Json } catch { }
    if ($json -isnot [pscustomobject]) {
        if ($StatusCode -ne 200) { $result.Code = 'HTTP ' + $StatusCode }
        return $result
    }
    $code = $json.PSObject.Properties['code']
    if ($null -ne $code -and $null -ne $code.Value) { $result.Code = [string]$code.Value }
    elseif ($StatusCode -ne 200) { $result.Code = 'HTTP ' + $StatusCode }
    foreach ($name in 'message', 'msg') {
        $message = $json.PSObject.Properties[$name]
        if ($null -ne $message -and $message.Value) { $result.Message = [string]$message.Value; break }
    }
    $data = $json.PSObject.Properties['data']
    if ($null -ne $data -and $data.Value -is [pscustomobject]) {
        $result.Data = $data.Value
        $token = $data.Value.PSObject.Properties['token']
        if ($null -ne $token -and $null -ne $token.Value) { $result.Token = [string]$token.Value }
        $userId = $data.Value.PSObject.Properties['userId']
        if ($null -ne $userId -and $null -ne $userId.Value) { $result.UserId = [string]$userId.Value }
        # evchargo refuses to deregister while an order is open, and names it.
        $orderId = $data.Value.PSObject.Properties['unClosedOrderId']
        if ($null -ne $orderId -and $null -ne $orderId.Value) { $result.OrderId = [string]$orderId.Value }
    }
    $result.Ok = ($StatusCode -ge 200 -and $StatusCode -lt 300 -and $result.Code -eq '2000')
    return $result
}

function ConvertFrom-InstallerLogcat {
    param(
        [AllowEmptyString()]
        [string]$Text = '',

        [ValidateSet('installer', 'evchargo')]
        [string]$App = 'installer'
    )

    # Both apps log each HTTP response through HttpLog; every line of one response carries the same
    # "HttpLog-Response-<id>", its address among them. The newest response of this app with a token wins; its userId,
    # email and address come from the same id. The address tells the two apps apart on a phone that has both, so one
    # app's token is never taken for the other's.
    $lines = @(($Text -split "`r?`n") -match 'HttpLog-Response-')
    $hits = @($lines -match '"token":\s*"[^"]+"')
    for ($index = $hits.Count - 1; $index -ge 0; $index--) {
        if ($hits[$index] -notmatch 'HttpLog-Response-([0-9a-fA-F]+).*"token":\s*"([^"]+)"') { continue }
        $id = $Matches[1]
        $found = [pscustomobject]@{ Token = $Matches[2]; UserId = ''; Email = ''; Url = ''; Env = '' }
        $same = @($lines -match ('HttpLog-Response-' + $id + '(?![0-9a-fA-F])'))
        $line = @($same -match 'URL:\s*https?://') | Select-Object -Last 1
        if ($line -and $line -match 'URL:\s*(https?://\S+)') { $found.Url = $Matches[1] }
        if ($App -eq 'evchargo') {
            if ($found.Url -notmatch '/app/v1/') { continue }
        }
        elseif ($found.Url -and $found.Url -notmatch '/app/installer/') { continue }
        $hosts = Get-AccountApiHosts -App $App
        foreach ($name in $hosts.Keys) {
            if ($found.Url.StartsWith($hosts[$name], [StringComparison]::OrdinalIgnoreCase)) { $found.Env = $name }
        }
        $line = @($same -match '"userId":\s*\d+') | Select-Object -Last 1
        if ($line -and $line -match '"userId":\s*(\d+)') { $found.UserId = $Matches[1] }
        $line = @($same -match '"email":\s*"[^"]+"') | Select-Object -Last 1
        if ($line -and $line -match '"email":\s*"([^"]+)"') { $found.Email = $Matches[1] }
        return $found
    }
    return $null
}

# ---------------- Evchargo account ----------------

function Get-EvchargoApiHosts {
    # The evchargo app's servers; release is the live one with real customers' accounts.
    return [ordered]@{
        dev = 'https://oversea.dev.en-plus.cn/EuChargeApp/'
        pre = 'https://oversea.pre.en-plus.cn/EuChargeApp/'
        release = 'https://api.evchargo.com:7030/Charge/'
    }
}

function Get-EvchargoApiHeaders {
    # The headers the evchargo app sends with every request.
    return [ordered]@{
        fromApp = 'Evchargo'
        'Accept-Language' = 'en'
        timeZoneStr = 'Asia/Shanghai'
        clientType = 'ANDROID'
        clientVersion = '2.10.0'
    }
}

function ConvertTo-EvchargoCipherText {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Text,

        # Modulus and exponent of another key, for tests; the app's own key (API_PUB_KEY) by default.
        $Key = $null
    )

    # RSA with PKCS #1 v1.5 padding and Base64, as the app's EncryptUtil.encryptRSA2Base64.
    $rsa = New-Object System.Security.Cryptography.RSACryptoServiceProvider
    $rsa.PersistKeyInCsp = $false
    try {
        if ($null -eq $Key) { $Key = Get-EvchargoServerKey }
        $rsa.ImportParameters($Key)
        return [Convert]::ToBase64String($rsa.Encrypt([Text.Encoding]::UTF8.GetBytes($Text), $false))
    }
    finally {
        $rsa.Dispose()
    }
}

function Get-EvchargoServerKey {
    $publicKey = @(
        'MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA5Xs6FJritu/VwLDEYYhx'
        'ZcKRLhqJ6IF9uUatgvvi/Rt+TxiA8LjOReyq4rAxcZ7iRRw8tJDAB6kXEMYERllN'
        'etO1TbDakvQAyj7iOT3YPkwDof8ZZO9kiWdnWkrDvxCQz+uECh8kqg7bO6b861rI'
        'Oe2WWD0qJ6q9oRXWWTdIg67oLh9k2W6JBmenXTPPsKkoyWvZlVptGFiBdKpmE7qt'
        '7yP02Jgs4T5i8loXp/2dBs4ppPNbK8MBVC0qQz+TDHe0CsSj6A7XjuRG6yNrEWwk'
        'tBM2heFcajDDDLngpIUGfKcrFL49F9KKBE6aibVga8Sp9t/YCPogMkOPxAjoDv8f'
        'pQIDAQAB'
    ) -join ''
    # A 2048-bit key always has this layout: 33 bytes of headers, the modulus, 02 03 and the exponent.
    $bytes = [Convert]::FromBase64String($publicKey)
    $key = New-Object System.Security.Cryptography.RSAParameters
    $key.Modulus = [byte[]]$bytes[33..288]
    $key.Exponent = [byte[]]$bytes[291..293]
    return $key
}

function Get-JsonValue {
    param($Object, [string]$Name)

    # A field of a parsed JSON object, or $null when it is missing.
    if ($Object -isnot [pscustomobject]) { return $null }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property) { return $null }
    return $property.Value
}

function ConvertFrom-EvchargoChargerList {
    param($Data)

    # The account's chargers from app/v1/home/cp/list, one entry each; a charger with two connectors is listed twice.
    $chargers = [ordered]@{}
    foreach ($item in @(Get-JsonValue -Object $Data -Name 'list')) {
        $id = [string](Get-JsonValue -Object $item -Name 'cpId')
        if (-not $id) { continue }
        $connector = Get-JsonValue -Object $item -Name 'connectorNum'
        if ($null -eq $connector) { $connector = 1 }
        if (-not $chargers.Contains($id)) { $chargers[$id] = New-Object System.Collections.Generic.List[int] }
        if (-not $chargers[$id].Contains([int]$connector)) { $chargers[$id].Add([int]$connector) }
    }
    foreach ($id in $chargers.Keys) { [pscustomobject]@{ Id = $id; Connectors = $chargers[$id].ToArray() } }
}

function ConvertFrom-EvchargoLbcList {
    param($Data)

    # The account's LBCs (load balancing controllers) from app/v1/home/lbc/list. One on its way to another account
    # (Transferring) cannot be unbound until that is cancelled in the app.
    $seen = @{}
    foreach ($item in @(Get-JsonValue -Object $Data -Name 'list')) {
        $id = [string](Get-JsonValue -Object $item -Name 'meterId')
        if (-not $id -or $seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        [pscustomobject]@{ Id = $id; Transferring = (Get-JsonValue -Object $item -Name 'inTransferring') -eq $true }
    }
}

function Get-EvchargoUnbindRule {
    param(
        # The detail of each connector of one charger (app/v1/home/cp/{cpId}/detail).
        [object[]]$Details
    )

    # How the app's unbind page (UnbindChargerPolicy) treats this charger: 'charging' is refused while the charger is
    # online; a second-generation charger with its network set up needs a look at its firmware first ('firmware'),
    # since without remote unbinding the app clears the charger over Bluetooth; anything else is unbound by the
    # server alone ('server').
    foreach ($detail in $Details) {
        $status = [string](Get-JsonValue -Object $detail -Name 'runStatus')
        $order = Get-JsonValue -Object (Get-JsonValue -Object $detail -Name 'chargingData') -Name 'orderId'
        $active = ($null -ne $order -and [string]$order -ne '0') -or (Get-JsonValue -Object $detail -Name 'cpInCharging') -eq $true -or $status -in @('Charging', 'SuspendedEV')
        $online = $status -ne 'Lost' -and [string](Get-JsonValue -Object $detail -Name 'operationModeStr') -ne 'BLUETOOTH'
        if ($active -and $online) { return 'charging' }
    }
    foreach ($detail in $Details) {
        $generation = Get-JsonValue -Object $detail -Name 'genVer'
        if ($generation -ne 3 -and (Get-JsonValue -Object $detail -Name 'netConfigSuccess') -eq $true -and (Get-JsonValue -Object $detail -Name 'supportBlueTooth') -eq $true) { return 'firmware' }
    }
    return 'server'
}

# ---------------- Either app, by its key ----------------

function Get-AccountApiHosts {
    param([string]$App = 'installer')

    if ($App -eq 'evchargo') { return Get-EvchargoApiHosts }
    return Get-InstallerApiHosts
}

function Get-AccountApiHeaders {
    param([string]$App = 'installer')

    if ($App -eq 'evchargo') { return Get-EvchargoApiHeaders }
    return Get-InstallerApiHeaders
}

function ConvertTo-AccountCipherText {
    param(
        [string]$App = 'installer',

        [Parameter(Mandatory = $true)]
        [string]$Text
    )

    if ($App -eq 'evchargo') { return ConvertTo-EvchargoCipherText -Text $Text }
    return ConvertTo-InstallerCipherText -Text $Text
}

function Format-TokenPreview {
    param(
        [AllowEmptyString()]
        [string]$Token = ''
    )

    # Results show only the ends of a token; the whole token stays in the token box.
    if ($Token.Length -le 14) { return $Token }
    return $Token.Substring(0, 6) + [char]0x2026 + $Token.Substring($Token.Length - 4)
}

function Protect-DevToolsSecret {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    # Encrypted for the current Windows user (DPAPI); other users and other computers cannot read it.
    if (-not $Text) { return '' }
    Add-Type -AssemblyName System.Security
    $bytes = [System.Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes($Text), $null, [System.Security.Cryptography.DataProtectionScope]::CurrentUser)
    return [Convert]::ToBase64String($bytes)
}

function Unprotect-DevToolsSecret {
    param(
        [AllowEmptyString()]
        [string]$Text = ''
    )

    # Empty when there is nothing saved or it was saved by another user or on another computer.
    if (-not $Text) { return '' }
    try {
        Add-Type -AssemblyName System.Security
        $bytes = [System.Security.Cryptography.ProtectedData]::Unprotect([Convert]::FromBase64String($Text), $null, [System.Security.Cryptography.DataProtectionScope]::CurrentUser)
        return [Text.Encoding]::UTF8.GetString($bytes)
    }
    catch {
        return ''
    }
}

# ---------------- Remote connection (RustDesk) ----------------

function ConvertTo-RemoteId {
    # What may follow "rustdesk --connect": the ID as RustDesk shows it (digits, in groups or not), an ID chosen there
    # by its owner, or an address with an optional port. Empty for anything else, so nothing typed or read from a
    # shortcut can become another option of the program.
    param([AllowEmptyString()][AllowNull()][string]$Text)

    # Full-width digits, as a Chinese input method types them, count as digits.
    $id = ([string]$Text).Normalize([Text.NormalizationForm]::FormKC).Trim()
    if ($id -match '^[0-9\s]+$') {
        $id = $id -replace '\s', ''
        if ($id.Length -ge 6 -and $id.Length -le 12) { return $id }
        return ''
    }
    if ($id -match '^[A-Za-z0-9][A-Za-z0-9._-]{2,62}(:[0-9]{1,5})?$') { return $id }
    return ''
}

function Format-RemoteId {
    # In groups of three from the right, as RustDesk shows it.
    param([string]$Id)

    if ($Id -notmatch '^[0-9]+$') { return $Id }
    return ($Id -replace '(?<=[0-9])(?=([0-9]{3})+$)', ' ')
}

function ConvertTo-RemoteComputer {
    # A computer to connect to; nothing without a usable ID. Mode: 'rustdesk' shares its screen, 'mstsc' signs in with
    # Windows' own Remote Desktop, through RustDesk's connection. Relay: always through the relay server.
    param([AllowNull()][string]$Name, [AllowNull()][string]$Id, [AllowNull()][string]$Mode = '', [bool]$Relay = $false)

    $usable = ConvertTo-RemoteId -Text $Id
    if (-not $usable) { return }
    return [pscustomobject]@{ Name = ([string]$Name).Trim(); Id = $usable; Mode = $(if ($Mode -eq 'mstsc') { 'mstsc' } else { 'rustdesk' }); Relay = $Relay }
}

function ConvertFrom-RemoteShortcut {
    # The computer a shortcut such as 'rustdesk.exe --connect 123456789 --relay' connects to; nothing for others.
    # A password in it stays there: it is neither kept nor shown here.
    param([string]$Name, [string]$Target, [string]$Arguments)

    if (($Target -split '[\\/]')[-1] -notmatch '^rustdesk.*\.exe$') { return }
    $connect = [regex]::Match($Arguments, '(?:^|\s)--connect\s+(?:"([^"]+)"|(\S+))')
    if (-not $connect.Success) { return }
    # "RustDesk <remote> office" is the computer "office"; a shortcut made by RustDesk itself is named after the ID.
    $label = $Name -replace '^\s*rustdesk\s*[-_]*\s*', '' -replace '^\u8fdc\u7a0b(\u8fde\u63a5|\u684c\u9762|\u63a7\u5236)?\s*', ''
    $computer = ConvertTo-RemoteComputer -Name $label -Id ($connect.Groups[1].Value + $connect.Groups[2].Value) -Relay ($Arguments -match '(?:^|\s)--relay(?:\s|$)')
    if ($null -ne $computer -and (ConvertTo-RemoteId -Text $label) -eq $computer.Id) { $computer.Name = '' }
    return $computer
}

function Read-RemoteShortcuts {
    # The computers the RustDesk shortcuts on the desktop connect to, each once.
    param([string[]]$Folders = @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('CommonDesktopDirectory')))

    $seen = @{}
    $shell = $null
    foreach ($folder in $Folders) {
        if (-not $folder -or -not (Test-Path -LiteralPath $folder -PathType Container)) { continue }
        foreach ($file in (Get-ChildItem -LiteralPath $folder -Filter '*.lnk' -File -ErrorAction SilentlyContinue)) {
            try {
                if ($null -eq $shell) { $shell = New-Object -ComObject WScript.Shell }
                $link = $shell.CreateShortcut($file.FullName)
                $computer = ConvertFrom-RemoteShortcut -Name $file.BaseName -Target $link.TargetPath -Arguments $link.Arguments
            }
            catch { continue }
            if ($null -eq $computer -or $seen.ContainsKey($computer.Id)) { continue }
            $seen[$computer.Id] = $true
            $computer
        }
    }
}

function Find-RustDesk {
    # The installed program, then the folder the single-file version unpacks itself to, then one that is running.
    param([string[]]$Folders)

    if (-not $PSBoundParameters.ContainsKey('Folders')) {
        $installed = Get-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\RustDesk' -ErrorAction SilentlyContinue
        $Folders = @(
            $(if ($null -ne $installed -and $null -ne $installed.PSObject.Properties['InstallLocation']) { [string]$installed.InstallLocation }),
            $(if ($env:ProgramFiles) { Join-Path $env:ProgramFiles 'RustDesk' }),
            $(if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'rustdesk' }),
            (Get-Process -Name 'rustdesk' -ErrorAction SilentlyContinue | ForEach-Object { try { Split-Path -Parent $_.Path } catch { } })
        ) | ForEach-Object { $_ }
    }
    foreach ($folder in $Folders) {
        if (-not $folder) { continue }
        $program = Join-Path $folder.Trim('"') 'rustdesk.exe'
        if (Test-Path -LiteralPath $program -PathType Leaf) { return $program }
    }
    return $null
}

function Get-RustDeskArguments {
    param([Parameter(Mandatory = $true)] $Computer)

    # RustDesk 1.4.9: a RustDesk that is already open takes the connection over. It asks for the password itself.
    # With --rdp it opens mstsc on a port of this computer that leads to Remote Desktop on the other one, so that one's
    # port 3389 needs to be reachable from nowhere else.
    $arguments = @($(if ($Computer.Mode -eq 'mstsc') { '--rdp' } else { '--connect' }), $Computer.Id)
    if ($Computer.Relay) { $arguments += '--relay' }
    return $arguments
}

# ---------------- Number converter ----------------

# A number is kept as its bytes, the lowest first, one to eight of them. Hex, Unsigned, Signed, Binary and Octal are
# ways to write the number, Little and Big are its bytes as a message carries them. Sign, Ones and Twos are the three
# codes of a signed number: sign and magnitude, ones' complement, and two's complement, which is what the bytes hold.

function ConvertFrom-ByteText {
    # Bytes written in hex, with or without anything between them: 38 FF, 0x38,0xFF, 38-FF, \x38\xFF, 38FF.
    param([AllowEmptyString()][string]$Text)

    $result = [pscustomobject]@{ Bytes = [byte[]]@(); Problem = '' }
    # Full-width characters of a Chinese input method count as plain ones.
    $clean = $Text.Normalize([Text.NormalizationForm]::FormKC) -replace '\u2212', '-' -replace '\\x|\b0x', ' '
    if ($clean -match '[^0-9A-Fa-f\s,;:\-\[\](){}]') { $result.Problem = 'Bytes'; return $result }
    # A digit on its own is a byte below 16.
    $clean = $clean -replace '(?<![0-9A-Fa-f])[0-9A-Fa-f](?![0-9A-Fa-f])', '0$0'
    if ($clean -match '(?<![0-9A-Fa-f])(?:[0-9A-Fa-f]{2})*[0-9A-Fa-f](?![0-9A-Fa-f])') { $result.Problem = 'HalfByte'; return $result }
    $digits = $clean -replace '[^0-9A-Fa-f]', ''
    $bytes = New-Object byte[] ($digits.Length / 2)
    for ($i = 0; $i -lt $bytes.Length; $i++) { $bytes[$i] = [Convert]::ToByte($digits.Substring($i * 2, 2), 16) }
    $result.Bytes = $bytes
    return $result
}

function Resize-NumberBytes {
    # The same number in Size bytes; nothing when it does not fit. Signed: the highest bit is the sign.
    param([byte[]]$Bytes, [int]$Size, [bool]$Signed)

    $fill = if ($Signed -and $Bytes[$Bytes.Length - 1] -ge 0x80) { 0xFF } else { 0 }
    for ($i = $Size; $i -lt $Bytes.Length; $i++) {
        if ($Bytes[$i] -ne $fill) { return }
    }
    if ($Signed -and $Size -lt $Bytes.Length -and ($Bytes[$Size - 1] -ge 0x80) -ne ($fill -ne 0)) { return }
    $resized = New-Object byte[] $Size
    for ($i = 0; $i -lt $Size; $i++) { $resized[$i] = if ($i -lt $Bytes.Length) { $Bytes[$i] } else { $fill } }
    return , $resized
}

function Switch-NumberBits {
    # Turns every bit over but the highest, the sign.
    param([byte[]]$Bytes)

    $turned = New-Object byte[] $Bytes.Length
    for ($i = 0; $i -lt $Bytes.Length; $i++) { $turned[$i] = $Bytes[$i] -bxor $(if ($i -eq $Bytes.Length - 1) { 0x7F } else { 0xFF }) }
    return , $turned
}

function ConvertTo-BitText {
    # The bits of a number, the highest first, in groups of four.
    param([byte[]]$Bytes)

    $bits = @($Bytes | ForEach-Object { [Convert]::ToString($_, 2).PadLeft(8, '0').Insert(4, ' ') })
    return $bits[($bits.Length - 1)..0] -join ' '
}

function ConvertFrom-NumberText {
    # What was typed in one of the ten fields. A number takes Size bytes, or the next of 2, 4 and 8 that holds it;
    # bytes are as many as were typed, and a code takes the bytes its digits fill. Problem names what is wrong. Nothing typed yet: neither bytes nor a problem.
    param([string]$Field, [AllowEmptyString()][string]$Text, [int]$Size = 1)

    $result = [pscustomobject]@{ Bytes = $null; Problem = ''; Count = 0 }
    if ($Field -eq 'Little' -or $Field -eq 'Big') {
        $read = ConvertFrom-ByteText -Text $Text
        $result.Problem = $read.Problem
        if ($read.Problem) { return $result }
        $result.Count = $read.Bytes.Length
        if ($result.Count -gt 8) { $result.Problem = 'ManyBytes'; return $result }
        if ($result.Count -eq 0) { return $result }
        if ($Field -eq 'Big') { [Array]::Reverse($read.Bytes) }
        $result.Bytes = $read.Bytes
        return $result
    }

    # Full-width characters of a Chinese input method count as plain ones, the minus sign of web pages as a hyphen.
    $clean = $Text.Normalize([Text.NormalizationForm]::FormKC) -replace '\u2212', '-' -replace '[\s_,]', ''
    if ($Field -eq 'Sign' -or $Field -eq 'Ones' -or $Field -eq 'Twos') {
        $clean = $clean -replace '^0b', ''
        if (-not $clean) { return $result }
        if ($clean -notmatch '^[01]+$') { $result.Problem = 'Binary'; return $result }
        if ($clean.Length -gt 64) { $result.Problem = 'Large'; return $result }
        $bytes = New-Object byte[] ([int][Math]::Ceiling($clean.Length / 8))
        $clean = $clean.PadLeft($bytes.Length * 8, '0')
        for ($i = 0; $i -lt $bytes.Length; $i++) { $bytes[$i] = [Convert]::ToByte($clean.Substring($clean.Length - 8 * ($i + 1), 8), 2) }
        if ($clean[0] -eq '1' -and $Field -ne 'Twos') {
            # Negative: the ones' complement is the magnitude with every bit but the sign turned over, one more is the two's.
            if ($Field -eq 'Sign') { $bytes = Switch-NumberBits -Bytes $bytes }
            for ($i = 0; $i -lt $bytes.Length; $i++) {
                if ($bytes[$i] -lt 0xFF) { $bytes[$i]++; break }
                $bytes[$i] = 0
            }
        }
        $result.Bytes = $bytes
        $result.Count = $bytes.Length
        return $result
    }

    $negative = $clean -match '^-'
    $clean = $clean -replace '^[+-]', ''
    $kind = switch ($Field) {
        'Hex' { @{ Prefix = '^0x'; Digits = '^[0-9A-Fa-f]+$'; Problem = 'Hex' } }
        'Binary' { @{ Prefix = '^0b'; Digits = '^[01]+$'; Problem = 'Binary' } }
        'Octal' { @{ Prefix = '^0o'; Digits = '^[0-7]+$'; Problem = 'Octal' } }
        default { @{ Prefix = ''; Digits = '^[0-9]+$'; Problem = 'Decimal' } }
    }
    if ($kind.Prefix) { $clean = $clean -replace $kind.Prefix, '' }
    if ($negative -and $Field -ne 'Signed') { $result.Problem = 'Negative'; return $result }
    if (-not $clean) { return $result }
    if ($clean -notmatch $kind.Digits) { $result.Problem = $kind.Problem; return $result }
    $clean = $clean.TrimStart('0')
    if (-not $clean) { $clean = '0' }
    $whole = $null
    try {
        $whole = switch ($Field) {
            'Hex' { , [BitConverter]::GetBytes([Convert]::ToUInt64($clean, 16)) }
            'Binary' { , [BitConverter]::GetBytes([Convert]::ToUInt64($clean, 2)) }
            'Octal' { , [BitConverter]::GetBytes([Convert]::ToUInt64($clean, 8)) }
            'Unsigned' { , [BitConverter]::GetBytes([uint64]::Parse($clean, [Globalization.CultureInfo]::InvariantCulture)) }
            'Signed' { , [BitConverter]::GetBytes([int64]::Parse($(if ($negative) { '-' } else { '' }) + $clean, [Globalization.CultureInfo]::InvariantCulture)) }
        }
    }
    catch {
        # More than eight bytes hold.
        $result.Problem = 'Large'
        return $result
    }
    foreach ($count in (@($Size) + @(1, 2, 4, 8 | Where-Object { $_ -gt $Size }))) {
        $result.Bytes = Resize-NumberBytes -Bytes $whole -Size $count -Signed ($Field -eq 'Signed')
        if ($null -ne $result.Bytes) { break }
    }
    $result.Count = $result.Bytes.Length
    return $result
}

function ConvertTo-NumberTexts {
    # The ten ways to write a number, by the name of the field. The lowest number of a size, such as -128 in one byte,
    # has a two's complement only; Sign and Ones are empty then.
    param([byte[]]$Bytes)

    $plain = Resize-NumberBytes -Bytes $Bytes -Size 8 -Signed $false
    $signed = Resize-NumberBytes -Bytes $Bytes -Size 8 -Signed $true
    $little = @($Bytes | ForEach-Object { $_.ToString('X2') })
    $big = @($little[($little.Length - 1)..0])
    $binary = ConvertTo-BitText -Bytes $Bytes
    $sign = $binary
    $ones = $binary
    if ($Bytes[$Bytes.Length - 1] -ge 0x80) {
        $sign = ''
        $ones = ''
        $less = [byte[]]$Bytes.Clone()
        for ($i = 0; $i -lt $less.Length; $i++) {
            if ($less[$i] -gt 0) { $less[$i]--; break }
            $less[$i] = 0xFF
        }
        if ($less[$less.Length - 1] -ge 0x80) {
            $ones = ConvertTo-BitText -Bytes $less
            $sign = ConvertTo-BitText -Bytes (Switch-NumberBits -Bytes $less)
        }
    }
    return @{
        Hex = $big -join ''
        Unsigned = [BitConverter]::ToUInt64($plain, 0).ToString([Globalization.CultureInfo]::InvariantCulture)
        Signed = [BitConverter]::ToInt64($signed, 0).ToString([Globalization.CultureInfo]::InvariantCulture)
        Binary = $binary
        Octal = [Convert]::ToString([BitConverter]::ToInt64($plain, 0), 8)
        Little = $little -join ' '
        Big = $big -join ' '
        Sign = $sign
        Ones = $ones
        Twos = $binary
    }
}

# ---------------- Text converter ----------------

# A text, its bytes in UTF-8 or GBK, and the same text with \u for everything that is not plain ASCII. A text box cannot
# hold control characters: they are shown as their pictures (U+2400 and on), and the line break, 0A, as a new line.

function Get-ConverterEncoding {
    # Text it has no bytes for is an error; so are bytes that are no text, unless Lenient: they become U+FFFD.
    param([string]$Encoding, [switch]$Lenient)

    $broken = if ($Lenient) { New-Object Text.DecoderReplacementFallback([string][char]0xFFFD) } else { New-Object Text.DecoderExceptionFallback }
    return [Text.Encoding]::GetEncoding($(if ($Encoding -eq 'GBK') { 936 } else { 65001 }), (New-Object Text.EncoderExceptionFallback), $broken)
}

function Read-ConverterBytes {
    # The text of the first Length bytes; nothing when they are no text in this encoding.
    param([byte[]]$Bytes, [int]$Length, [string]$Encoding)

    try { $text = (Get-ConverterEncoding -Encoding $Encoding).GetString($Bytes, 0, $Length) }
    catch { return }
    # Windows reads bytes GBK has no character for, such as FF, as characters for private use.
    if ($Encoding -eq 'GBK' -and $text -match '[\uE000-\uF8FF]') { return }
    return $text
}

function ConvertFrom-TextField {
    # What was typed as Text, Bytes or Unicode. Text and Bytes are what it means, Bytes nothing when the encoding lacks a
    # character. Problem names what is wrong, Detail the character; Padding counts the zero bytes left out at the end.
    param([string]$Field, [AllowEmptyString()][string]$Text, [string]$Encoding = 'UTF-8')

    $result = [pscustomobject]@{ Text = ''; Bytes = $null; Problem = ''; Detail = ''; Padding = 0 }
    if ($Field -eq 'Bytes') {
        $read = ConvertFrom-ByteText -Text $Text
        $result.Problem = $read.Problem
        if ($read.Problem) { return $result }
        $result.Bytes = $read.Bytes
        # Fields of a fixed length are filled up with zeros in messages.
        $length = $read.Bytes.Length
        while ($length -gt 0 -and $read.Bytes[$length - 1] -eq 0) { $length-- }
        $result.Padding = $read.Bytes.Length - $length
        $known = Read-ConverterBytes -Bytes $read.Bytes -Length $length -Encoding $Encoding
        if ($null -eq $known) {
            $known = (Get-ConverterEncoding -Encoding $Encoding -Lenient).GetString($read.Bytes, 0, $length)
            if ($Encoding -eq 'GBK') { $known = $known -replace '[\uE000-\uF8FF]', [string][char]0xFFFD }
            # Detail is the other encoding, which may be the right one.
            $result.Detail = if ($Encoding -eq 'GBK') { 'UTF-8' } else { 'GBK' }
            $other = Read-ConverterBytes -Bytes $read.Bytes -Length $length -Encoding $result.Detail
            $result.Problem = if ($null -ne $other) { 'OtherText' } else { 'NotText' }
        }
        $result.Text = $known
        return $result
    }

    $plain = $Text -replace "`r`n", "`n"
    if ($Field -eq 'Unicode') {
        if ($plain -match '\\u(?![0-9A-Fa-f]{4})') { $result.Problem = 'Unicode'; return $result }
        $built = New-Object Text.StringBuilder
        # Every second part is the four digits of a character.
        $parts = [regex]::Split($plain, '\\u([0-9A-Fa-f]{4})')
        for ($i = 0; $i -lt $parts.Length; $i++) {
            [void]$built.Append($(if ($i % 2) { [char][Convert]::ToInt32($parts[$i], 16) } else { $parts[$i] }))
        }
        $result.Text = $built.ToString()
    }
    else {
        $result.Text = [regex]::Replace($plain, '[\u2400-\u241F\u2421]', {
            param($match)
            $code = [int]$match.Value[0] - 0x2400
            [string][char]$(if ($code -eq 0x21) { 0x7F } else { $code })
        })
    }
    try { $result.Bytes = (Get-ConverterEncoding -Encoding $Encoding).GetBytes($result.Text) }
    catch {
        $lost = $_.Exception.GetBaseException()
        if ($lost -isnot [Text.EncoderFallbackException]) { throw }
        if ($lost.IsUnknownSurrogate()) {
            $result.Problem = 'NoCharacter'
            $result.Detail = [string]$lost.CharUnknownHigh + $lost.CharUnknownLow
        }
        else {
            $result.Problem = if ([char]::IsSurrogate($lost.CharUnknown)) { 'HalfCharacter' } else { 'NoCharacter' }
            $result.Detail = [string]$lost.CharUnknown
        }
    }
    return $result
}

function ConvertTo-TextFields {
    # The three ways to write a text, by the name of the field.
    param([AllowEmptyString()][string]$Text, [AllowNull()][byte[]]$Bytes)

    $built = New-Object Text.StringBuilder
    for ($i = 0; $i -lt $Text.Length; $i++) {
        $code = [int]$Text[$i]
        # A backslash before a u would read as the start of a character.
        $escape = $code -lt 0x20 -or $code -gt 0x7E -or ($code -eq 0x5C -and $i + 1 -lt $Text.Length -and $Text[$i + 1] -ceq 'u')
        [void]$built.Append($(if ($escape) { '\u' + $code.ToString('x4') } else { $Text[$i] }))
    }
    $shown = [regex]::Replace($Text, '[\x00-\x08\x0B-\x1F\x7F]', {
        param($match)
        $code = [int]$match.Value[0]
        [string][char](0x2400 + $(if ($code -eq 0x7F) { 0x21 } else { $code }))
    })
    return @{
        Text = $shown -replace "`n", "`r`n"
        Bytes = if ($null -ne $Bytes -and $Bytes.Length) { [BitConverter]::ToString($Bytes) -replace '-', ' ' } else { '' }
        Unicode = $built.ToString()
    }
}
