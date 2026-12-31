"""Asks the running sync server on this machine whether it answers, on the phone port too, and whether it shares files."""
import json
import ssl
import sys
import time
import urllib.error
import urllib.request

config = json.load(open('/opt/tnotes/config.json'))
port, phone = config.get('port', 18443), config.get('mobile')
context = ssl.create_default_context()
# The certificate is made for the address computers use, not for this one.
context.check_hostname, context.verify_mode = False, ssl.CERT_NONE


def ask(path, port=port):
    try:
        with urllib.request.urlopen(f'https://127.0.0.1:{port}{path}', timeout=5, context=context) as answer:
            return answer.status
    except urllib.error.HTTPError as error:
        return error.code


for attempt in range(10):
    try:
        if ask('/health') == 200:
            break
    except OSError:
        pass
    time.sleep(1)
else:
    sys.exit('The server does not answer.')
# Without a login the notes and the files refuse alike; a server that shares no files does not know the address.
if ask('/v1/records') != 401:
    sys.exit('The server does not ask for a login.')
if phone and {ask(path, phone['port']) for path in ('/', '/app.js', '/rich.js')} != {200}:
    sys.exit('The phone page does not answer.')
print('Notes:', 'working, on phones too.' if phone else 'working.',
      'Shared files:', 'working.' if ask('/v1/files') == 401 else 'OFF, see journalctl -u tnotes.')
