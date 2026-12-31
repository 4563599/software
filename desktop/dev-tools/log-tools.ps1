. (Join-Path (Split-Path -Parent $PSScriptRoot) 'csharp-loader.ps1')

function Initialize-LogTools {
    # The BLE analyzer, the network log and the combined log are one assembly, since the combined log parses with the
    # other two.
    if ('Codex.Combined.CombinedLogWindow' -as [type]) { return }
    if (('Codex.Ble.AnalyzerWindow' -as [type]) -or ('Codex.NetLog.NetLogWindow' -as [type])) {
        # Loaded by an older version of these scripts: the types cannot be compiled again in this process. The words
        # come from text.json (this file stays ASCII), so even an older tool window shows them.
        $words = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'text.json'), [Text.Encoding]::UTF8) | ConvertFrom-Json
        throw [InvalidOperationException]::new([string]$words.LogToolsRestart)
    }

    $files = @(
        'BleAnalyzerWindow.cs.txt', 'BleLogParser.cs.txt', 'BleProtocol.cs.txt', 'BleProjects.cs.txt', 'BleSources.cs.txt',
        'BleLogcatCapture.cs.txt', 'BleProtocolDoc.cs.txt',
        'NetLog.cs.txt', 'SocketLog.cs.txt', 'NetLogWindow.cs.txt',
        'CombinedLog.cs.txt', 'CombinedLogWindow.cs.txt', 'RustLogs.cs.txt'
    )
    Import-CSharp -Name 'Codex.LogTools' -Path @($files | ForEach-Object { Join-Path $PSScriptRoot $_ }) -Reference @('System.dll', 'System.Core.dll', 'System.Windows.Forms.dll', 'System.Drawing.dll', 'System.Xml.dll', 'System.IO.Compression.dll', 'System.Web.Extensions.dll')
}
