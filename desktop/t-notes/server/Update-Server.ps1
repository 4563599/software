# Updates server.py on an existing T Notes sync server (installed by install_remote.py) without touching its data, and
# the phone page where Deploy-Mobile.ps1 has put one. The new server.py is tested on the server first (Python runs
# there, not on this computer); only then is the running copy backed up, replaced and the service restarted. If the
# new one does not answer, the old one goes back.
# Everything goes through one SSH login (the files travel as a tar stream on its input), so a server that wants a
# password or an approval for each login asks once.
#
#   powershell -ExecutionPolicy Bypass -File t-notes\server\Update-Server.ps1 [-User root] [-Server 1.2.3.4] [-LookOnly]
param(
    [string]$User = 'root',
    # Defaults to the host in %LOCALAPPDATA%\TNotes\server.json, the server this computer syncs with.
    [string]$Server = '',
    # Runs the tests there and shows the room on the disk, but installs nothing.
    [switch]$LookOnly
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
if (-not $Server) {
    $config = Join-Path $env:LOCALAPPDATA 'TNotes\server.json'
    if (-not (Test-Path -LiteralPath $config)) { throw 'No server given and no TNotes server.json found; pass -Server.' }
    $Server = ([uri]((Get-Content -LiteralPath $config -Raw | ConvertFrom-Json).url)).Host
}
if ($Server -notmatch '^[A-Za-z0-9.:-]+$' -or $User -notmatch '^[a-z_][a-z0-9_-]*$') { throw 'Invalid server or user name.' }
$target = "$User@$Server"

# Same layout as the repository, so the tests find ../server/server.py.
$stage = Join-Path ([IO.Path]::GetTempPath()) ('tnotes-update-' + [guid]::NewGuid().ToString('N'))
$archive = $stage + '.tgz'
$notes = Split-Path -Parent $here
New-Item -ItemType Directory -Path (Join-Path $stage 'server'), (Join-Path $stage 'tests'), (Join-Path $stage 'mobile') -Force | Out-Null
try {
    foreach ($name in 'server.py', 'check_server.py') { Copy-Item -LiteralPath (Join-Path $here $name) -Destination (Join-Path $stage 'server') }
    Copy-Item -LiteralPath (Join-Path $notes 'tests\test_store.py') -Destination (Join-Path $stage 'tests')
    foreach ($name in 'index.html', 'app.js', 'export.js', 'style.css', 'manifest.webmanifest') { Copy-Item -LiteralPath (Join-Path $notes "mobile\$name") -Destination (Join-Path $stage 'mobile') }
    foreach ($name in 'crypto.js', 'rich.js', 'grammar.js', 'bank.js', 'stocks.js', 'folders.js', 'notebook.js', 'notedoc.js', 'noteedit.js', 'noteicons.js', 'pictures.js', 'notebook.css', 'icon.svg') { Copy-Item -LiteralPath (Join-Path $notes "client\web\$name") -Destination (Join-Path $stage 'mobile') }
    foreach ($file in Get-ChildItem -LiteralPath $stage -Recurse -File) {
        if ([IO.File]::ReadAllText($file.FullName).StartsWith('%TSD-Header')) { throw "$($file.Name) is stored encrypted by the file protection on this computer; it would reach the server unreadable." }
    }

    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $install = if ($LookOnly) { @('echo "Only looked, nothing installed."') } else {
        @(
            "cp -p /opt/tnotes/server.py /opt/tnotes/server.py.bak-$stamp",
            'install -m 644 server/server.py /opt/tnotes/server.py',
            'if test -d /opt/tnotes/mobile; then',
            "  cp -a /opt/tnotes/mobile /opt/tnotes/mobile.bak-$stamp",
            '  install -m 644 mobile/* /opt/tnotes/mobile/',
            'fi',
            'systemctl restart tnotes.service',
            'if python3 server/check_server.py; then',
            "  echo 'Updated. The version before is kept beside it, with .bak-$stamp at the end of its name.'",
            'else',
            "  install -m 644 /opt/tnotes/server.py.bak-$stamp /opt/tnotes/server.py",
            "  if test -d /opt/tnotes/mobile.bak-$stamp; then install -m 644 /opt/tnotes/mobile.bak-$stamp/* /opt/tnotes/mobile/; fi",
            '  systemctl restart tnotes.service',
            '  python3 server/check_server.py || true',
            '  echo "The new version did not answer, so the version before was put back."; exit 1',
            'fi'
        )
    }
    $script = (@(
        'set -e',
        'cd "$(dirname "$0")"',
        'test -f /opt/tnotes/config.json',
        'echo "Disk:   $(df -h --output=size,used,avail,pcent /var/lib/tnotes | tail -1)   (size, used, free)"',
        'echo "Notes:  $(du -sh /var/lib/tnotes | cut -f1)"',
        'echo "Memory: $(free -m | sed -n 2p)"',
        'python3 -m unittest discover -s tests -p test_store.py'
    ) + $install + @('')) -join "`n"
    [IO.File]::WriteAllText((Join-Path $stage 'update.sh'), $script, (New-Object Text.ASCIIEncoding))
    & (Join-Path $env:SystemRoot 'System32\tar.exe') --format ustar -czf $archive -C $stage server tests mobile update.sh
    if ($LASTEXITCODE -ne 0) { throw 'Packing the files failed.' }

    # The folder on the server goes when the login ends, whatever happened. No double quotes in this command:
    # Windows would mangle them on the way to ssh.
    $remote = 'D=$(mktemp -d /tmp/tnotes-update.XXXXXX) && trap ''rm -rf $D'' EXIT && tar -xzf - -C $D && sh $D/update.sh 2>&1'
    Write-Output "Logging in to $target (approve the login if the server asks), then testing and installing ..."
    $start = New-Object Diagnostics.ProcessStartInfo ((Get-Command ssh -CommandType Application | Select-Object -First 1).Source)
    $start.Arguments = $target + ' "' + $remote + '"'
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    # .NET writes the console input encoding's byte order mark (UTF-8 consoles have one) at the start of the redirected
    # input, which would break the archive; an encoding without one while ssh starts avoids it.
    $consoleInput = [Console]::InputEncoding
    try { [Console]::InputEncoding = New-Object Text.UTF8Encoding $false } catch { }
    try { $ssh = [Diagnostics.Process]::Start($start) } finally { try { [Console]::InputEncoding = $consoleInput } catch { } }
    $bytes = [IO.File]::ReadAllBytes($archive)
    # Waits here while the login (and its approval) is pending; fails only if ssh has already quit.
    try { $ssh.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length); $ssh.StandardInput.Close() } catch { }
    $ssh.WaitForExit()
    if ($ssh.ExitCode -ne 0) { throw "The update stopped (ssh exit code $($ssh.ExitCode), see above). The server runs the version it had before." }
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $archive -Force -ErrorAction SilentlyContinue
}
