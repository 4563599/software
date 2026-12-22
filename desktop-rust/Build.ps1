# Windows x64. Run from the source checkout, in a normal Windows user session
# (DPAPI needs the current user's profile). No startup entries are changed.
[CmdletBinding()]
param([switch]$Offline,[switch]$SkipTests,[switch]$NoPackage)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$originalPath=$env:PATH
$originalLinker=$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER
$originalFlags=$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS
Push-Location $PSScriptRoot
try {
    if (!(Get-Command cargo.exe -ErrorAction SilentlyContinue)) {
        $env:PATH=(Join-Path $env:USERPROFILE '.cargo\bin')+';'+$env:PATH
    }
    if (!(Get-Command cargo.exe -ErrorAction SilentlyContinue)) { throw 'Install stable Rust and Cargo first.' }
    if ((rustc.exe -vV) -match '^host: x86_64-pc-windows-gnu') {
        $local=Join-Path $PSScriptRoot 'build\mingw64\bin'
        if (Test-Path -LiteralPath (Join-Path $local 'as.exe')) { $env:PATH=$local+';'+$env:PATH }
        $needed=@('dlltool.exe','as.exe')
        # LLVM's dlltool (llvm-ar.exe from rustup's llvm-tools, copied as dlltool.exe) works without as.exe. Its import
        # libraries need rust-lld: GNU ld links them without an error, but the programs crash when they start.
        if ((cmd.exe /c 'dlltool.exe --help 2>&1' | Out-String) -match 'llvm-dlltool') {
            $needed=@('dlltool.exe')
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER='rust-lld'
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS='-Clinker-flavor=ld.lld'
        }
        foreach ($tool in $needed) {
            if (!(Get-Command $tool -ErrorAction SilentlyContinue)) { throw 'Add MinGW-w64 binutils to PATH or use the Rust MSVC toolchain and Visual Studio Build Tools.' }
        }
    }
    $options=@('--locked','--workspace')
    if ($Offline) { $options+='--offline' }
    if (!$SkipTests) {
        cargo.exe fmt --all -- --check
        if ($LASTEXITCODE) { throw 'Formatting check failed.' }
        cargo.exe clippy @options --all-targets -- -D warnings
        if ($LASTEXITCODE) { throw 'Clippy failed.' }
        cargo.exe test @options
        if ($LASTEXITCODE) { throw 'Rust tests failed.' }
    }
    cargo.exe build --release @options
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    if (!$SkipTests) {
        $bin=Join-Path $PSScriptRoot 'target\release'
        $test=Start-Process -FilePath (Join-Path $bin 'desktop-tools.exe') -ArgumentList '--self-test' -PassThru -WindowStyle Hidden
        if (!$test.WaitForExit(10000) -or $test.ExitCode) { throw 'Native window test failed.' }
        powershell.exe -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File .\logs\tests\bridge.ps1 -Bin $bin
        if ($LASTEXITCODE) { throw 'Log bridge test failed.' }
        powershell.exe -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File .\android\tests\bridge.tests.ps1
        if ($LASTEXITCODE) { throw 'Android bridge test failed.' }
    }
    if (!$NoPackage) { & .\Package.ps1 -Offline:$Offline }
} finally {
    Pop-Location
    $env:PATH=$originalPath
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$originalLinker
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS=$originalFlags
}
