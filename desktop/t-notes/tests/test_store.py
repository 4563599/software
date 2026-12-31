import base64
import hashlib
import http.client
import importlib.util
import json
import os
import tempfile
import threading
import time
import unittest
import uuid
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('sync_server', Path(__file__).parents[1] / 'server' / 'server.py')
server = importlib.util.module_from_spec(spec)
spec.loader.exec_module(server)


class StoreTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.store = server.Store(Path(self.temp.name) / 'test.sqlite3', hashlib.sha256(b'test-invite').hexdigest())
        self.owner = str(uuid.uuid4())
        self.encrypted = {'iv':base64.b64encode(b'x'*12).decode(), 'data':base64.b64encode(b'y'*32).decode()}
        self.profile = {'id':self.owner,'name':'test-vault','salt':base64.b64encode(b's'*16).decode(), 'check':self.encrypted,'auth':'a'*64}
        self.store.register(self.profile,'test-invite')

    def tearDown(self):
        self.temp.cleanup()

    def test_auth(self):
        self.assertEqual(self.store.login('test-vault','a'*64),self.owner)
        with self.assertRaises(server.ApiError):self.store.login('test-vault','wrong')
        self.assertNotIn('auth',self.store.profile('test-vault'))

    def test_enrollment_single_use(self):
        with self.assertRaises(server.ApiError):self.store.register(self.profile,'test-invite')
        with self.assertRaises(server.ApiError):self.store.register(self.profile,'wrong')

    def test_atomic_revision_and_retry(self):
        item={'id':str(uuid.uuid4()),'base':0,'envelope':self.encrypted}
        self.assertEqual(self.store.put(self.owner,item)['rev'],1)
        self.assertEqual(self.store.put(self.owner,item)['rev'],1)
        item['envelope']={**self.encrypted,'data':base64.b64encode(b'z'*32).decode()}
        with self.assertRaises(server.ApiError) as error:self.store.put(self.owner,item)
        self.assertEqual(error.exception.status,409)
        item['base']=1
        self.assertEqual(self.store.put(self.owner,item)['rev'],2)

    def test_blobs_apart_from_records(self):
        blob={'id':str(uuid.uuid4()),'base':0,'envelope':self.encrypted}
        self.assertEqual(self.store.put(self.owner,blob,'blobs')['rev'],1)
        self.assertEqual(self.store.put(self.owner,blob,'blobs')['rev'],1)
        # The notes listing never carries blobs, and the blob listing carries sizes only.
        self.assertEqual(self.store.list_records(self.owner),[])
        listing=self.store.list_blobs(self.owner)
        self.assertEqual([item['id'] for item in listing['items']],[blob['id']])
        self.assertNotIn('envelope',listing['items'][0])
        self.assertEqual(listing['used'],listing['items'][0]['size'])
        self.assertEqual(listing['limit'],server.MAX_BLOB_BYTES)
        self.assertEqual(self.store.get_blob(self.owner,blob['id'])['envelope'],self.encrypted)
        with self.assertRaises(server.ApiError) as error:self.store.get_blob(str(uuid.uuid4()),blob['id'])
        self.assertEqual(error.exception.status,404)
        with self.assertRaises(server.ApiError):self.store.get_blob(self.owner,'../../other')
        blob['envelope']={**self.encrypted,'data':base64.b64encode(b'z'*32).decode()}
        with self.assertRaises(server.ApiError) as error:self.store.put(self.owner,blob,'blobs')
        self.assertEqual(error.exception.status,409)
        blob['base']=1
        self.assertEqual(self.store.put(self.owner,blob,'blobs')['rev'],2)
        # A record with the same id is a separate item.
        self.assertEqual(self.store.put(self.owner,{**blob,'base':0})['rev'],1)

    def test_blob_quota_is_separate(self):
        original=server.LIMITS['blobs']
        server.LIMITS['blobs']=(400,1)
        try:
            self.store.put(self.owner,{'id':str(uuid.uuid4()),'base':0,'envelope':self.encrypted},'blobs')
            with self.assertRaises(server.ApiError) as error:
                self.store.put(self.owner,{'id':str(uuid.uuid4()),'base':0,'envelope':self.encrypted},'blobs')
            self.assertEqual(error.exception.status,413)
            self.store.put(self.owner,{'id':str(uuid.uuid4()),'base':0,'envelope':self.encrypted})
        finally:
            server.LIMITS['blobs']=original

    def test_isolation_and_validation(self):
        self.store.put(self.owner,{'id':str(uuid.uuid4()),'base':0,'envelope':self.encrypted})
        self.assertEqual(self.store.list_records(str(uuid.uuid4())),[])
        for value in ({}, {'iv':'x','data':'y'}, 'plaintext'):
            with self.assertRaises(server.ApiError):server.envelope(value)
        with self.assertRaises(server.ApiError):server.identifier('../../other')


