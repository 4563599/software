# Run after cargo build -p desktop-logs. Both paths run in fresh Windows
# PowerShell processes so static initialization in the hosts cannot be shared.
param(
    [string]$Bin = (Join-Path $PSScriptRoot '..\..\target\debug'),
    [ValidateSet('Compare', 'Managed', 'Native')][string]$Engine = 'Compare'
)
$ErrorActionPreference = 'Stop'
$workspace = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$output = Join-Path $workspace 'test-output\logs'
$tools = Join-Path (Split-Path $workspace -Parent) 'desktop\dev-tools'
$Bin = [IO.Path]::GetFullPath($Bin)
function Assert-SameValue($Left, $Right, [string]$Path) {
    # Reflection can enumerate DTO members in a different order after deserialization.
    if ($null -eq $Left -and $null -eq $Right) { return }
    if ($null -eq $Left -or $null -eq $Right -or $Left.GetType() -ne $Right.GetType()) { throw "Type mismatch at $Path" }
    if ($Left -is [Collections.IDictionary]) {
        if ($Left.Count -ne $Right.Count) { throw "Field count mismatch at $Path" }
        foreach ($key in $Left.Keys) {
            if (!$Right.ContainsKey($key)) { throw "Missing $Path.$key" }
            Assert-SameValue $Left[$key] $Right[$key] "$Path.$key"
        }
    } elseif ($Left -is [array]) {
        if ($Left.Length -ne $Right.Length) { throw "Length mismatch at $Path" }
        for ($i = 0; $i -lt $Left.Length; $i++) { Assert-SameValue $Left[$i] $Right[$i] "$Path[$i]" }
    } elseif (!$Left.Equals($Right)) { throw "Value mismatch at $Path" }
}
if ($Engine -eq 'Compare') {
    if (-not (Test-Path -LiteralPath (Join-Path $Bin 'desktop_logs.dll') -PathType Leaf)) {
        throw "Build desktop-logs first. No desktop_logs.dll in $Bin."
    }
    foreach ($mode in 'Managed', 'Native') {
        & powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $PSCommandPath -Engine $mode -Bin $Bin
        if ($LASTEXITCODE) { throw "$mode bridge test failed." }
    }
    $old = [IO.File]::ReadAllText((Join-Path $output 'Managed.json'))
    $new = [IO.File]::ReadAllText((Join-Path $output 'Native.json'))
    Add-Type -AssemblyName System.Web.Extensions
    $json = [System.Web.Script.Serialization.JavaScriptSerializer]::new()
    Assert-SameValue ($json.DeserializeObject($old)) ($json.DeserializeObject($new)) 'snapshot'
    Write-Output 'PASS: both WinForms assemblies produced matching BLE, HTTP, timeline and conversation data.'
    return
}

$env:CODEX_CSHARP_LIBRARIES = Join-Path $output 'compiled'
$env:DESKTOP_RUST_BIN = if ($Engine -eq 'Native') { $Bin } else { $null }
$env:DESKTOP_RUST_LOGS_ALL = if ($Engine -eq 'Native') { '1' } else { $null }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.Web.Extensions
. (Join-Path $tools 'log-tools.ps1')
. (Join-Path $tools 'ai-records.ps1')
Initialize-LogTools
Initialize-AiRecords
$flags = [Reflection.BindingFlags]'NonPublic,Static'
$logs = [Codex.Ble.Protocol].Assembly.GetType('Codex.RustLogs')
$ai = [Codex.AiRecords.ChatArchive].Assembly.GetType('Codex.RustLogs')
foreach ($bridge in $logs, $ai) {
    if ($bridge.GetProperty('Available', $flags).GetValue($null) -ne ($Engine -eq 'Native')) {
        throw "The $Engine parser was not selected."
    }
}

$sample = 'FB065600AA0500181F0100227204'
$reply = 'FB 06 56 00 0A 05 00 14 1F 01 00 22 68 7D'
$frames = foreach ($hex in @($sample, $reply, 'FB065600AA0500181F0100227205', 'FB06F', 'FB06**', ('FB' * 1025))) {
    [Codex.Ble.Protocol]::Decode($hex)
}
if (!$frames[0].ChecksumOk -or !$frames[1].ChecksumOk -or $frames[2].ChecksumOk -or !$frames[4].IsRedacted) {
    throw 'Frame validation failed.'
}

