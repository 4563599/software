import base64
import hashlib
import http.client
import importlib.util
import json
import tempfile
import threading
import unittest
import uuid
from pathlib import Path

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


if __name__=='__main__':unittest.main()
