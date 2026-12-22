# Package a previously built Windows release. No working-tree directory is
# copied recursively. Configuration, certificates, caches and logs stay local.
[CmdletBinding(SupportsShouldProcess = $true)]
param([string]$NodePath, [switch]$Offline)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$desktop = Join-Path (Split-Path -Parent $PSScriptRoot) 'desktop'
$release = Join-Path $PSScriptRoot 'target\release'
$build = Join-Path $PSScriptRoot 'build'
$dist = Join-Path $PSScriptRoot 'dist'
$name = 'DesktopTools-Rust'
$paths = [ordered]@{}
foreach ($file in 'Install.ps1', 'Restore.ps1', 'README.md') {
    $paths[$file] = Join-Path $PSScriptRoot $file
}
foreach ($file in 'desktop-tools.exe', 'tnotes-backend.exe', 'desktop-android.exe', 'desktop_logs.dll') {
    $paths["bin\$file"] = Join-Path $release $file
}
$assets = @(
    'ai-process-cleanup.ps1', 'ai-process-cleanup-worker.ps1', 'csharp-loader.ps1',
    'icons\codex-c-1024.png', 'icons\codex-c-256.png', 'icons\codex-c.ico', 'icons\desktop-tools.ico',
    'dev-tools\ai-records.ps1', 'dev-tools\AiRecords.cs.txt', 'dev-tools\AiRecordsWindow.cs.txt',
    'dev-tools\ble-analyzer.ps1', 'dev-tools\BleAnalyzerWindow.cs.txt', 'dev-tools\BleLogcatCapture.cs.txt',
    'dev-tools\BleLogParser.cs.txt', 'dev-tools\BleProjects.cs.txt', 'dev-tools\BleProtocol.cs.txt',
    'dev-tools\BleProtocolDoc.cs.txt', 'dev-tools\BleSources.cs.txt', 'dev-tools\combined-log.ps1',
    'dev-tools\CombinedLog.cs.txt', 'dev-tools\CombinedLogWindow.cs.txt', 'dev-tools\dev-tools-core.ps1',
    'dev-tools\DevTools.ps1', 'dev-tools\InstallerEcc.cs.txt', 'dev-tools\log-tools.ps1',
    'dev-tools\net-log.ps1', 'dev-tools\NetLog.cs.txt', 'dev-tools\NetLogWindow.cs.txt',
    'dev-tools\RustLogs.cs.txt', 'dev-tools\TaskbarLook.cs.txt', 'dev-tools\text.json',
    't-notes\window.ps1', 't-notes\client\ai-sync.cjs', 't-notes\client\browser-prefs.cjs',
    't-notes\client\codex-records.cjs', 't-notes\client\grammar.cjs',
    't-notes\client\web\app.js', 't-notes\client\web\crypto.js', 't-notes\client\web\grammar.js',
    't-notes\client\web\icon.svg', 't-notes\client\web\index.html', 't-notes\client\web\LUCIDE-LICENSE.txt',
    't-notes\client\web\lucide.js', 't-notes\client\web\rich.js', 't-notes\client\web\style.css'
)
foreach ($file in $assets) { $paths["desktop\$file"] = Join-Path $desktop $file }
if (!$NodePath) {
    $NodePath = Join-Path $env:ProgramFiles 'nodejs\node.exe'
    if (![IO.File]::Exists($NodePath)) { $NodePath = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source }
}
$node = Get-Item -LiteralPath $NodePath
$version = $node.VersionInfo.ProductVersion
if ($node.VersionInfo.ProductName -ne 'Node.js' -or $version -cnotmatch '^(22|24)\.\d+\.\d+$' -or [version]$version -lt [version]'22.14.0') {
    throw 'Select a Windows Node.js 22 (22.14.0 or newer) or 24 runtime with -NodePath.'
}
$paths['desktop\t-notes\runtime\node.exe'] = $node.FullName
$license = Join-Path $build "NODE-v$version-LICENSE.txt"
$url = "https://raw.githubusercontent.com/nodejs/node/v$version/LICENSE"

