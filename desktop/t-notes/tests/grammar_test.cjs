'use strict';
// 语法学习: lessons taken from AI record archives (grammar.cjs), published as monthly books through the AI records
// sync, merged between two computers, and read back the way the phone does it (client/web/grammar.js, run here with
// Node's Web Crypto). Uses an in-memory server with server.py's blob rules; no real records are read.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const zlib = require('node:zlib');
const {createAiSync, blobId, seal, pack} = require('../client/ai-sync.cjs');
const {createGrammar, grammarId, grammarSection, syntaxOf, lessonsOf} = require('../client/grammar.cjs');

function fakeServer() {
  const store = new Map(), tokens = new Set();
  async function request(method, url, body, token) {
    if (method === 'POST' && url === '/v1/login') { const value = crypto.randomUUID(); tokens.add(value); return {status: 200, data: {token: value}}; }
    if (!url.startsWith('/v1/blobs')) return {status: 404, data: {error: 'Not found'}};
    if (!tokens.has(token)) return {status: 401, data: {}};
    if (method === 'GET' && url === '/v1/blobs')
      return {status: 200, data: {items: [...store.entries()].map(([id, row]) => ({id, rev: row.rev, size: row.envelope.length, updated: 0})), used: 0, limit: 32 * 1024 * 1024}};
    if (method === 'GET') {
      const id = url.split('id=')[1], row = store.get(id);
      return row ? {status: 200, data: {id, rev: row.rev, envelope: JSON.parse(row.envelope), updated: 0}} : {status: 404, data: {error: 'Not found'}};
    }
    if (method === 'PUT') {
      assert.ok(Buffer.from(body.envelope.data, 'base64').length <= 160000, 'blob over the server limit');
      assert.match(body.id, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
      const row = store.get(body.id), encoded = JSON.stringify(body.envelope);
      if (row && row.envelope === encoded) return {status: 200, data: {id: body.id, rev: row.rev}};
      if ((!row && body.base !== 0) || (row && row.rev !== body.base)) return {status: 409, data: {}};
      const rev = (row ? row.rev : 0) + 1;
      store.set(body.id, {rev, envelope: encoded});
      return {status: 200, data: {id: body.id, rev}};
    }
    return {status: 404, data: {}};
  }
  return {request, store};
}

// .NET ticks of a local wall-clock time, as the archives keep them.
const ticks = (y, m, d, h, mi) => (Date.UTC(y, m - 1, d, h, mi) * 10000) + 621355968000000000;
const answer = (feature, names) => [
  '> **功能**：' + feature,
  '> **范围**：`Demo.kt`、strings.xml 的未提交修改 · 共 2 个文件 · 3 处变更',
  '', '## 1 / 2　Demo.kt', '代码讲解……', '', '## 2 / 2　strings.xml', '资源讲解……', '', '---', '',
  '## 语法学习（按主题分组）', '',
  '### 一、空安全', '',
  ...names.flatMap((name, i) => ['#### ' + (i + 1) + '. ' + name + '（Kotlin 独有）', '- **代码**：`val a = b ?: c`', '',
    '```kotlin', 'val name: String? = null', '---', 'println(name ?: "未知")   // 输出 未知', '```', '']),
  '---', '', '收尾总结：讲了 ' + names.length + ' 个语法。',
].join('\n');
const writeArchive = (root, session, records, extra = {}) => {
  const json = JSON.stringify({Session: session, Project: 'evchargo', Machine: 'PC-A', Records: records, ...extra});
  fs.writeFileSync(path.join(root, 'sessions', session + '.json.gz'), zlib.gzipSync(Buffer.from(json)));
};

const key = crypto.randomBytes(32), vault = crypto.randomUUID();
const credentials = async () => ({key, auth: 'a'.repeat(64), vault, name: 'vault-name'});
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'grammar-test-'));
const computer = name => { const root = path.join(temp, name); fs.mkdirSync(path.join(root, 'sessions'), {recursive: true}); return root; };

