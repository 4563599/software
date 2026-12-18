$ErrorActionPreference = 'Stop'
# The C# loader: a DLL is compiled once and used again, changed sources are compiled again and the old DLL goes, and a
# mistake in a source is reported with its file and line.
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')
$folder = Join-Path ([IO.Path]::GetTempPath()) ('csharp-loader-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $folder | Out-Null
$before = $env:CODEX_CSHARP_LIBRARIES
$env:CODEX_CSHARP_LIBRARIES = Join-Path $folder 'lib with space'
try {
    $one = Join-Path $folder 'One.cs.txt'
    $two = Join-Path $folder 'Two.cs.txt'
    [IO.File]::WriteAllText($one, "using System;`nnamespace LoaderTest { public static class One { public static string Text() { return Two.Value + `"\u4e2d`"; } } }")
    [IO.File]::WriteAllText($two, 'namespace LoaderTest { static class Two { internal const string Value = "v1"; } }')
    Import-CSharp -Name 'Loader.Test' -Path $one, $two
    if ([LoaderTest.One]::Text() -ne ('v1' + [char]0x4E2D)) { throw 'The compiled types do not work.' }
    $first = @(Get-ChildItem -LiteralPath $env:CODEX_CSHARP_LIBRARIES)
    if ($first.Count -ne 1 -or $first[0].Name -notmatch '^Loader\.Test-[0-9a-f]{16}\.dll$') { throw 'Expected exactly one DLL and no draft.' }
    $written = $first[0].LastWriteTimeUtc
    Start-Sleep -Milliseconds 50
    Import-CSharp -Name 'Loader.Test' -Path $one, $two
    if ((Get-Item -LiteralPath $first[0].FullName).LastWriteTimeUtc -ne $written) { throw 'Unchanged sources were compiled again.' }

    # An old DLL that no window uses goes when the sources change; another tool's stays.
    $unused = Join-Path $env:CODEX_CSHARP_LIBRARIES 'Loader.Test-0123456789abcdef.dll'
    $other = Join-Path $env:CODEX_CSHARP_LIBRARIES 'Loader.TestOther-0123456789abcdef.dll'
    [IO.File]::WriteAllText($unused, 'old'); [IO.File]::WriteAllText($other, 'other')
    [IO.File]::WriteAllText($two, 'namespace LoaderTest { static class Two { internal const string Value = "v2"; } }')
    $changed = & (Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe') -NoProfile -ExecutionPolicy Bypass -Command ". '$(Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')'; Import-CSharp -Name 'Loader.Test' -Path '$one', '$two'; [LoaderTest.One]::Text().Substring(0, 2)"
    if ($changed -ne 'v2') { throw "Changed sources were not compiled again: $changed" }
    if ((Test-Path -LiteralPath $unused) -or -not (Test-Path -LiteralPath $other)) { throw 'Old DLLs were not tidied up right.' }

    [IO.File]::WriteAllText($two, "namespace LoaderTest {`n static class Two { internal const string Value = missing; } }")
    $message = ''
    try { Import-CSharp -Name 'Loader.Broken' -Path $one, $two } catch { $message = $_.Exception.Message }
    if ($message -notmatch 'Two\.cs\.txt\(2,\d+\).*error CS\d+') { throw "A mistake in a source was not reported with its place: $message" }
    if (@(Get-ChildItem -LiteralPath $env:CODEX_CSHARP_LIBRARIES -Filter '*Broken*').Count) { throw 'A failed compilation left a file behind.' }
}
finally {
    $env:CODEX_CSHARP_LIBRARIES = $before
    Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Output 'PASS: C# parts are compiled once, reused, compiled again when changed, and report mistakes with their place.'
