# Puts T Notes on phones: installs the phone page and the updated server.py on the sync server (installed earlier by
# install_remote.py), sets up the phone port and its certificates there (setup_mobile.py; the first time only), and
# saves the root certificate to install on phones on this computer's desktop. The server's tests run there first;
# if they fail, nothing on the server changes. The main port and the certificate the desktops trust stay as they are.
# Everything goes through one SSH login (the files travel as a tar stream on its input), so a server that wants a
# password or an approval for each login asks once. A user other than root installs through sudo, which must then
# work without a password (sudo -n).
#
#   powershell -ExecutionPolicy Bypass -File t-notes\server\Deploy-Mobile.ps1 [-User root] [-Server 1.2.3.4] [-Port 18888] [-RenewCertificate]
param(
    [string]$User = 'root',
    # Defaults to the host in %LOCALAPPDATA%\TNotes\server.json, the server this computer syncs with. The phone
    # certificate is made for this address.
    [string]$Server = '',
    [int]$Port = 18888,
    # Makes new phone certificates (phones then need the new root certificate installed).
    [switch]$RenewCertificate
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$notes = Split-Path -Parent $here
if (-not $Server) {
    $config = Join-Path $env:LOCALAPPDATA 'TNotes\server.json'
    if (-not (Test-Path -LiteralPath $config)) { throw 'No server given and no TNotes server.json found; pass -Server.' }
    $Server = ([uri]((Get-Content -LiteralPath $config -Raw | ConvertFrom-Json).url)).Host
}
if ($Server -notmatch '^[A-Za-z0-9.:-]+$' -or $User -notmatch '^[a-z_][a-z0-9_-]*$') { throw 'Invalid server or user name.' }
if ($Port -le 1024 -or $Port -ge 65536) { throw 'Invalid phone port.' }
$target = "$User@$Server"

# Same layout as the repository for the tests (../server/server.py); the page's files all in one folder.
$stage = Join-Path ([IO.Path]::GetTempPath()) ('tnotes-mobile-' + [guid]::NewGuid().ToString('N'))
$archive = $stage + '.tgz'
New-Item -ItemType Directory -Path (Join-Path $stage 'server'), (Join-Path $stage 'tests'), (Join-Path $stage 'mobile') -Force | Out-Null
try {
    foreach ($name in 'server.py', 'setup_mobile.py') { Copy-Item -LiteralPath (Join-Path $here $name) -Destination (Join-Path $stage 'server') }
    Copy-Item -LiteralPath (Join-Path $notes 'tests\test_store.py') -Destination (Join-Path $stage 'tests')
    foreach ($name in 'index.html', 'app.js', 'export.js', 'style.css', 'manifest.webmanifest') { Copy-Item -LiteralPath (Join-Path $notes "mobile\$name") -Destination (Join-Path $stage 'mobile') }
    foreach ($name in 'crypto.js', 'rich.js', 'grammar.js', 'bank.js', 'stocks.js', 'folders.js', 'notebook.js', 'notedoc.js', 'noteedit.js', 'noteicons.js', 'pictures.js', 'notebook.css', 'icon.svg') { Copy-Item -LiteralPath (Join-Path $notes "client\web\$name") -Destination (Join-Path $stage 'mobile') }
    foreach ($file in Get-ChildItem -LiteralPath $stage -Recurse -File) {
        if ([IO.File]::ReadAllText($file.FullName).StartsWith('%TSD-Header')) { throw "$($file.Name) is stored encrypted by the file protection on this computer; it would reach the server unreadable." }
    }

    # Runs on the server in the unpacked folder: the tests as the SSH user, the installing steps as root. Progress
    # goes to stderr (this terminal); stdout carries only setup_mobile.py's result.
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $renew = if ($RenewCertificate) { ' --renew' } else { '' }
    $script = @(
        'set -e',
        'exec 3>&1 1>&2',
        'cd "$(dirname "$0")"',
        'python3 -m unittest discover -s tests -p test_store.py',
        'python3 -m py_compile server/setup_mobile.py',
        'S=; [ "$(id -u)" -eq 0 ] || S="sudo -n"',
        '$S test -f /opt/tnotes/config.json',
        "`$S cp -p /opt/tnotes/server.py /opt/tnotes/server.py.bak-$stamp",
        '$S install -m 644 server/server.py /opt/tnotes/server.py',
        '$S install -d -m 755 /opt/tnotes/mobile',
        '$S install -m 644 mobile/* /opt/tnotes/mobile/',
        "`$S python3 server/setup_mobile.py --address $Server --port $Port$renew > result.json",
        '$S systemctl restart tnotes.service',
        'sleep 2',
        '$S systemctl is-active tnotes.service',
        'cat result.json >&3',
        ''
    ) -join "`n"
    [IO.File]::WriteAllText((Join-Path $stage 'deploy.sh'), $script, (New-Object Text.ASCIIEncoding))
    & (Join-Path $env:SystemRoot 'System32\tar.exe') --format ustar -czf $archive -C $stage server tests mobile deploy.sh
    if ($LASTEXITCODE -ne 0) { throw 'Packing the files failed.' }

    # The folder on the server goes when the login ends, whatever happened. No double quotes in this command:
    # Windows would mangle them on the way to ssh.
    $remote = 'D=$(mktemp -d /tmp/tnotes-mobile.XXXXXX) && trap ''rm -rf $D'' EXIT && tar -xzf - -C $D && sh $D/deploy.sh'
    Write-Output "Logging in to $target (approve the login if the server asks), then testing, installing and restarting tnotes.service ..."
    $start = New-Object Diagnostics.ProcessStartInfo ((Get-Command ssh -CommandType Application | Select-Object -First 1).Source)
    $start.Arguments = $target + ' "' + $remote + '"'
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    # .NET writes the console input encoding's byte order mark (UTF-8 consoles have one) at the start of the redirected
    # input, which would break the archive; an encoding without one while ssh starts avoids it.
    $consoleInput = [Console]::InputEncoding
    try { [Console]::InputEncoding = New-Object Text.UTF8Encoding $false } catch { }
    try { $ssh = [Diagnostics.Process]::Start($start) } finally { try { [Console]::InputEncoding = $consoleInput } catch { } }
    $reading = $ssh.StandardOutput.ReadToEndAsync()
    $bytes = [IO.File]::ReadAllBytes($archive)
    # Waits here while the login (and its approval) is pending; fails only if ssh has already quit.
    try { $ssh.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length); $ssh.StandardInput.Close() } catch { }
    $ssh.WaitForExit()
    $output = $reading.Result
    if ($ssh.ExitCode -ne 0) { throw "The deployment stopped (ssh exit code $($ssh.ExitCode), see above). If the login or the tests failed, the server was not changed." }
    $line = $output -split "`r?`n" | Where-Object { $_ -match '^\{' } | Select-Object -Last 1
    if (-not $line) { throw 'Installed, but the server sent no result.' }
    $result = $line | ConvertFrom-Json
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $archive -Force -ErrorAction SilentlyContinue
}

