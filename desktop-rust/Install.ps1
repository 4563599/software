# Per-user install/update from an extracted release. Nothing is stopped or launched
# here: the installed version replaces a running one when its shortcut is opened.
# -TestRoot confines files and simulated startup settings to a sandbox.
[CmdletBinding(SupportsShouldProcess = $true, DefaultParameterSetName = 'Install')]
param(
    [Parameter(ParameterSetName = 'Restore', Mandatory = $true)][switch]$Restore,
    [Parameter(ParameterSetName = 'Restore')][switch]$Legacy,
    [string]$TestRoot
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$simulated = $PSBoundParameters.ContainsKey('TestRoot')
$homeDir = Join-Path $env:LOCALAPPDATA 'DesktopToolsRust'
if ($simulated) {
    if ([string]::IsNullOrWhiteSpace($TestRoot) -or ![IO.Path]::IsPathRooted($TestRoot)) { throw 'Use an absolute path for -TestRoot.' }
    $testPath = [IO.Path]::GetFullPath($TestRoot).TrimEnd('\')
    if ($testPath -eq [IO.Path]::GetPathRoot($TestRoot).TrimEnd('\')) { throw 'Use a dedicated test directory.' }
    if ($testPath -eq $homeDir -or $testPath.StartsWith($homeDir + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw 'The test directory must be separate from the installation.'
    }
    $homeDir = $testPath
    $simulatedStartup = Join-Path $homeDir 'startup.json'
} else {
    $desktopPath = [Environment]::GetFolderPath('DesktopDirectory')
    $shortcutPath = Join-Path $desktopPath ((-join [char[]](0x684C,0x9762,0x5C0F,0x5DE5,0x5177)) + ' (Rust).lnk')
}
$statePath = Join-Path $homeDir 'state.json'
$updatePath = Join-Path $homeDir 'update.json'
$packageMark = Join-Path $PSScriptRoot 'package.txt'
$versions = Join-Path $homeDir 'versions'
$runKey = 'Software\Microsoft\Windows\CurrentVersion\Run'
$runName = 'CodexFloatingButton'
$knownTasks = @{
    TNotesLocalBackend = 't-notes\backend.vbs'
    TNotesFloatingToolbarWatchdog = 'codex-floating-watchdog.vbs'
}
$required = @('Install.ps1', 'Restore.ps1', 'bin\desktop-tools.exe', 'bin\tnotes-backend.exe',
    'bin\desktop-android.exe', 'bin\desktop-phone.exe', 'bin\desktop_logs.dll', 'desktop\icons\desktop-tools.ico',
    'desktop\t-notes\client\web\index.html', 'desktop\dev-tools\DevTools.ps1', 'desktop\dev-tools\RustLogs.cs.txt')

function Read-InstallJson([string]$Path) {
    ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($Path))
}

function Write-InstallJson([string]$Path, $Data) {
    $temp = $Path + '.' + [guid]::NewGuid().ToString('N') + '.tmp'
    [IO.File]::WriteAllText($temp, (ConvertTo-Json -InputObject $Data -Depth 8), [Text.UTF8Encoding]::new($false))
    if ([IO.File]::Exists($Path)) { [IO.File]::Replace($temp, $Path, [System.Management.Automation.Language.NullString]::Value) }
    else { [IO.File]::Move($temp, $Path) }
}

function Assert-Release([string]$Directory) {
    foreach ($relative in $required) {
        $file = Join-Path $Directory $relative
        if (![IO.File]::Exists($file) -or [IO.FileInfo]::new($file).Length -eq 0) { throw "Incomplete release. Missing $file" }
    }
}

function Get-ReleasePath([string]$Id) {
    if ($Id -cnotmatch '^[0-9a-f]{24}$') { throw 'Invalid installation history.' }
    Join-Path $versions $Id
}

function Get-ReleaseFiles([string]$Directory) {
    foreach ($item in Get-ChildItem -LiteralPath $Directory -Force) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Link in package: $($item.FullName)" }
        if ($item.PSIsContainer) {
            if ($item.Name -notin 'compiled', '.git') { Get-ReleaseFiles $item.FullName }
        } else { $item.FullName }
    }
}

function Get-ReleaseDigest([string]$Path) {
    # Windows PowerShell's Get-FileHash may suppress its path lookup when
    # -WhatIf is inherited from this installer. Hash read-only streams directly.
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $stream = [IO.File]::OpenRead($Path)
        try { [BitConverter]::ToString($hash.ComputeHash($stream)).Replace('-', '') }
        finally { $stream.Dispose() }
    } finally { $hash.Dispose() }
}

function Get-ReleaseManifest {
    Assert-Release $PSScriptRoot
    $paths = @(
        Join-Path $PSScriptRoot 'Install.ps1'
        Join-Path $PSScriptRoot 'Restore.ps1'
        Get-ReleaseFiles (Join-Path $PSScriptRoot 'bin')
        Get-ReleaseFiles (Join-Path $PSScriptRoot 'desktop')
    )
    $files = [ordered]@{}
    foreach ($path in ($paths | Sort-Object)) {
        $files[$path.Substring($PSScriptRoot.Length + 1)] = Get-ReleaseDigest $path
    }
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $files -Compress))
        $id = [BitConverter]::ToString($hash.ComputeHash($bytes)).Replace('-', '').Substring(0, 24).ToLowerInvariant()
        [pscustomobject]@{ Id = $id; Files = $files }
    } finally { $hash.Dispose() }
}

