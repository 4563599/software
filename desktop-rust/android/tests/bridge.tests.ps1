# Run with powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\desktop-rust\android\tests\bridge.tests.ps1
# The legacy fixtures use Windows PowerShell's .NET Framework drawing libraries.
# No SDK, connected device, real adb server or running Gradle instance is needed.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($PSVersionTable.PSEdition -ne 'Desktop') {
    & powershell.exe -NonInteractive -NoProfile -ExecutionPolicy RemoteSigned -File $PSCommandPath
    if ($LASTEXITCODE -ne 0) { throw 'Windows PowerShell bridge tests failed.' }
    return
}

$workspace = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$root = Join-Path (Split-Path -Parent $workspace) 'desktop'
$manifest = Join-Path $workspace 'android\Cargo.toml'

function Get-AndroidTestBinary {
    param([switch]$Fixture)
    $cargo = Get-Command cargo.exe -ErrorAction SilentlyContinue
    $program = if ($cargo) { $cargo.Source } else { Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
    [string[]]$options = if ($Fixture) { @('test', '--no-run') } else { @('build') }
    $lines = & $program @options --manifest-path $manifest --locked --bin desktop-android --message-format=json-render-diagnostics
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the Android test binaries.' }
    # Ask Cargo for the exact binary so custom target directories and multiple
    # cached builds work without guessing a test executable by modification time.
    foreach ($line in $lines) {
        $event = ConvertFrom-Json -InputObject $line
        if ($event.reason -eq 'compiler-artifact' -and $event.target.name -eq 'desktop-android' -and
            $event.profile.test -eq [bool]$Fixture -and $event.executable) {
            return $event.executable
        }
    }
    throw 'Cargo returned no matching desktop-android executable.'
}

function Test-AndroidCommand {
    param([string]$FakeAdb)
    Add-Type -AssemblyName System.Windows.Forms
    # Load only Invoke-Adb, never the WinForms entry point or its device refresh.
    $source = [IO.File]::ReadAllText((Join-Path $root 'dev-tools\DevTools.ps1'))
    $definition = ([scriptblock]::Create($source)).Ast.Find({
        param($node)
        $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Invoke-Adb'
    }, $true)
    if (-not $definition) { throw 'Unable to locate Invoke-Adb.' }
    . ([scriptblock]::Create($definition.Extent.Text))
    $state = [pscustomobject]@{ AdbPath = $FakeAdb; Closing = $false }
    $fixtureArgs = @('--exact', 'runner::tests::child_fixture', '--nocapture')
    $env:DESKTOP_ANDROID_TEST_CHILD = '1'
    $result = Invoke-Adb -Arguments $fixtureArgs -TimeoutSeconds 5
    if ($result.TimedOut -or $result.ExitCode -ne 0 -or $result.Error -notmatch 'test diagnostic' -or
        [BitConverter]::ToString($result.Bytes) -notmatch '89-00-0A-FF' -or $result.Output -match 'test diagnostic') {
        throw 'Synthetic adb output did not preserve binary stdout and separate stderr.'
    }
    $env:DESKTOP_ANDROID_TEST_CHILD = 'delay'
    $result = Invoke-Adb -Arguments $fixtureArgs -TimeoutSeconds 1
    if (-not $result.TimedOut) { throw 'Synthetic adb timeout was not observed.' }
    $state.Closing = $true
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $result = Invoke-Adb -Arguments $fixtureArgs -TimeoutSeconds 15
    if (-not $result.TimedOut -or $watch.Elapsed.TotalSeconds -gt 5) { throw 'Synthetic adb cancellation failed.' }
}

$worker = Get-AndroidTestBinary
$fixture = Get-AndroidTestBinary -Fixture
$tests = [IO.File]::ReadAllText((Join-Path $root 'tests\dev-tools.tests.ps1'))
$start = $tests.IndexOf('# Phones: two ready')
$end = $tests.IndexOf('# Settings: saved values')
if ($start -lt 0 -or $end -le $start) { throw 'The synthetic Android fixture boundaries changed.' }
$cases = [scriptblock]::Create($tests.Substring($start, $end - $start))
$savedBin = $env:DESKTOP_RUST_BIN
$savedAndroid = $env:DESKTOP_RUST_ANDROID
$savedChild = $env:DESKTOP_ANDROID_TEST_CHILD
$dir = Join-Path ([IO.Path]::GetTempPath()) ('android-mock-' + [guid]::NewGuid().ToString('N'))
$fake = Join-Path $dir 'adb.exe'
New-Item -ItemType Directory -Path $dir | Out-Null
try {
    Copy-Item -LiteralPath $fixture -Destination $fake
    foreach ($useRust in $false, $true) {
        $env:DESKTOP_RUST_BIN = if ($useRust) { Split-Path -Parent $worker } else { $null }
        $env:DESKTOP_RUST_ANDROID = if ($useRust) { '1' } else { $null }
        . (Join-Path $root 'dev-tools\dev-tools-core.ps1')
        if ([bool]$script:DevToolsRustAndroidPath -ne $useRust) { throw 'Wrong Android backend selected.' }
        & $cases
        Test-AndroidCommand -FakeAdb $fake
        Write-Output "PASS Android fixtures and mock adb (Rust enabled = $useRust)"
    }
}
finally {
    $env:DESKTOP_RUST_BIN = $savedBin
    $env:DESKTOP_RUST_ANDROID = $savedAndroid
    $env:DESKTOP_ANDROID_TEST_CHILD = $savedChild
    if (Test-Path -LiteralPath $fake) { Remove-Item -LiteralPath $fake }
    [IO.Directory]::Delete($dir, $false)
}
