# The window for files shared between computers. The notes backend carries the files; this only shows them and passes on
# what is done in the window.

. (Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')

function Initialize-FileSync {
    if ('Codex.FileSync.FileSyncWindow' -as [type]) { return }
    Import-CSharp -Name 'Codex.FileSync' -Path @('FileSync.cs.txt', 'FileSyncWindow.cs.txt' | ForEach-Object { Join-Path $PSScriptRoot $_ }) -Reference @('System.dll', 'System.Core.dll', 'System.Windows.Forms.dll', 'System.Drawing.dll', 'System.Web.Extensions.dll')
}

function Read-FileSyncStatus {
    # What the backend last wrote for the button: new files, percent going up and down. Nothing while it has not.
    param([Parameter(Mandatory = $true)][string]$Path)

    $none = [pscustomobject]@{ Fresh = 0; Up = $null; Down = $null }
    try {
        $status = [IO.File]::ReadAllText($Path) | ConvertFrom-Json
        if ($null -eq $status) { return $none }
        return [pscustomobject]@{ Fresh = [int]$status.fresh; Up = $status.up; Down = $status.down }
    }
    catch {
        return $none
    }
}