class PageTests(unittest.TestCase):
    """The phone listener serves the page's files (and only them) beside the same API; the desktop listener serves none."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        root = Path(self.temp.name)
        (root / 'page').mkdir()
        (root / 'page' / 'index.html').write_text('<!doctype html><title>t</title>', encoding='utf-8')
        (root / 'page' / 'app.js').write_text('export {};', encoding='utf-8')
        (root / 'page' / 'notes.txt').write_text('not served', encoding='utf-8')
        (root / 'secret.js').write_text('outside the page folder', encoding='utf-8')
        store = server.Store(root / 'db.sqlite3', '')
        self.servers = []
        self.phone = self.start(server.SyncServer(('127.0.0.1', 0), store, str(root / 'page')))
        self.desktop = self.start(server.SyncServer(('127.0.0.1', 0), store))

    def start(self, http):
        self.servers.append(http)
        threading.Thread(target=http.serve_forever, daemon=True).start()
        return 'http://127.0.0.1:%d' % http.server_address[1]

    def tearDown(self):
        for http in self.servers:
            http.shutdown()
            http.server_close()
        self.temp.cleanup()

    def get(self, base, path):
        connection = http.client.HTTPConnection(base.split('//')[1], timeout=5)
        try:
            connection.request('GET', path)
            response = connection.getresponse()
            return response.status, response.headers, response.read()
        finally:
            connection.close()

    def test_page_with_strict_headers(self):
        status, headers, body = self.get(self.phone, '/')
        self.assertEqual(status, 200)
        self.assertEqual(body, b'<!doctype html><title>t</title>')
        self.assertEqual(headers['Content-Type'], 'text/html; charset=utf-8')
        self.assertIn("script-src 'self'", headers['Content-Security-Policy'])
        self.assertIn("img-src 'self' data: blob: https://webquoteklinepic.eastmoney.com/GetPic.aspx;", headers['Content-Security-Policy'])
        self.assertIn("connect-src 'self'", headers['Content-Security-Policy'])
        self.assertIn("frame-ancestors 'none'", headers['Content-Security-Policy'])
        self.assertEqual(headers['X-Content-Type-Options'], 'nosniff')
        status, headers, _ = self.get(self.phone, '/app.js')
        self.assertEqual((status, headers['Content-Type']), (200, 'text/javascript; charset=utf-8'))

    def test_only_page_files(self):
        for path in ('/notes.txt', '/../secret.js', '/%2e%2e/secret.js', '/page/app.js', '/.env', '/app.js.bak', '/App.js', '/missing.js'):
            status, _, _ = self.get(self.phone, path)
            self.assertEqual(status, 404, path)

    def test_api_beside_the_page(self):
        status, _, body = self.get(self.phone, '/health')
        self.assertEqual((status, json.loads(body)), (200, {'ok': True, 'schema': 1}))
        status, _, _ = self.get(self.phone, '/v1/records')
        self.assertEqual(status, 401)

    def test_no_page_on_the_desktop_listener(self):
        status, _, body = self.get(self.desktop, '/')
        self.assertEqual(status, 404)
        self.assertEqual(json.loads(body), {'error': 'Not found'})


class ServedTests(unittest.TestCase):
    """A server with one vault, asked over HTTP the way the pages and the computers do."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.store = server.Store(self.root / 'db.sqlite3', hashlib.sha256(b'test-invite').hexdigest())
        self.owner = str(uuid.uuid4())
        self.store.register({'id': self.owner, 'name': 'test-vault', 'salt': base64.b64encode(b's' * 16).decode(),
                             'check': self.sealed('check'), 'auth': 'a' * 64}, 'test-invite')
        self.files = server.Files(self.store, spare=0)
        self.http = server.SyncServer(('127.0.0.1', 0), self.store, files=self.files)
        threading.Thread(target=self.http.serve_forever, args=(0.02,), daemon=True).start()
        self.connections = []
        self.line = self.connect()
        self.token = self.ask('POST', '/v1/login', {'name': 'test-vault', 'auth': 'a' * 64}, line=self.connect())[1]['token']

    def tearDown(self):
        for line in self.connections:
            line.close()
        self.http.shutdown()
        self.http.server_close()
        self.temp.cleanup()

    def connect(self):
        self.connections.append(http.client.HTTPConnection('127.0.0.1', self.http.server_address[1], timeout=20))
        return self.connections[-1]

    @staticmethod
    def sealed(text):
        return {'iv': base64.b64encode(b'x' * 12).decode(), 'data': base64.b64encode(text.encode().ljust(32)).decode()}

    def ask(self, method, path, body=None, token=None, line=None):
        line = line or self.line
        data = body if isinstance(body, bytes) or body is None else json.dumps(body).encode()
        token = getattr(self, 'token', '') if token is None else token
        line.request(method, path, data, {'Authorization': 'Bearer ' + token})
        response = line.getresponse()
        raw = response.read()
        return response.status, json.loads(raw) if response.headers['Content-Type'].startswith('application/json') else raw