(async () => {
  try {
    // ---- Taking lessons out of an answer.
    const text = answer('网络配置页', ['安全调用 `?.`', 'Elvis 操作符 `?:`']);
    const section = grammarSection(text);
    assert.ok(section.startsWith('### 一、空安全'), 'the section starts after its heading');
    assert.ok(section.includes('println(name ?: "未知")'), 'a --- inside a code block does not end the section');
    assert.ok(!section.includes('收尾总结'), 'the summary after the closing --- is left out');
    assert.deepEqual(syntaxOf(section).map(s => [s.n, s.name, s.kind]), [[1, '安全调用 ?.', 'Kotlin 独有'], [2, 'Elvis 操作符 ?:', 'Kotlin 独有']]);
    assert.equal(grammarSection('只是普通回答\n## 1 / 1 Demo.kt'), null);

    const records = [
      {Question: '/kte DeviceCaroActivity', Answer: text, QuestionTicks: ticks(2026, 11, 30, 9, 15), AnswerTicks: ticks(2026, 11, 30, 9, 17)},
      // Answered in two texts: the lesson sits in the earlier one.
      {Question: '解释一下改的代码', Process: [answer('设备列表', ['伴生对象 `companion object`'])], Answer: '还有问题告诉我', QuestionTicks: ticks(2026, 11, 29, 20, 40), AnswerTicks: ticks(2026, 11, 29, 20, 41)},
      {Question: '普通问题', Answer: '普通回答', QuestionTicks: ticks(2026, 11, 29, 8, 0)},
      // kte with nothing worth teaching: no lesson.
      {Question: '/kte', Answer: '## 语法学习（按主题分组）\n\n这次的修改没有用到需要讲的语法', QuestionTicks: ticks(2026, 11, 28, 8, 0)},
    ];
    const found = lessonsOf({Session: 's1', Project: 'evchargo', Source: 'Codex', Records: records});
    assert.equal(found.length, 2);
    assert.deepEqual([found[0].day, found[0].time, found[0].skill, found[0].feature, found[0].files, found[0].source, found[0].project],
      ['2026-11-30', '09:17', 'kte', '网络配置页', 'Demo.kt、strings.xml', 'Codex', 'evchargo']);
    assert.deepEqual([found[1].day, found[1].time, found[1].feature, found[1].syntax.length], ['2026-11-29', '20:41', '设备列表', 1]);
    assert.notEqual(found[0].id, found[1].id);
    // Codex may write the scope line without a colon; the file headings still name the class (not ones inside code).
    const codexAnswer = ['> **范围**　`Earthing.kt` 是已暂存的新文件。', '', '## 1 / 1　`Earthing.kt`', '```kotlin', '## 2 / 2 Fake.kt', '```', '',
      '## 语法学习（按主题分组）', '', '#### 1. 枚举类（Kotlin 独有）', '讲解', '---'].join('\n');
    const codexLesson = lessonsOf({Session: 's2', Source: 'Codex', Records: [{Question: '$kte', Answer: codexAnswer, QuestionTicks: ticks(2026, 11, 30, 11, 10)}]})[0];
    assert.deepEqual([codexLesson.files, codexLesson.source], ['Earthing.kt', 'Codex']);

    // ---- The same class explained again the same day by the same tool replaces the earlier lesson; the other tool's
    // lesson, another class and another day stay.
    const again = computer('again'), classAnswer = (file, feature) => answer(feature, ['枚举类']).replace('## 1 / 2　Demo.kt', '## 1 / 1　' + file).replace('## 2 / 2　strings.xml', '');
    writeArchive(again, 'claude', [
      {Question: '/kte Earthing', Answer: classAnswer('Earthing.kt', '旧讲解'), QuestionTicks: ticks(2026, 11, 30, 9, 0)},
      {Question: '/kte Earthing', Answer: classAnswer('Earthing.kt', '新讲解'), QuestionTicks: ticks(2026, 11, 30, 15, 0)},
      {Question: '/kte Device', Answer: classAnswer('Device.kt', '设备页'), QuestionTicks: ticks(2026, 11, 30, 10, 0)},
      {Question: '/kte Earthing', Answer: classAnswer('Earthing.kt', '第二天'), QuestionTicks: ticks(2026, 12, 1, 9, 0)},
    ]);
    writeArchive(again, 'codex', [{Question: '$kte Earthing', Answer: classAnswer('Earthing.kt', 'Codex 讲解'), QuestionTicks: ticks(2026, 11, 30, 11, 0)}], {Source: 'Codex'});
    assert.deepEqual(createGrammar({root: again}).lessons().map(l => l.feature), ['第二天', '新讲解', 'Codex 讲解', '设备页']);

    // ---- Two computers: each publishes its own lessons, and each ends with both.
    const server = fakeServer();
    const a = computer('a'), b = computer('b');
    const grammarA = createGrammar({root: a, now: () => new Date(2026, 11, 2)}), grammarB = createGrammar({root: b, now: () => new Date(2026, 11, 2)});
    const syncA = createAiSync({codex: null, root: a, request: server.request, credentials, grammar: grammarA});
    const syncB = createAiSync({codex: null, root: b, request: server.request, credentials, grammar: grammarB});
    writeArchive(a, 'session-a', records.slice(0, 1));
    writeArchive(b, 'session-b', [{Question: '/kte', Answer: answer('接地检测页', ['可见性修饰符 `internal`']), QuestionTicks: ticks(2026, 12, 1, 14, 5)}]);
    assert.equal(grammarA.lessons().length, 1);

    // B publishes December first; A gets B's lesson with B's archive and book, and publishes November.
    await syncB.sync();
    const bookIds = [...server.store.keys()].filter(id => id === grammarId(key, 'grammar:2026-12:0'));
    assert.equal(bookIds.length, 1, 'B published December');
    // The AI sync leaves books alone: they are never written into the sessions folder.
    await syncA.sync();
    const sessionsA = fs.readdirSync(path.join(a, 'sessions')).sort();
    assert.deepEqual(sessionsA, ['session-a.json.gz', 'session-b.json.gz']);
    assert.deepEqual(grammarA.lessons().map(l => l.feature), ['接地检测页', '网络配置页']);
    // A's November book is on the server now; B picks it up.
    await syncB.sync();
    assert.deepEqual(grammarB.lessons().map(l => l.feature), ['接地检测页', '网络配置页']);
    // Nothing new: nothing written again.
    const revs = JSON.stringify([...server.store.entries()].map(([id, row]) => [id, row.rev]));
    await syncA.sync(); await syncB.sync();
    assert.equal(JSON.stringify([...server.store.entries()].map(([id, row]) => [id, row.rev])), revs, 'unchanged books are not written again');

    // A computer that lost an archive still keeps (and publishes) the lesson it learnt.
    fs.unlinkSync(path.join(a, 'sessions', 'session-a.json.gz'));
    const grammarA2 = createGrammar({root: a, now: () => new Date(2026, 11, 2)});
    assert.deepEqual(grammarA2.lessons().map(l => l.feature), ['接地检测页', '网络配置页']);

    // A book another computer is still writing (its second part not there yet) is neither merged nor overwritten.
    const novemberId = grammarId(key, 'grammar:2026-11:0'), november = server.store.get(novemberId);
    const half = pack({format: 'grammar-1', month: '2026-11', part: 0, parts: 2, hash: 'f'.repeat(64), digest: 'x', size: 10}, Buffer.from('half'));
    server.store.set(novemberId, {rev: november.rev + 1, envelope: JSON.stringify(seal(key, vault, novemberId, half))});
    const c = computer('c'), grammarC = createGrammar({root: c, now: () => new Date(2026, 11, 2)});
    const syncC = createAiSync({codex: null, root: c, request: server.request, credentials, grammar: grammarC});
    writeArchive(c, 'session-c', [{Question: '/kte', Answer: answer('充电记录', ['拖尾 lambda']), QuestionTicks: ticks(2026, 11, 3, 10, 0)}]);
    await syncC.sync();
    assert.equal(server.store.get(novemberId).rev, november.rev + 1, 'a half-written book is not overwritten');
    // Once it is whole, C merges it and publishes November with its own lesson added.
    server.store.set(novemberId, {rev: november.rev + 2, envelope: november.envelope});
    await syncC.sync();
    assert.ok(server.store.get(novemberId).rev > november.rev + 2, 'C published the merged November book');
    assert.deepEqual(grammarC.lessons().map(l => l.feature).sort(), ['充电记录', '接地检测页', '网络配置页'].sort());

    // ---- The phone: the same books read with Web Crypto, its key usable but not readable.
    const web = await import('file:///' + path.join(__dirname, '..', 'client', 'web', 'grammar.js').replace(/\\/g, '/'));
    const phoneKey = await crypto.webcrypto.subtle.importKey('raw', key, {name: 'AES-GCM'}, false, ['encrypt', 'decrypt']);
    assert.equal(await web.grammarId(phoneKey, 'grammar:2026-11:0'), novemberId, 'the phone works out the same ids');
    let token = null;
    const api = async url => {
      if (!token) token = (await server.request('POST', '/v1/login', {})).data.token;
      const res = await server.request('GET', url, null, token);
      if (res.status !== 200) throw Object.assign(Error(res.data.error || 'failed'), {status: res.status});
      return res.data;
    };
    const books = await web.fetchBooks({api, key: phoneKey, vault, now: new Date(2026, 11, 2)});
    assert.deepEqual(Object.keys(books).sort(), ['2026-11', '2026-12']);
    const {lessons, broken} = await web.readBooks({key: phoneKey, vault, books});
    assert.equal(broken, 0);
    assert.deepEqual(lessons.map(l => l.feature).sort(), ['充电记录', '接地检测页', '网络配置页'].sort());
    // Unchanged books are kept as they are, not downloaded again.
    let fetched = 0;
    const counting = async url => { if (url.includes('id=')) fetched++; return api(url); };
    await web.fetchBooks({api: counting, key: phoneKey, vault, kept: books, now: new Date(2026, 11, 2)});
    assert.equal(fetched, 0, 'unchanged books are not fetched again');
    // Another vault's key opens nothing.
    const otherKey = await crypto.webcrypto.subtle.importKey('raw', crypto.randomBytes(32), {name: 'AES-GCM'}, false, ['encrypt', 'decrypt']);
    assert.equal((await web.readBooks({key: otherKey, vault, books})).broken, 2);
    // The list: one entry per day, class and tool (Claude or Codex), newest first; an entry's lessons in time order.
    assert.deepEqual(web.groupEntries(lessons).map(e => [e.day, e.source, e.name]),
      [['2026-12-01', 'Claude', 'Demo.kt、strings.xml'], ['2026-11-30', 'Claude', 'Demo.kt、strings.xml'], ['2026-11-03', 'Claude', 'Demo.kt、strings.xml']]);
    const made = (day, time, files, source, names, feature = '') =>
      ({day, time, at: new Date(day + 'T' + time).getTime(), files, source, feature, project: 'evchargo', text: '', syntax: names.map((name, i) => ({n: i + 1, name}))});
    const list = [
      made('2026-11-30', '09:17', 'Earthing.kt', 'Claude', ['枚举类', '尾随逗号']),
      made('2026-11-30', '11:10', 'Earthing.kt', 'Codex', ['枚举类']),
      made('2026-11-30', '15:20', 'Earthing.kt', 'Claude', ['枚举类', '伴生对象'], '接地检测页'),
      made('2026-11-30', '10:00', 'Device.kt', 'Claude', ['可见性修饰符 internal']),
      made('2026-11-29', '20:41', '', 'Claude', ['拖尾 lambda'], '设备列表'),
    ];
    const entries = web.groupEntries(list);
    assert.deepEqual(entries.map(e => [e.day, e.source, e.name, e.lessons.map(l => l.time).join(',')]), [
      ['2026-11-30', 'Claude', 'Earthing.kt', '09:17,15:20'], ['2026-11-30', 'Codex', 'Earthing.kt', '11:10'],
      ['2026-11-30', 'Claude', 'Device.kt', '10:00'], ['2026-11-29', 'Claude', '设备列表', '20:41']]);
    assert.equal(web.entryLine(entries[0]), '09:17、15:20 · 2 篇 · 3 个语法');
    assert.equal(web.entryLine(entries[1]), '11:10 · 1 个语法');
    assert.deepEqual([web.entryNote(entries[0]), web.entryNote(entries[2]), web.entryNote(entries[3])], ['接地检测页', 'evchargo', 'evchargo']);
    assert.ok(web.entrySummary(entries[0]).endsWith('30日  星期一 · 2 篇 · 3 个语法'));
    assert.deepEqual(web.groupEntries(list, 'codex').map(e => e.source), ['Codex'], 'the tool can be searched for');
    assert.deepEqual(web.groupEntries(list, 'internal').map(e => e.name), ['Device.kt']);
    assert.deepEqual([web.sourceName({source: 'Codex'}), web.sourceName({source: 'Claude'}), web.sourceName({})], ['Codex', 'Claude', 'Claude']);
    assert.equal(web.dayName('2026-11-30', new Date(2026, 10, 30)), '11月30日  星期一');
    assert.equal(web.dayName('2025-11-30', new Date(2026, 10, 30)), '2025年11月30日  星期日');
    // The AI records' own blob ids never collide with a book's.
    assert.notEqual(blobId(key, 'grammar:2026-11', 0), novemberId);
    console.log('grammar test passed');
  } finally {
    fs.rmSync(temp, {recursive: true, force: true});
  }
})().catch(e => { console.error(e); process.exitCode = 1; });