function Assert-PackageFile([string]$Path) {
    $file = Get-Item -LiteralPath $Path -Force
    if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a regular, nonempty release file: $Path"
    }
}
function Assert-NodeLicense([string]$Path) {
    Assert-PackageFile $Path
    if (!(Get-Content -LiteralPath $Path -TotalCount 1).StartsWith('Node.js is licensed for use as follows:')) {
        throw "Invalid Node.js license: $Path"
    }
    if ($version -eq '22.14.0' -and (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash -ne
        '1474FEA5EFF88DC92763ACCA3CA1F54B51FA153BE1529EAE74ACE35957AEA9CE') {
        throw "The cached Node.js v22.14.0 license differs from the official file at $url"
    }
}

foreach ($path in $paths.Values) { Assert-PackageFile $path }
if ([IO.File]::Exists($license)) { Assert-NodeLicense $license }
elseif ($Offline) { throw "Missing cached license. Download $url to $license" }
$paths['desktop\licenses\NODE-LICENSE.txt'] = $license
if (!$PSCmdlet.ShouldProcess($dist, "Package $($paths.Count) files with Node v$version")) { return }

if (![IO.File]::Exists($license)) {
    [void][IO.Directory]::CreateDirectory($build)
    $download = Join-Path $build ('license-' + [guid]::NewGuid().ToString('N') + '.tmp')
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $download -TimeoutSec 60
    Assert-NodeLicense $download
    [IO.File]::Move($download, $license)
}

# Finish and verify an independent staging directory before publishing. Keep
# earlier bundles intact, including any user additions, under dist\archive.
foreach ($path in $dist, (Join-Path $dist 'archive')) {
    if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Output folder must not be a link: $path"
    }
}
$suffix = (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
$stage = Join-Path $dist ('.stage-' + $suffix)
$package = Join-Path $stage $name
$zipPath = Join-Path $stage ($name + '.zip')
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
[void][IO.Directory]::CreateDirectory($package)
$zip = [IO.Compression.ZipFile]::Open($zipPath, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($relative in $paths.Keys) {
        $file = Join-Path $package $relative
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file))
        [IO.File]::Copy($paths[$relative], $file, $false)
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $file, $relative.Replace('\','/'), [IO.Compression.CompressionLevel]::Optimal)
    }
} finally { $zip.Dispose() }
$zip = [IO.Compression.ZipFile]::OpenRead($zipPath)
try {
    if ($zip.Entries.Count -ne $paths.Count) { throw 'Archive file count differs from the package manifest.' }
    foreach ($relative in $paths.Keys) {
        $entry = $zip.GetEntry($relative.Replace('\','/'))
        if (!$entry -or $entry.Length -ne [IO.FileInfo]::new((Join-Path $package $relative)).Length) { throw "Archive mismatch: $relative" }
    }
} finally { $zip.Dispose() }
$sha = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText(($zipPath + '.sha256'), ($sha + '  ' + $name + '.zip' + [Environment]::NewLine), [Text.Encoding]::ASCII)

function Move-PackageOutput([string]$From, [string]$To) {
    $prefix = [IO.Path]::GetFullPath($dist) + '\'
    foreach ($path in $From, $To) {
        if (![IO.Path]::GetFullPath($path).StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid output path.' }
    }
    if ([IO.Directory]::Exists($From)) { [IO.Directory]::Move($From, $To) }
    else { [IO.File]::Move($From, $To) }
}
$outputs = @($name, ($name + '.zip'), ($name + '.zip.sha256'))
$archive = Join-Path $dist ('archive\' + $suffix)
$saved = @()
$published = @()
try {
    foreach ($output in $outputs) {
        $old = Join-Path $dist $output
        if (Test-Path -LiteralPath $old) {
            if ((Get-Item -LiteralPath $old -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Refusing to move a link: $old" }
            [void][IO.Directory]::CreateDirectory($archive)
            Move-PackageOutput $old (Join-Path $archive $output)
            $saved += $output
        }
    }
    foreach ($output in $outputs) {
        Move-PackageOutput (Join-Path $stage $output) (Join-Path $dist $output)
        $published += $output
    }
} catch {
    foreach ($output in $published) { Move-PackageOutput (Join-Path $dist $output) (Join-Path $stage $output) }
    foreach ($output in $saved) { Move-PackageOutput (Join-Path $archive $output) (Join-Path $dist $output) }
    throw
}
[IO.Directory]::Delete($stage, $false)
[pscustomobject]@{
    Folder = (Join-Path $dist $name); Archive = (Join-Path $dist ($name + '.zip'))
    SHA256 = $sha; FileCount = $paths.Count; Node = $version
}