class IntradayTests(ServedTests):
    def test_only_signed_in_readers_share_the_short_quote_cache(self):
        path = '/v1/stocks/intraday'
        feed = {'success': True, 'date': '20261225', 'stocks': []}
        with patch.object(server, 'read_intraday', return_value=feed) as read:
            self.assertEqual(self.ask('GET', path, token='bad')[0], 401)
            read.assert_not_called()
            for _ in range(2):
                self.assertEqual(self.ask('GET', path), (200, feed))
            read.assert_called_once_with('')
            self.assertEqual(self.ask('GET', path+'?date=bad')[0], 400)
            self.assertEqual(self.ask('GET', path+'?date=20261224&date=20261225')[0], 400)
            read.return_value = dict(feed, date='20261224')
            self.assertEqual(self.ask('GET', path+'?date=20261224')[1]['date'], '20261224')
            read.assert_called_with('20261224')
            self.assertEqual(self.ask('GET', path), (200, feed))
            self.store.market.clear()
            read.side_effect = server.ApiError(503, 'Unavailable')
            self.assertEqual(self.ask('GET', path)[0], 503)

    def test_fixed_market_endpoint_and_bad_responses(self):
        with patch.object(server.http.client, 'HTTPConnection') as create:
            conn = create.return_value
            response = conn.getresponse.return_value
            response.status = 200
            response.read.return_value = b'{"success":true,"date":"20261225","stocks":[]}'
            self.assertEqual(server.read_intraday()['stocks'], [])
            create.assert_called_with('127.0.0.1', 9000, timeout=2)
            conn.request.assert_any_call('GET', '/api/pz/intraday')
            conn.request.assert_called_with('GET', '/api/pz1/focus?page=13&date=20261225')
            self.assertEqual(server.read_intraday('20261225')['date'], '20261225')
            conn.request.assert_any_call('GET', '/api/pz/intraday?date=20261225')
            with self.assertRaises(server.ApiError) as mismatch:
                server.read_intraday('20261224')
            self.assertEqual(mismatch.exception.status, 503)
            for status, code in [(404, 404), (200, 503), (500, 503)]:
                response.status, response.read.return_value = status, b'{}'
                with self.assertRaises(server.ApiError) as error:
                    server.read_intraday()
                self.assertEqual(error.exception.status, code)

    def test_page13_independent_ranking_and_same_date(self):
        metric = 'body_center_ma5_avg_pct_10d'
        def stock(code, flag, gain, distance):
            return {'name': 'example', 'code': code, 'yi_yin_yi_yang_10d': flag,
                    'today_change': gain, metric: distance}
        main = {'success': True, 'date': '20261225', 'stocks': []}
        focus = {'success': True, 'page': 13, 'date': '2026-12-25', 'updated_at': '2026-12-25 15:05:57',
                 'groups': {'five_pull_center_10d': [
                     stock('000001', 0, 10, 100), stock('000002', True, 9, None),
                     stock('000003', 1, 6, 0), stock('000004', '1', 3, 1.001),
                     stock('000005', 'YES', 2, 1.001), stock('000006', 'y', 0, -1),
                     dict(stock('000007', 'true', -4, 1.002), nearly_bare_yin_yang_10d=True)]}}
        with patch.object(server, '_market_json', side_effect=[dict(main), focus]) as get:
            data = server.read_intraday()
            self.assertEqual(get.call_args[0][0], '/api/pz1/focus?page=13&date=20261225')
            self.assertEqual(data['stocks'], [])
            self.assertEqual([s['code'] for s in data['five_pull_yin_yang']['stocks']],
                             ['000007', '000004', '000005', '000003', '000006', '000002'])
            self.assertEqual([s['code'] for s in data['five_pull_yin_yang']['stocks']
                              if s['nearly_bare_yin_yang_10d']], ['000007'])
        for failure, status in [(dict(focus, date='2026-12-24'), 503), (server.ApiError(404, 'No data'), 404)]:
            with patch.object(server, '_market_json', side_effect=[dict(main), failure]):
                data = server.read_intraday('20261225')
                self.assertEqual(data['stocks'], [])
                self.assertEqual(data['five_pull_yin_yang'], {'unavailable': status})