$bar = [char]0x2502
$start = [string][char]0x250C
$end = [string][char]0x2514
$dash = [string][char]0x2500
$heading = '  1795143070.100000  8100  900 D '
$url = 'https://example.invalid/' + [char]0x4E2D + ('x' * 123)
$request = @("URL: $url", 'Method: @POST', 'Headers:', ($start + ' A: one:1'), ($end + ' A: two'), 'Body:', '  payload  ')
$response = @('is success : true - Received in: 156ms', 'Status Code: 200 / OK', 'Body:', '{"ok":true}')
function New-HttpBox([string]$Tag, [string[]]$Lines) {
    $heading + $Tag + ': ' + $start + $dash
    foreach ($line in $Lines) {
        for ($i = 0; $i -le $line.Length; $i += 110) {
            $heading + '-A-' + $Tag + ': ' + $bar + ' ' + $line.Substring($i, [Math]::Min(110, $line.Length - $i))
        }
    }
    $heading + $Tag + ': ' + $end + $dash
}
$lines = @(
    $heading + 'BLE_TAG: ' + $sample
    New-HttpBox 'HttpLog-Request-aa' $request
    $heading + 'BLE_TAG: ' + $reply
    New-HttpBox 'HttpLog-Response-cc' $response
)
$flow = [Codex.Combined.FlowParser]::new([Codex.Ble.BleProject]::Octopus, 'example.log')
$steps = [Collections.Generic.List[object]]::new()
foreach ($line in $lines) {
    if (![Codex.Combined.FlowParser]::Relevant($line)) { throw 'Unexpected log filtering.' }
    foreach ($step in $flow.Feed($line)) { if (!$steps.Contains($step)) { $steps.Add($step) } }
}
foreach ($step in $flow.EndOfLog()) { if (!$steps.Contains($step)) { $steps.Add($step) } }
if ($steps.Count -ne 2 -or $steps[0].Ble.Send.Command -ne 0xAA -or $steps[0].Ble.Receive.Command -ne 0x0A) {
    throw 'BLE pairing failed.'
}
$call = $steps[1].Net
if ($call.Url -cne $url -or $call.ElapsedMs -ne 156 -or $call.StatusCode -ne 200 -or
    $call.Request.Headers.Count -ne 2 -or $call.Request.Body -cne '  payload  ') { throw 'HTTP pairing failed.' }
$detail = foreach ($step in $steps) { [Codex.Combined.FlowText]::Detail($step).Text }

# A synthetic transcript, never a user's conversation folder. No archive or sync.
$file = Join-Path $output 'fixture.jsonl'
[IO.File]::WriteAllLines($file, [string[]]@(
    '{"type":"custom-title","customTitle":"Test"}'
    '{"type":"user","turnOrigin":"human","timestamp":"2026-11-01T10:00:00Z","message":{"content":[{"type":"text","text":"\u4e2d"},{"type":"image"}]}}'
    '{"type":"assistant","message":{"content":[{"type":"text","text":"working"}]}}'
    '{"type":"user","message":{"content":[{"type":"tool_result","content":"hidden"}]}}'
    '{"type":"assistant","timestamp":"2026-11-01T10:02:00Z","message":{"content":[{"type":"text","text":"done"}]}}'
    '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"show_widget","id":"w","input":{"title":"test","widget_code":"<svg><title>A &amp; B</title></svg>"}}]}}'
    '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"show_widget","id":"w","input":{"title":"test","widget_code":"<svg/>"}}]}}'
    '{"type":"user","turnOrigin":"host_synthetic","message":{"content":"next"}}'
), [Text.UTF8Encoding]::new($false))
$json = [System.Web.Script.Serialization.JavaScriptSerializer]::new()
$sessionData = [Codex.AiRecords.ChatArchive]::ReadTranscript($file, $json)
if ($sessionData.Records.Count -ne 2 -or !$sessionData.Records[1].Handed -or $sessionData.Records[0].Process.Count -ne 1 -or
    $sessionData.Records[0].Widgets.Count -ne 1 -or $sessionData.Records[0].Widgets[0].Caption -cne 'A & B') {
    throw 'Conversation, drawing or turn boundaries differ.'
}

# Ensure a silent DTO conversion failure cannot masquerade as a passing test.
if ($Engine -eq 'Native') {
    $frameType = [Codex.Ble.Protocol].GetNestedType('InspectedFrame', 'NonPublic')
    $boxType = [Codex.NetLog.NetLogParser].GetNestedType('ParsedBox', 'NonPublic')
    $chatType = [Codex.AiRecords.ChatArchive].GetNestedType('ParsedTranscript', 'NonPublic')
    $frame = $logs.GetMethod('Read', $flags).MakeGenericMethod($frameType).Invoke($null, @(3, $sample))
    $box = $logs.GetMethod('Read', $flags).MakeGenericMethod($boxType).Invoke($null, @(2, $response))
    $chat = $ai.GetMethod('Read', $flags).MakeGenericMethod($chatType).Invoke($null, @(7, [string]$file))
    $order = $logs.GetMethod('Order', $flags).Invoke($null, @([long[]](12,9,12),[long[]](3,1,2)))
    if ($frame.Crc -ne 0x0472 -or $box.Code -ne 200 -or $chat.Records.Count -ne 2 -or ($order -join ',') -ne '1,2,0') {
        throw 'A native result did not reach its .NET data type.'
    }
}
$snapshot = [ordered]@{ frames = $frames; http = $call; detail = $detail; title = $sessionData.Title; rounds = $sessionData.Records }
[IO.File]::WriteAllText((Join-Path $output ($Engine + '.json')), $json.Serialize($snapshot))
