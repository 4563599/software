. (Join-Path $PSScriptRoot 'log-tools.ps1')

function Initialize-NetLog {
    # Compiled together with the BLE analyzer and the combined log (log-tools.ps1 lists the sources).
    if ('Codex.NetLog.NetLogWindow' -as [type]) { return }
    Initialize-LogTools
}

function Show-NetLog {
    param(
        [Parameter(Mandatory)][System.Windows.Forms.Form]$Owner,
        [Parameter(Mandatory)][AllowEmptyString()][string]$AdbPath,
        [Parameter(Mandatory)][AllowEmptyString()][string]$Serial,
        [string]$DeviceName = '',
        # Log lines to parse right away (a step handed over from the combined log), and where they came from.
        [string[]]$Lines = @(),
        [string]$Source = '',
        # 'octopus' or 'evchargo': whose app's log the live capture reads.
        [string]$Project = 'octopus'
    )

    Initialize-NetLog
    $window = [Codex.NetLog.NetLogWindow]::Open($Owner, $AdbPath, $Serial, $DeviceName, $Project)
    if ($Lines.Count -gt 0) { [void]$window.ImportLog($Lines, $Source) }
    return $window
}