function Copy-Release($Manifest) {
    $directory = Get-ReleasePath $Manifest.Id
    # Existing releases are immutable. A partially copied one can be resumed.
    foreach ($file in $Manifest.Files.Keys) {
        $target = Join-Path $directory $file
        if (![IO.File]::Exists($target)) {
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
            [IO.File]::Copy((Join-Path $PSScriptRoot $file), $target, $false)
        }
        if ((Get-ReleaseDigest $target) -ne $Manifest.Files[$file]) {
            throw "Release verification failed: $file"
        }
    }
    Assert-Release $directory
}

function Read-Startup {
    $snapshot = [pscustomobject]@{ Run = $null; Kind = 'String'; Shortcut = $null; Tasks = @() }
    if ($simulated) {
        if ([IO.File]::Exists($simulatedStartup)) { return Read-InstallJson $simulatedStartup }
        return $snapshot
    }
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($runKey)
    if ($key) {
        try {
            $snapshot.Run = $key.GetValue($runName, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            if ($null -ne $snapshot.Run) { $snapshot.Kind = $key.GetValueKind($runName).ToString() }
        } finally { $key.Dispose() }
    }
    if ([IO.File]::Exists($shortcutPath)) {
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcutPath)
        if ($link.Arguments) { throw "Unrelated shortcut: $shortcutPath" }
        $snapshot.Shortcut = $link.TargetPath
    }
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    foreach ($name in $knownTasks.Keys) {
        $task = Get-ScheduledTask -TaskName $name -TaskPath '\' -ErrorAction SilentlyContinue -ErrorVariable taskErrors
        if (!$task) {
            foreach ($e in $taskErrors) { if ($e.CategoryInfo.Category -ne 'ObjectNotFound') { throw $e } }
            continue
        }
        if (@($task.Actions).Count -ne 1 -or $task.Principal.UserId -notin $identity.Name, $identity.User.Value, $env:USERNAME) {
            throw "Scheduled task belongs to another application or account: $name"
        }
        $snapshot.Tasks += [pscustomobject]@{
            Name = $name; Execute = $task.Actions[0].Execute; Arguments = $task.Actions[0].Arguments
            Enabled = [bool]$task.Settings.Enabled
        }
    }
    return $snapshot
}