class RecordsTests(ServedTests):
    """What a page asks to learn what has changed, without loading every record each time."""

    def save(self, record_id, base, text, nonce):
        envelope = {'iv': base64.b64encode(nonce.encode().ljust(12)).decode(), 'data': base64.b64encode(text.encode().ljust(32)).decode()}
        status, answer = self.ask('PUT', '/v1/records', {'id': record_id, 'base': base, 'envelope': envelope})
        self.assertEqual(status, 200, answer)
        return [record_id, answer['rev'], envelope['iv']]

    def known(self, *records):
        lines = '\n'.join(' '.join(map(str, record)) for record in sorted(records))
        return self.ask('GET', '/v1/records?known=' + hashlib.sha256(lines.encode()).hexdigest())

    def test_a_check_lists_records_only_when_something_changed(self):
        self.assertEqual(self.known(), (200, {'same': True}))
        ids = sorted(str(uuid.uuid4()) for _ in range(3))
        records = [self.save(record_id, 0, 'first', 'a%d' % n) for n, record_id in enumerate(ids)]
        self.assertEqual(self.known(*reversed(records)), (200, {'same': True}))
        self.assertEqual(self.known(*records[:2]), (200, {'list': records}))
        # A change is seen by its revision, and also when an older copy of the server's data came back since and the
        # same revision was given again, to another text.
        changed = self.save(ids[1], 1, 'second', 'b')
        self.assertEqual(self.known(*records), (200, {'list': [records[0], changed, records[2]]}))
        self.assertEqual(self.known(records[0], [ids[1], 2, records[1][2]], records[2])[1], {'list': [records[0], changed, records[2]]})
        self.assertEqual(self.known(records[0], changed, records[2]), (200, {'same': True}))
        self.assertEqual(self.ask('GET', '/v1/records?known=nonsense')[1], {'list': [records[0], changed, records[2]]})

    def test_records_come_by_id(self):
        ids = [str(uuid.uuid4()) for _ in range(5)]
        for record_id in ids:
            self.save(record_id, 0, record_id[:8], record_id[:8])
        ask = lambda wanted: self.ask('GET', '/v1/records?' + '&'.join('id=' + record_id for record_id in wanted))
        status, answer = ask([ids[3], str(uuid.uuid4()), ids[1]])
        self.assertEqual((status, [item['id'] for item in answer['items']]), (200, [ids[3], ids[1]]))
        everything = {item['id']: item for item in self.ask('GET', '/v1/records')[1]['items']}
        self.assertEqual(sorted(everything), sorted(ids))
        self.assertEqual(answer['items'], [everything[ids[3]], everything[ids[1]]])
        # What does not fit into one answer is left for the next question; one record always fits.
        room = server.ANSWER
        try:
            for server.ANSWER, expected in ((200, 2), (1, 1)):
                self.assertEqual([item['id'] for item in ask(ids)[1]['items']], ids[:expected])
        finally:
            server.ANSWER = room
        self.assertEqual(ask(['../../other'])[0], 400)

    def test_strangers_learn_nothing(self):
        record = self.save(str(uuid.uuid4()), 0, 'mine', 'a')
        for query in ('', '?known=' + '0' * 64, '?id=' + record[0]):
            self.assertEqual(self.ask('GET', '/v1/records' + query, token='wrong')[0], 401)
        other = str(uuid.uuid4())
        self.assertEqual(self.store.some_records(other, [record[0]]), [])
        self.assertEqual(self.store.compare_records(other, ''), {'list': []})


