param(
    # Run without a window: copy new Claude conversations into the records folder, then exit.
    # The notes backend starts this when transcripts have changed, so rounds are kept (and synced)
    # even if the AI records window is never opened before Claude removes old transcripts.
    [switch]$Archive
)

. (Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')

function Initialize-AiRecords {
    if (-not ('Codex.AiRecords.AiRecordsWindow' -as [type])) { Add-AiRecordsTypes }
    # Codex conversations are exported from its SQLite databases before each load: by the Rust notes backend, else by Node.
    $exporter = Join-Path (Split-Path -Parent $PSScriptRoot) 't-notes\client\codex-records.cjs'
    if ($env:DESKTOP_RUST_BIN) {
        $native = Join-Path $env:DESKTOP_RUST_BIN 'tnotes-backend.exe'
        if (Test-Path -LiteralPath $native) { $exporter = $native }
    }
    [Codex.AiRecords.ChatArchive]::CodexExporter = $exporter
}

function Add-AiRecordsTypes {
    Import-CSharp -Name 'Codex.AiRecords' -Path @('AiRecords.cs.txt', 'AiRecordsWindow.cs.txt', 'RustLogs.cs.txt' | ForEach-Object { Join-Path $PSScriptRoot $_ }) -Reference @('System.dll', 'System.Core.dll', 'System.Windows.Forms.dll', 'System.Drawing.dll', 'System.Web.Extensions.dll')
}

function Show-AiRecords {
    param([Parameter(Mandatory)][System.Windows.Forms.Form]$Owner)

    Initialize-AiRecords
    [Codex.AiRecords.AiRecordsWindow]::Open($Owner)
}

if ($Archive) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.Web.Extensions
    Initialize-AiRecords
    [void][Codex.AiRecords.ChatArchive]::LoadAll($null)
    [Codex.AiRecords.ChatArchive]::RequestSync()
}