function Assert-OriginalStartup($Startup) {
    if ($null -ne $Startup.Shortcut) { throw 'The Rust shortcut name is already in use.' }
    $folder = $null
    if ($null -ne $Startup.Run) {
        if ($Startup.Kind -notin 'String', 'ExpandString' -or
            $Startup.Run -notmatch '^"[A-Z]:\\[^"]+\\wscript\.exe"\s+//B\s+//Nologo\s+"(?<dir>[A-Z]:\\[^"]+)\\Start-Desktop\.vbs"$') {
            throw "Unrecognized startup value: $runName"
        }
        $folder = $Matches.dir
    }
    foreach ($task in $Startup.Tasks) {
        if (!$knownTasks.ContainsKey($task.Name) -or $task.Execute -notmatch '^[A-Z]:\\[^"]+\\wscript\.exe$' -or
            $task.Arguments -notmatch ('^//B\s+//Nologo\s+"(?<dir>[A-Z]:\\[^"]+)\\' + [regex]::Escape($knownTasks[$task.Name]) + '"$')) {
            throw "Unrecognized task: $($task.Name)"
        }
        if ($folder -and $Matches.dir -ne $folder) { throw 'The legacy startup entries point to different installations.' }
        $folder = $Matches.dir
    }
}

function Get-StartupTarget($Original, [string]$Id) {
    if (!$Id) { return $Original }
    $exe = Join-Path (Get-ReleasePath $Id) 'bin\desktop-tools.exe'
    $target = [pscustomobject]@{ Run = ('"' + $exe + '" --watchdog'); Kind = 'String'; Shortcut = $exe; Tasks = @() }
    foreach ($task in $Original.Tasks) {
        $target.Tasks += [pscustomobject]@{ Name = $task.Name; Execute = $task.Execute; Arguments = $task.Arguments; Enabled = $false }
    }
    return $target
}

function Assert-OwnedStartup($Now, $Before, $Pending) {
    # During interrupted activation individual entries can be on either side.
    if (($Now.Run -ne $Before.Run -and $Now.Run -ne $Pending.Run) -or
        ($Now.Kind -ne $Before.Kind -and $Now.Kind -ne $Pending.Kind) -or
        ($Now.Shortcut -and $Now.Shortcut -ne $Before.Shortcut -and $Now.Shortcut -ne $Pending.Shortcut) -or
        $Now.Tasks.Count -ne $Before.Tasks.Count) { throw 'Startup entries changed outside this installer. No entries replaced.' }
    foreach ($task in $Now.Tasks) {
        $saved = @($Before.Tasks | Where-Object Name -eq $task.Name)
        $next = $Pending.Tasks | Where-Object Name -eq $task.Name
        if ($saved.Count -ne 1 -or $task.Execute -ne $saved[0].Execute -or $task.Arguments -ne $saved[0].Arguments -or
            ($task.Enabled -ne $saved[0].Enabled -and $task.Enabled -ne $next.Enabled)) {
            throw "Scheduled task changed outside this installer: $($task.Name)"
        }
    }
}

function Set-Startup($Target, $Before, $Pending) {
    $now = Read-Startup
    Assert-OwnedStartup $now $Before $Pending
    if ($simulated) { Write-InstallJson $simulatedStartup $Target; return }
    foreach ($task in $Target.Tasks) {
        $existing = $now.Tasks | Where-Object Name -eq $task.Name
        if ($task.Enabled -eq $existing.Enabled) { continue }
        if ($task.Enabled) { Enable-ScheduledTask -TaskPath '\' -TaskName $task.Name | Out-Null }
        else { Disable-ScheduledTask -TaskPath '\' -TaskName $task.Name | Out-Null }
    }
    if ($Target.Run -ne $now.Run -or $Target.Kind -ne $now.Kind) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($runKey)
        try {
            if ($null -eq $Target.Run) { $key.DeleteValue($runName, $false) }
            else { $key.SetValue($runName, $Target.Run, [Microsoft.Win32.RegistryValueKind]$Target.Kind) }
        } finally { $key.Dispose() }
    }
    if ($Target.Shortcut -ne $now.Shortcut) {
        if (!$Target.Shortcut) { [IO.File]::Delete($shortcutPath) }
        else {
            $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcutPath)
            $link.TargetPath = $Target.Shortcut
            $link.WorkingDirectory = [IO.Path]::GetDirectoryName([IO.Path]::GetDirectoryName($Target.Shortcut))
            $link.IconLocation = (Join-Path $link.WorkingDirectory 'desktop\icons\desktop-tools.ico') + ',0'
            $link.Description = 'Desktop Tools (Rust)'
            $link.Save()
        }
    }
}

