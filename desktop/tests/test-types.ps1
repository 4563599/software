# Small C# types the tests need, compiled the same way as the tools' own (csharp-loader.ps1), into a folder of their own.
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')

function Add-TestType {
    param([string]$Name, [string]$Definition)

    $folder = Join-Path ([IO.Path]::GetTempPath()) 'codex-test-types'
    New-Item -ItemType Directory -Path $folder -Force | Out-Null
    $source = Join-Path $folder ($Name + '.cs.txt')
    [IO.File]::WriteAllText($source, $Definition, (New-Object Text.UTF8Encoding($false)))
    $before = $env:CODEX_CSHARP_LIBRARIES
    $env:CODEX_CSHARP_LIBRARIES = $folder
    try { Import-CSharp -Name $Name -Path $source -Reference @('System.dll') }
    finally { $env:CODEX_CSHARP_LIBRARIES = $before }
}