# The root certificate, for phones: DER (.cer) opens on iPhone and Android alike.
$pem = [string]$result.root_certificate
$der = [Convert]::FromBase64String((($pem -replace '-----[A-Z ]+-----', '') -replace '\s', ''))
$certificateFile = Join-Path ([Environment]::GetFolderPath('Desktop')) 'TNotes-Phone-Root.cer'
[IO.File]::WriteAllBytes($certificateFile, $der)

# Whether the phone port answers with a certificate from this root (a cloud security group may still block it). A TLS
# handshake, not only a connection: a VPN in TUN mode accepts every connection itself and drops it later.
function Test-PhonePort([byte[]]$rootDer) {
    $root = New-Object Security.Cryptography.X509Certificates.X509Certificate2 (, $rootDer)
    $check = {
        param($sender, $certificate, $chain, $errors)
        $own = New-Object Security.Cryptography.X509Certificates.X509Chain
        $own.ChainPolicy.RevocationMode = 'NoCheck'
        $own.ChainPolicy.VerificationFlags = 'AllowUnknownCertificateAuthority'
        [void]$own.ChainPolicy.ExtraStore.Add($root)
        $built = $own.Build((New-Object Security.Cryptography.X509Certificates.X509Certificate2 $certificate))
        $built -and $own.ChainElements[$own.ChainElements.Count - 1].Certificate.Thumbprint -eq $root.Thumbprint
    }.GetNewClosure()
    $client = New-Object Net.Sockets.TcpClient
    try {
        if (-not $client.ConnectAsync($Server, $Port).Wait(5000)) { return $false }
        $client.ReceiveTimeout = 8000
        $client.SendTimeout = 8000
        $tls = New-Object Net.Security.SslStream ($client.GetStream(), $false, [Net.Security.RemoteCertificateValidationCallback]$check)
        $tls.AuthenticateAsClient($Server, $null, [Security.Authentication.SslProtocols]::Tls12, $false)
        return $tls.IsAuthenticated
    } catch { return $false } finally { $client.Dispose() }
}
$reachable = Test-PhonePort $der

Write-Output ''
Write-Output ('Phone page:        https://' + $Server + ':' + $Port + '/')
Write-Output ('Root certificate:  ' + $certificateFile + $(if ($result.certificates_made) { ' (new)' } else { ' (unchanged)' }))
Write-Output ('SHA-256:           ' + $result.root_sha256)
Write-Output ('Server firewall:   ' + $result.firewall)
if ($reachable) { Write-Output ('Port ' + $Port + ' answers with the phone certificate.') }
else { Write-Output ('Port ' + $Port + ' does not answer with the phone certificate from this computer: allow inbound TCP ' + $Port + ' in the cloud console (security group / firewall).') }