$mutex = [Threading.Mutex]::new($false, ('Local\DesktopToolsRust-Install-' + $simulated))
$locked = $false
try {
    try { $locked = $mutex.WaitOne(30000) } catch [Threading.AbandonedMutexException] { $locked = $true }
    if (!$locked) { throw 'Another installation is in progress.' }
    $now = Read-Startup
    $state = if ([IO.File]::Exists($statePath)) { Read-InstallJson $statePath }
    if (!$state -or (!$state.History.Count -and !$state.Pending)) {
        if ($Restore) { Write-Output 'Original startup entries are already in use.'; return }
        $state = [pscustomobject]@{ Original = $now; History = @(); Pending = $false; Destination = '' }
    }
    Assert-OriginalStartup $state.Original
    $history = @($state.History)
    $current = if ($history.Count) { $history[0] } else { '' }
    $before = Get-StartupTarget $state.Original $current
    $pending = if ($state.Pending) { Get-StartupTarget $state.Original $state.Destination } else { $before }
    Assert-OwnedStartup $now $before $pending
    if ($state.Pending -and !$Restore) { throw 'Interrupted update. Run Restore.ps1 before installing again.' }
    if ($Restore) {
        if ($Legacy) { $history = @() }
        elseif (!$state.Pending) { $history = @($history | Select-Object -Skip 1) }
        $id = if ($history.Count) { $history[0] } else { '' }
        if ($id) { Assert-Release (Get-ReleasePath $id) }
        $action = 'Restore previous startup settings'
    } else {
        $manifest = Get-ReleaseManifest
        $id = $manifest.Id
        if ($current -ne $id) { $history = @($id) + $history }
        $action = 'Install or update desktop tools'
    }
    $target = Get-StartupTarget $state.Original $id
    $plan = [pscustomobject]@{
        Directory = $homeDir; Release = $id; Run = $target.Run; Shortcut = $target.Shortcut
        Tasks = $target.Tasks; Effective = 'Open the shortcut, or next sign-in'; Simulated = $simulated
    }
    if (!$PSCmdlet.ShouldProcess($homeDir, $action)) { $plan; return }
    if (!$Restore) { Copy-Release $manifest }
    # Keep the last committed history until all startup entries are written.
    if (!$state.Pending) {
        $state.Pending = $true
        $state.Destination = $id
        Write-InstallJson $statePath $state
        $pending = $target
    }
    try {
        Set-Startup $target $before $pending
        Write-InstallJson $statePath ([pscustomobject]@{ Original = $state.Original; History = $history; Pending = $false; Destination = '' })
        # The running toolbar looks here for the next package. Installed versions have no mark of their own.
        if (!$Restore -and [IO.File]::Exists($packageMark)) {
            Write-InstallJson $updatePath ([pscustomobject]@{ Source = $PSScriptRoot; Package = [IO.File]::ReadAllText($packageMark).Trim() })
        }
    } catch {
        $problem = $_
        try {
            Set-Startup $before $before $pending
            $state.Pending = $false
            $state.Destination = ''
            Write-InstallJson $statePath $state
        } catch { Write-Warning 'Startup rollback was incomplete. Run Restore.ps1 to recover the saved configuration.' }
        throw $problem
    }
    $plan
} finally {
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
