. (Join-Path $PSScriptRoot 'log-tools.ps1')

function Initialize-CombinedLog {
    Initialize-LogTools
}

function Show-CombinedLog {
    param(
        [Parameter(Mandatory)][System.Windows.Forms.Form]$Owner,
        [Parameter(Mandatory)][AllowEmptyString()][string]$AdbPath,
        [Parameter(Mandatory)][AllowEmptyString()][string]$Serial,
        [string]$DeviceName = '',
        # 'octopus' or 'evchargo': whose app is read and which Bluetooth log format it writes.
        [string]$Project = 'octopus'
    )

    Initialize-CombinedLog
    return [Codex.Combined.CombinedLogWindow]::Open($Owner, $AdbPath, $Serial, $DeviceName, $Project)
}
