"""Sets up the phone listener of an installed T Notes server (install_remote.py made it). Run as root on the server.

Phones only trust certificates that chain to a root installed on them, and iPhones also require the server
certificate to be marked for TLS servers and valid for at most 825 days. So this makes:
  - a private root certificate that can vouch only for this server's address (name constraints), to install on phones;
  - a server certificate signed by it, for the phone port;
and deletes the root's private key as soon as it has signed, so the root can never vouch for anything else.
The main port and its certificate, which the desktops trust, are left as they are.

Existing phone certificates are kept unless --renew is given. Prints JSON with the root certificate (public).
"""
import argparse
import hashlib
import ipaddress
import json
import os
import pwd
import re
import secrets
import ssl
import subprocess
import tempfile
from pathlib import Path

ROOT = Path('/opt/tnotes')


def run(*args):
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout


def names(address):
    """subjectAltName and the root's name constraint for an IP address or a DNS name."""
    try:
        ip = ipaddress.ip_address(address)
        mask = '255.255.255.255' if ip.version == 4 else 'FFFF:FFFF:FFFF:FFFF:FFFF:FFFF:FFFF:FFFF'
        return 'IP:' + str(ip), 'permitted;IP:' + str(ip) + '/' + mask
    except ValueError:
        if len(address) > 253 or not all(re.fullmatch(r'[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?', label) for label in address.split('.')):
            raise ValueError('Invalid server address')
        return 'DNS:' + address, 'permitted;DNS:' + address


def make_certificates(address, cert, key, root_cert):
    san, constraint = names(address)
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        root_key = work / 'root-key.pem'
        run('openssl', 'req', '-x509', '-newkey', 'rsa:3072', '-sha256', '-nodes', '-days', '3650',
            '-keyout', str(root_key), '-out', str(work / 'root.pem'),
            '-subj', '/CN=TNotes Phone Root ' + address,
            '-addext', 'basicConstraints=critical,CA:TRUE,pathlen:0',
            '-addext', 'keyUsage=critical,keyCertSign,cRLSign',
            '-addext', 'nameConstraints=critical,' + constraint,
            '-addext', 'subjectKeyIdentifier=hash')
        run('openssl', 'req', '-newkey', 'rsa:3072', '-sha256', '-nodes',
            '-keyout', str(work / 'key.pem'), '-out', str(work / 'request.pem'), '-subj', '/CN=' + address)
        (work / 'extensions.cnf').write_text(
            'basicConstraints=critical,CA:FALSE\n'
            'keyUsage=critical,digitalSignature,keyEncipherment\n'
            'extendedKeyUsage=serverAuth\n'
            'subjectAltName=' + san + '\n'
            'authorityKeyIdentifier=keyid\n'
            'subjectKeyIdentifier=hash\n')
        run('openssl', 'x509', '-req', '-in', str(work / 'request.pem'), '-CA', str(work / 'root.pem'),
            '-CAkey', str(root_key), '-set_serial', '0x' + secrets.token_hex(16), '-days', '800', '-sha256',
            '-extfile', str(work / 'extensions.cnf'), '-out', str(work / 'cert.pem'))
        # The root signs nothing else, ever: its key goes with this temporary folder.
        root_key.write_bytes(os.urandom(root_key.stat().st_size))
        root_key.unlink()
        group = pwd.getpwnam('tnotes').pw_gid
        for source, target, mode, owner_group in ((work / 'cert.pem', cert, 0o644, 0), (work / 'key.pem', key, 0o640, group),
                                                  (work / 'root.pem', root_cert, 0o644, 0)):
            target.write_bytes(source.read_bytes())
            os.chown(target, 0, owner_group)
            target.chmod(mode)


def open_firewall(port):
    if subprocess.run(['systemctl', 'is-active', '--quiet', 'firewalld']).returncode == 0:
        run('firewall-cmd', '--add-port=' + str(port) + '/tcp')
        run('firewall-cmd', '--permanent', '--add-port=' + str(port) + '/tcp')
        return 'firewalld'
    try:
        if 'Status: active' in run('ufw', 'status'):
            run('ufw', 'allow', str(port) + '/tcp')
            return 'ufw'
    except (OSError, subprocess.CalledProcessError):
        pass
    return 'none'


def close_firewall(port):
    """Closes the phone port used before (when it moves); quietly does nothing where it was not open."""
    if subprocess.run(['systemctl', 'is-active', '--quiet', 'firewalld']).returncode == 0:
        subprocess.run(['firewall-cmd', '--remove-port=' + str(port) + '/tcp'], capture_output=True)
        subprocess.run(['firewall-cmd', '--permanent', '--remove-port=' + str(port) + '/tcp'], capture_output=True)
        return
    try:
        if 'Status: active' in run('ufw', 'status'):
            subprocess.run(['ufw', 'delete', 'allow', str(port) + '/tcp'], capture_output=True)
    except (OSError, subprocess.CalledProcessError):
        pass


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--address', required=True, help='the public IP or host name phones open')
    parser.add_argument('--port', type=int, default=18888)
    parser.add_argument('--renew', action='store_true')
    args = parser.parse_args()
    if not 1024 < args.port < 65536:
        raise ValueError('Invalid phone port')
    config_path = ROOT / 'config.json'
    config = json.loads(config_path.read_text())
    if args.port == config.get('port', 18443):
        raise ValueError('The phone port must differ from the main port')
    cert, key, root_cert, page = ROOT / 'mobile-cert.pem', ROOT / 'mobile-key.pem', ROOT / 'mobile-root.pem', ROOT / 'mobile'
    made = args.renew or not (cert.exists() and key.exists() and root_cert.exists())
    if made:
        make_certificates(args.address, cert, key, root_cert)
    page.mkdir(mode=0o755, exist_ok=True)
    previous = config.get('mobile', {}).get('port')
    config['mobile'] = {'port': args.port, 'cert': str(cert), 'key': str(key), 'root': str(page)}
    stat = config_path.stat()
    config_path.write_text(json.dumps(config))
    os.chown(config_path, stat.st_uid, stat.st_gid)
    config_path.chmod(stat.st_mode & 0o777)
    firewall = open_firewall(args.port)
    if isinstance(previous, int) and previous != args.port and previous != config.get('port', 18443):
        close_firewall(previous)
    pem = root_cert.read_text()
    fingerprint = hashlib.sha256(ssl.PEM_cert_to_DER_cert(pem)).hexdigest().upper()
    print(json.dumps({'port': args.port, 'certificates_made': made, 'firewall': firewall,
                      'root_certificate': pem, 'root_sha256': ':'.join(fingerprint[i:i + 2] for i in range(0, 64, 2))}))


if __name__ == '__main__':
    main()