class FilesTests(ServedTests):
    """The shared files: entries with their numbers, content in parts, and the rules that keep the disk in order."""

    def put(self, *items):
        status, answer = self.ask('PUT', '/v1/files', {'items': list(items)})
        self.assertEqual(status, 200, answer)
        return answer['items']

    def entry(self, text, base=0, object_id=None, parts=1, size=10, entry_id=None, **more):
        content = {'object': {'id': object_id, 'parts': parts, 'size': size}} if object_id else {}
        return {'id': entry_id or str(uuid.uuid4()), 'base': base, 'envelope': self.sealed(text), **content, **more}

    def part(self, object_id, number, data):
        return self.ask('PUT', f'/v1/files/part?object={object_id}&n={number}', data)

    def changes(self, since=0, wait=0, line=None):
        status, answer = self.ask('GET', f'/v1/files?since={since}&wait={wait}', line=line)
        self.assertEqual(status, 200)
        return answer

    def content(self):
        return sorted(str(path.relative_to(self.files.folder)).replace('\\', '/') for path in self.files.folder.rglob('*') if path.is_file())

    def test_entries_are_numbered_and_each_answered_for_itself(self):
        first, second = self.entry('one'), self.entry('two')
        self.assertEqual([(item['rev'], item['seq']) for item in self.put(first, second)], [(1, 1), (1, 2)])
        # The same write again, as after a lost answer, changes nothing.
        self.assertEqual(self.put(first)[0]['seq'], 1)
        # Written elsewhere meanwhile: refused, and the other entry of the same request is written all the same.
        stale, third = {**first, 'envelope': self.sealed('stale')}, self.entry('three')
        refused, written = self.put(stale, third)
        self.assertEqual((refused['error'], refused['rev']), (409, 1))
        self.assertEqual((written['rev'], written['seq']), (1, 3))
        self.assertEqual(self.put({**first, 'base': 1, 'envelope': self.sealed('newer')})[0], {'id': first['id'], 'rev': 2, 'seq': 4})
        answer = self.changes()
        self.assertEqual([item['id'] for item in answer['items']], [second['id'], third['id'], first['id']])
        self.assertEqual((answer['seq'], answer['more'], answer['used']), (4, False, 0))
        self.assertEqual(answer['items'][-1]['envelope'], self.sealed('newer'))
        self.assertIsNone(answer['items'][0]['object'])
        self.assertEqual([item['seq'] for item in self.changes(3)['items']], [4])
        self.assertEqual(self.changes(4)['items'], [])
        for wrong in ({}, {'items': []}, {'items': [{**first, 'base': -1}]}, {'items': [{**first, 'id': '../x'}]},
                      {'items': [{**first, 'envelope': 'plain'}]}, {'items': [self.entry('x', object_id=str(uuid.uuid4()), parts=0)]},
                      {'items': [self.entry('x', object_id=str(uuid.uuid4()), gone=True)]}):
            self.assertEqual(self.ask('PUT', '/v1/files', wrong)[0], 400, wrong)

    def test_a_long_list_comes_in_pages(self):
        page, server.PAGE = server.PAGE, 3
        try:
            self.put(*[self.entry(str(n)) for n in range(7)])
            seen, since, more = [], 0, True
            while more:
                answer = self.changes(since)
                seen += [item['seq'] for item in answer['items']]
                since, more = answer['seq'], answer['more']
            self.assertEqual((seen, since), ([1, 2, 3, 4, 5, 6, 7], 7))
        finally:
            server.PAGE = page

    def test_content_comes_and_goes_with_its_entries(self):
        thing = str(uuid.uuid4())
        self.assertEqual(self.part(thing, 0, b'early')[0], 404)
        file, copy = self.entry('file', object_id=thing, parts=3, size=30), self.entry('copy', object_id=thing, parts=3, size=30)
        self.put(file)
        self.assertEqual(self.changes()['used'], 30)
        self.assertEqual(self.part(thing, 2, b'third')[1], {'have': 1, 'parts': 3})
        self.assertEqual(self.ask('GET', f'/v1/files/object?id={thing}')[1]['missing'], [0, 1])
        self.assertEqual(self.ask('GET', f'/v1/files/part?object={thing}&n=0')[0], 425)
        self.part(thing, 0, b'first')
        self.assertEqual(self.changes(1)['items'], [])
        # Complete: the entry is told again, unchanged, and what it really takes counts from now on.
        self.assertEqual(self.part(thing, 1, b'second' * 40000)[1], {'have': 3, 'parts': 3})
        told = self.changes(1)['items'][0]
        self.assertEqual((told['id'], told['rev'], told['object']['have']), (file['id'], 1, 3))
        self.assertEqual(self.changes()['used'], 240010)
        self.assertEqual(self.ask('GET', f'/v1/files/part?object={thing}&n=1'), (200, b'second' * 40000))
        for number in (3, -1):
            self.assertEqual(self.part(thing, number, b'x')[0], 400)
        self.assertEqual(self.ask('GET', '/v1/files/part?object=../../db.sqlite3&n=0')[0], 400)
        # A second entry with the same content sends nothing, and keeps it when the first one goes.
        self.put(copy)
        self.put({**self.entry('gone', base=1, gone=True), 'id': file['id']})
        self.assertEqual(self.ask('GET', f'/v1/files/part?object={thing}&n=0'), (200, b'first'))
        self.assertEqual(self.content(), [f'{self.owner}/{thing}/{n}' for n in range(3)])
        # Renamed in one go, whichever comes first: the content stays.
        for old, new in ((copy['id'], 'a'), ('a', 'b')):
            names = {name: str(uuid.uuid5(uuid.NAMESPACE_OID, name)) for name in 'ab'}
            changes = [{**self.entry('gone', base=1, gone=True), 'id': names.get(old, old)},
                       self.entry('renamed', object_id=thing, parts=3, size=30, entry_id=names[new])]
            self.assertEqual([item.get('rev') for item in self.put(*changes)], [2, 1])
            self.assertEqual(self.ask('GET', f'/v1/files/object?id={thing}')[1]['missing'], [])
        copy['id'] = names['b']
        # The same part again counts once.
        self.assertEqual(self.part(thing, 0, b'again')[1], {'have': 3, 'parts': 3})
        self.assertEqual(self.changes()['used'], 240010)
        self.assertEqual(self.part(thing, 0, b'first')[1], {'have': 3, 'parts': 3})
        # A new version brings its own content; the old goes with the last entry that used it.
        newer = str(uuid.uuid4())
        self.put({**self.entry('newer', base=1, object_id=newer, size=5), 'id': copy['id']})
        self.assertEqual(self.ask('GET', f'/v1/files/part?object={thing}&n=0')[0], 404)
        self.assertEqual(self.content(), [])
        self.assertEqual(self.changes()['used'], 5)

    def test_a_picture_travels_over_the_phone_listener(self):
        # The notebook's pictures: one part each, under the id of their entry, sent from a computer and read on a phone.
        (self.root / 'page').mkdir()
        http = server.SyncServer(('127.0.0.1', 0), self.store, str(self.root / 'page'), self.files)
        threading.Thread(target=http.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(http.server_close)
        self.addCleanup(http.shutdown)
        phone = self.connect()
        phone.port = http.server_address[1]
        token = self.ask('POST', '/v1/login', {'name': 'test-vault', 'auth': 'a' * 64}, line=phone)[1]['token']
        phone = self.connect()
        phone.port = http.server_address[1]
        picture, sealed = str(uuid.uuid4()), os.urandom(300000)
        self.put(self.entry('{}', object_id=picture, size=len(sealed), entry_id=picture))
        self.assertEqual(self.ask('GET', f'/v1/files/part?object={picture}&n=0', token=token, line=phone)[0], 425)
        self.assertEqual(self.part(picture, 0, sealed)[1], {'have': 1, 'parts': 1})
        self.assertEqual(self.ask('GET', f'/v1/files/part?object={picture}&n=0', token=token, line=phone), (200, sealed))
        self.assertEqual(self.ask('GET', f'/v1/files/part?object={picture}&n=0', token='', line=phone)[0], 401)
        # Sent twice, as after a lost answer: told that it is there.
        self.assertEqual(self.put({**self.entry('{}', object_id=picture, size=1, entry_id=picture), 'envelope': self.sealed('other')})[0]['error'], 409)

    def test_room_is_kept_free(self):
        self.files.limit = 100
        big, small = self.entry('big', object_id=str(uuid.uuid4()), size=101), self.entry('small', object_id=str(uuid.uuid4()), size=60)
        refused, written = self.put(big, small)
        self.assertEqual((refused['error'], refused['full'], written['rev']), (413, 'space', 1))
        self.assertEqual(self.changes()['limit'], 100)
        # Space is taken from the start, before the content is there.
        self.assertEqual(self.put({**self.entry('next', object_id=str(uuid.uuid4()), size=41)})[0]['full'], 'space')
        self.put({**self.entry('gone', base=1, gone=True), 'id': small['id']})
        self.assertEqual(self.put({**self.entry('next', object_id=str(uuid.uuid4()), size=41)})[0]['rev'], 1)
        self.files.limit, self.files.spare = server.FILES_LIMIT, 1 << 60
        self.assertEqual(self.changes()['limit'], 0)

    def test_marks_of_deleted_files_make_room(self):
        most, server.MAX_ENTRIES = server.MAX_ENTRIES, 4
        try:
            items = [self.entry(str(n)) for n in range(4)]
            self.put(*items)
            self.assertEqual(self.put(self.entry('one too many'))[0]['full'], 'entries')
            self.put(*[{**self.entry('gone', base=1, gone=True), 'id': item['id']} for item in items[:2]])
            self.assertEqual(self.put(self.entry('fits now'))[0]['rev'], 1)
        finally:
            server.MAX_ENTRIES = most
        # Whoever has not seen the dropped mark reads the list again from the start; whoever has goes on.
        self.assertEqual(self.changes(4)['reset'], 'cleared')
        self.assertNotIn('reset', self.changes(5))
        self.assertEqual(len(self.changes()['items']), 4)
        # Numbers this database never gave out: an older copy of it was put back.
        self.assertEqual(self.changes(999)['reset'], 'restored')

    def test_old_marks_are_dropped(self):
        item = self.entry('file')
        self.put(item)
        self.put({**self.entry('gone', base=1, gone=True), 'id': item['id']})
        with self.store.connect() as db:
            db.execute('UPDATE entries SET updated=1')
        self.put(self.entry('other'))
        self.assertEqual([entry['gone'] for entry in self.changes()['items']], [False])
        self.assertEqual(self.changes(1)['reset'], 'cleared')

    def test_waiting_ends_with_the_news(self):
        answers = []
        waiting = threading.Thread(target=lambda: answers.append(self.changes(0, 20, self.connect())))
        waiting.start()
        while not self.files.waiting:
            time.sleep(0.01)
        thing = str(uuid.uuid4())
        self.put(self.entry('news', object_id=thing, size=5))
        waiting.join(10)
        self.assertEqual(len(answers[0]['items']), 1)
        # So does the last part of a file.
        since = self.changes()['seq']
        waiting = threading.Thread(target=lambda: answers.append(self.changes(since, 20, self.connect())))
        waiting.start()
        while not self.files.waiting:
            time.sleep(0.01)
        self.part(thing, 0, b'there')
        waiting.join(10)
        self.assertEqual(answers[1]['items'][0]['object']['have'], 1)
        self.assertEqual(self.files.waiting, 0)
        # When enough wait already, the others are answered at once.
        most, server.MAX_WAITING = server.MAX_WAITING, 0
        try:
            start = time.monotonic()
            self.assertEqual(self.changes(self.changes()['seq'], 20)['items'], [])
            self.assertLess(time.monotonic() - start, 5)
        finally:
            server.MAX_WAITING = most

    def test_strangers_store_nothing_and_hear_so(self):
        thing = str(uuid.uuid4())
        self.put(self.entry('file', object_id=thing, size=5))
        for token in ('', 'wrong'):
            status, answer = self.ask('PUT', f'/v1/files/part?object={thing}&n=0', b'x' * 1000000, token=token)
            self.assertEqual((status, answer), (401, {'error': 'Session expired'}))
            self.assertEqual(self.ask('GET', '/v1/files', token=token)[0], 401)
        self.assertEqual(self.content(), [])
        # The same connection goes on after a refusal.
        self.assertEqual(self.part(thing, 0, b'mine')[0], 200)

    def test_connections_stay_open_for_files_only(self):
        self.changes()
        socket_before = self.line.sock
        self.changes()
        self.assertIsNotNone(socket_before)
        self.assertIs(self.line.sock, socket_before)
        self.ask('GET', '/health')
        self.assertIsNone(self.line.sock)

    def test_a_broken_upload_leaves_no_part(self):
        thing = str(uuid.uuid4())
        self.put(self.entry('file', object_id=thing, size=5000))
        line = self.connect()
        line.putrequest('PUT', f'/v1/files/part?object={thing}&n=0')
        line.putheader('Authorization', 'Bearer ' + self.token)
        line.putheader('Content-Length', '5000')
        line.endheaders(b'only a piece of it')
        line.sock.close()
        line.close()
        deadline = time.monotonic() + 10
        time.sleep(0.2)
        while time.monotonic() < deadline and self.content():
            time.sleep(0.02)
        self.assertEqual(self.content(), [])
        self.assertEqual(self.ask('GET', f'/v1/files/object?id={thing}')[1]['missing'], [0])

    def test_a_restart_puts_things_right(self):
        kept, lost = str(uuid.uuid4()), str(uuid.uuid4())
        self.put(self.entry('kept', object_id=kept, size=5), self.entry('lost', object_id=lost, size=5))
        self.part(kept, 0, b'kept')
        self.part(lost, 0, b'lost')
        before = self.changes()['seq']
        folder = self.files.folder
        (folder / self.owner / lost / '0').unlink()
        (folder / '1234.new').write_bytes(b'half')
        orphan, aside, other = folder / self.owner / str(uuid.uuid4()), folder / '1234.old', folder / 'backups' / 'vault'
        for path in (orphan, aside, other):
            path.mkdir(parents=True)
            (path / '0').write_bytes(b'x')
        self.http.files = self.files = server.Files(self.store, spare=0)
        self.assertEqual(self.content(), sorted([f'{self.owner}/{kept}/0', 'backups/vault/0']))
        # The entry whose content is gone is told again, so that the computer that has the file sends it.
        answer = self.changes(before)
        self.assertEqual([(item['object']['id'], item['object']['have']) for item in answer['items']], [(lost, 0)])

    def test_a_server_without_files_says_so(self):
        self.http.files = None
        self.assertEqual(self.ask('GET', '/v1/files')[0], 404)
        self.assertEqual(self.ask('PUT', '/v1/files/part?object=x&n=0', b'x' * 100000)[0], 404)


if __name__=='__main__':unittest.main()
