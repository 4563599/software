# Loads the C# parts of these tools from compiled DLLs. Dot-source this file; it defines functions only.
# Add-Type -TypeDefinition compiles through temporary files that the file protection on some computers encrypts, so the
# compiler cannot read them. Here the compiler reads the source files themselves and its result is kept, which also
# makes every later start faster.

function Get-CSharpLibraryFolder {
    # Beside these scripts, not in the user's data folder: the same for every way the tools are started. Git ignores it.
    if ($env:CODEX_CSHARP_LIBRARIES) { return $env:CODEX_CSHARP_LIBRARIES }
    return (Join-Path $PSScriptRoot 'compiled')
}

function Import-CSharp {
    param(
        # Names the DLL; one name per set of sources.
        [Parameter(Mandatory = $true)][ValidatePattern('^[A-Za-z][A-Za-z.]*$')][string]$Name,

        # The source files, UTF-8.
        [Parameter(Mandatory = $true)][string[]]$Path,

        # Assemblies of .NET Framework the sources use, beside mscorlib.
        [string[]]$Reference = @('System.dll', 'System.Core.dll')
    )

    # The DLL carries a fingerprint of its sources: changed sources are compiled again by themselves.
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $buffer = New-Object System.IO.MemoryStream
        $settings = [Text.Encoding]::UTF8.GetBytes('1|' + [Environment]::Version + '|' + ($Reference -join '|'))
        $buffer.Write($settings, 0, $settings.Length)
        foreach ($file in $Path) {
            $bytes = [IO.File]::ReadAllBytes($file)
            $length = [BitConverter]::GetBytes([int]$bytes.Length)
            $buffer.Write($length, 0, 4)
            $buffer.Write($bytes, 0, $bytes.Length)
        }
        $buffer.Position = 0
        $fingerprint = ([BitConverter]::ToString($sha.ComputeHash($buffer)) -replace '-', '').Substring(0, 16).ToLowerInvariant()
    }
    finally {
        $sha.Dispose()
    }
    $folder = Get-CSharpLibraryFolder
    $library = Join-Path $folder ($Name + '-' + $fingerprint + '.dll')
    # One at a time: a second window starting meanwhile waits instead of loading half a file.
    $gate = New-Object System.Threading.Mutex($false, ('Local\CodexCSharp-' + $Name))
    try {
        try { [void]$gate.WaitOne(60000) } catch [System.Threading.AbandonedMutexException] { }
        if (-not (Test-Path -LiteralPath $library -PathType Leaf)) {
            Invoke-CSharpCompiler -Path $Path -Reference $Reference -Library $library
            # DLLs of earlier sources; one still in use by another window stays until the next time.
            Get-ChildItem -LiteralPath $folder -Filter ($Name + '-*.dll') -File |
                Where-Object { $_.FullName -ne $library -and $_.Name -match ('^' + [regex]::Escape($Name) + '-[0-9a-f]{16}\.dll$') } |
                ForEach-Object { try { [IO.File]::Delete($_.FullName) } catch { } }
        }
        Add-Type -Path $library
    }
    finally {
        try { $gate.ReleaseMutex() } catch { }
        $gate.Dispose()
    }
}

function Invoke-CSharpCompiler {
    param([string[]]$Path, [string[]]$Reference, [string]$Library)

    $compiler = Join-Path ([Runtime.InteropServices.RuntimeEnvironment]::GetRuntimeDirectory()) 'csc.exe'
    if (-not (Test-Path -LiteralPath $compiler -PathType Leaf)) { throw "The C# compiler is missing: $compiler" }
    $folder = Split-Path -Parent $Library
    if (-not (Test-Path -LiteralPath $folder)) { New-Item -ItemType Directory -Path $folder -Force | Out-Null }
    $done = $false
    $arguments = @('/nologo', '/target:library', '/optimize+', '/utf8output', '/codepage:65001', ('/out:"' + $Library + '"'))
    $arguments += $Reference | ForEach-Object { '/reference:' + $_ }
    $arguments += $Path | ForEach-Object { '"' + $_ + '"' }
    $start = New-Object System.Diagnostics.ProcessStartInfo($compiler, ($arguments -join ' '))
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $process = [System.Diagnostics.Process]::Start($start)
    try {
        $output = $process.StandardOutput.ReadToEnd()
        $process.WaitForExit()
        if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Library)) {
            $errors = @($output -split "`r?`n" | Where-Object { $_ -match 'error' } | Select-Object -First 5)
            throw ('C# compiler: ' + $(if ($errors.Count) { $errors -join [Environment]::NewLine } else { $output.Trim() }))
        }
        $done = $true
    }
    finally {
        $process.Dispose()
        if (-not $done -and (Test-Path -LiteralPath $Library)) { try { [IO.File]::Delete($Library) } catch { } }
    }
}
