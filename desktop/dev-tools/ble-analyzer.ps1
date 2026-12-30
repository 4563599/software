. (Join-Path $PSScriptRoot 'log-tools.ps1')

function Initialize-BleAnalyzer {
    # Compiled together with the network log and the combined log (log-tools.ps1 lists the sources).
    if ('Codex.Ble.AnalyzerWindow' -as [type]) { return }
    Initialize-LogTools
}

function Show-BleAnalyzer {
    param(
        [Parameter(Mandatory)][System.Windows.Forms.Form]$Owner,
        [Parameter(Mandatory)][AllowEmptyString()][string]$AdbPath,
        [Parameter(Mandatory)][AllowEmptyString()][string]$Serial,
        [string]$DeviceName = '',
        # Log lines to parse right away (the file open in the log viewer), and where they came from.
        [string[]]$Lines = @(),
        [string]$Source = '',
        # 'octopus' or 'evchargo': whose log format, protocol document and call sites to use.
        [string]$Project = 'octopus'
    )

    Initialize-BleAnalyzer
    $window = [Codex.Ble.AnalyzerWindow]::Open($Owner, $AdbPath, $Serial, $DeviceName, $Project)
    if ($Lines.Count -gt 0) { [void]$window.ImportLog($Lines, $Source) }
    return $window
}
