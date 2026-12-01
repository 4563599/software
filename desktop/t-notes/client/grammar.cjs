'use strict';
// 语法学习: the grammar lessons the kte skill ends its answers with (the "## 语法学习" section), shown day by day in
// the notes window and on the phone.
// Lessons are taken from the AI conversation archives (<records>\sessions, kept and synced by ai-records.ps1 and
// ai-sync.cjs), so every kte answer in Claude or Codex, on any computer, becomes a lesson without anything to do by hand.
// For the phone they are published as one book per month in the server's blob store, encrypted with the vault key like
// the archives. A book is merged with the server's copy before it is written, so a computer that has not seen some
// lessons yet never removes them.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const zlib = require('node:zlib');

const FORMAT = 'grammar-1';
// Raised when lessons are taken out differently; a lesson from a newer version replaces an older copy of it.
const VERSION = 2;
// Books are looked for from this month on (the phone does the same, see client\web\grammar.js).
const FIRST_MONTH = '2026-01';
const MAX_PARTS = 16;
const SLICE = 148000;
const MAX_ARCHIVE = 256 * 1024 * 1024;

const sha256 = bytes => crypto.createHash('sha256').update(bytes).digest('hex');
const pad = n => String(n).padStart(2, '0');

// A blob id the server cannot link to anything: the first block of AES-GCM's key stream for a nonce made from the label.
// That nonce encrypts nothing else, and the phone can work the id out with its key, which it may use but never read.
function grammarId(key, label) {
  const iv = crypto.createHash('sha256').update('tnotes-grammar-v1:' + label).digest().subarray(0, 12);
  const block = Buffer.from(crypto.createCipheriv('aes-256-gcm', key, iv).update(Buffer.alloc(16)));
  block[6] = (block[6] & 0x0f) | 0x40;
  block[8] = (block[8] & 0x3f) | 0x80;
  const hex = block.toString('hex');
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join('-');
}
const partLabel = (month, part) => 'grammar:' + month + ':' + part;

function monthsUntil(date) {
  const months = [], end = date.getFullYear() * 12 + date.getMonth() + 1;
  for (let at = 2026 * 12; at <= end; at++) {
    const month = Math.floor(at / 12) + '-' + pad(at % 12 + 1);
    if (month >= FIRST_MONTH) months.push(month);
  }
  return months;
}

// Archives keep .NET ticks of the local wall-clock time.
function wallClock(ticks) {
  const wall = new Date((ticks - 621355968000000000) / 10000);
  const y = wall.getUTCFullYear(), m = wall.getUTCMonth(), d = wall.getUTCDate(), h = wall.getUTCHours(), mi = wall.getUTCMinutes();
  return {day: y + '-' + pad(m + 1) + '-' + pad(d), time: pad(h) + ':' + pad(mi), at: new Date(y, m, d, h, mi, wall.getUTCSeconds()).getTime()};
}

// The lesson part of an answer: from the "## 语法学习" heading to the next "## " heading or the "---" before kte's
// summary, whichever comes first outside code blocks.
function grammarSection(text) {
  const lines = String(text || '').replace(/\r\n?/g, '\n').split('\n');
  const start = lines.findIndex(line => /^##\s+语法学习/.test(line));
  if (start < 0) return null;
  let end = lines.length, fence = '';
  for (let i = start + 1; i < lines.length; i++) {
    const mark = lines[i].match(/^\s*(`{3,}|~{3,})/);
    if (mark) { if (!fence) fence = mark[1][0]; else if (mark[1][0] === fence) fence = ''; continue; }
    if (fence) continue;
    if (/^##\s/.test(lines[i]) || /^\s*-{3,}\s*$/.test(lines[i])) { end = i; break; }
  }
  return lines.slice(start + 1, end).join('\n').trim();
}

// "#### 3. 伴生对象 `companion object` 与 `const val`（和 Java 不同）" -> {n: 3, name: '伴生对象 companion object 与 const val', kind: '和 Java 不同'}
function syntaxOf(section) {
  const items = [];
  for (const m of section.matchAll(/^####\s+(\d+)\.\s+(.+?)\s*$/gm)) {
    const kind = m[2].match(/[（(]([^（）()]+)[）)]\s*$/);
    const name = (kind ? m[2].slice(0, kind.index) : m[2]).replace(/`/g, '').replace(/\*\*/g, '').trim();
    if (name) items.push({n: Number(m[1]), name, kind: kind ? kind[1].trim() : ''});
  }
  return items;
}

// kte's first lines: "> **功能**：网络配置页" and "> **范围**：DeviceCaroActivity.kt、strings.xml 的未提交修改 · 共 2 个文件 …".
function field(texts, label) {
  const pattern = new RegExp('\\*\\*' + label + '\\*\\*\\s*[：:]\\s*(.+)');
  for (const text of texts) {
    const m = String(text || '').match(pattern);
    if (m) return m[1].replace(/`/g, '').replace(/\*\*/g, '').trim();
  }
  return '';
}

// The files an answer explains, from its file headings "## 1 / 2　DeviceCaroActivity.kt" (Claude and Codex both write
// them), else from the scope line. Headings inside code blocks do not count.
function filesOf(text, texts) {
  const names = new Set();
  let fence = '';
  for (const line of String(text || '').replace(/\r\n?/g, '\n').split('\n')) {
    const mark = line.match(/^\s*(`{3,}|~{3,})/);
    if (mark) { if (!fence) fence = mark[1][0]; else if (mark[1][0] === fence) fence = ''; continue; }
    if (fence) continue;
    const m = line.match(/^##\s+\d+\s*\/\s*\d+\s+(.+?)\s*$/);
    if (m) names.add(m[1].replace(/`/g, '').replace(/\*\*/g, '').trim());
  }
  names.delete('');
  if (names.size) return [...names].join('、').slice(0, 200);
  return field(texts, '范围').split(/\s+的未提交|\s*·/)[0].trim().slice(0, 200);
}

function skillOf(question) {
  const text = String(question || '');
  const slash = text.match(/^\/([a-z][\w:-]*)/i);
  if (slash) return slash[1];
  const dollar = text.match(/(?:^|\s)\$([a-z][\w-]*)/i);
  return dollar ? dollar[1] : 'kte';
}

function lessonsOf(archive) {
  const lessons = [];
  for (const record of archive.Records || []) {
    const texts = [record.Answer, ...[...(record.Process || [])].reverse()];
    const source = texts.find(text => /^##\s+语法学习/m.test(String(text || '')));
    if (!source) continue;
    const text = grammarSection(source);
    const syntax = text ? syntaxOf(text) : [];
    if (!syntax.length) continue;
    const ticks = record.AnswerTicks || record.QuestionTicks;
    if (!ticks) continue;
    lessons.push({
      id: sha256(archive.Session + ':' + ticks).slice(0, 24), v: VERSION, ...wallClock(ticks),
      skill: skillOf(record.Question), project: archive.Project || '', source: archive.Source || 'Claude', machine: archive.Machine || '',
      feature: field(texts, '功能').slice(0, 120),
      files: filesOf(source, texts),
      syntax, text,
    });
  }
  return lessons;
}

// The same class explained again on the same day by the same tool replaces the earlier lesson (the user asked for
// this, 2026-11-30); Claude and Codex keep one each. "Class" is what the list shows (client\web\grammar.js): the files
// the lesson explains, else its title.
const sourceOf = lesson => (/codex/i.test(lesson.source || '') ? 'Codex' : 'Claude');
const classOf = lesson => lesson.files || lesson.feature || (lesson.project ? lesson.project + ' 的修改' : '语法课');
function newestOnly(newestFirst) {
  const seen = new Set();
  return newestFirst.filter(lesson => {
    const key = lesson.day + '|' + sourceOf(lesson) + '|' + classOf(lesson);
    return !seen.has(key) && seen.add(key);
  });
}

// The kept copy of a lesson unless the other one comes from a newer way of taking lessons out.
const better = (kept, other) => !kept || (other.v || 0) > (kept.v || 0) ? other : kept;
const validLesson = lesson => lesson && typeof lesson.id === 'string' && /^[a-f0-9]{24}$/.test(lesson.id) &&
  /^\d{4}-\d\d-\d\d$/.test(lesson.day) && typeof lesson.text === 'string' && Array.isArray(lesson.syntax);

function createGrammar({root, now = () => new Date()}) {
  const sessionsDir = path.join(root, 'sessions'), storePath = path.join(root, 'grammar.json');
  const scanned = new Map();
  let store = null;

  function load() {
    if (store) return store;
    try { store = JSON.parse(fs.readFileSync(storePath, 'utf8')); } catch { store = null; }
    if (!store || store.version !== 1 || typeof store.lessons !== 'object') store = {version: 1, vault: null, lessons: {}, months: {}};
    return store;
  }
  function save() {
    const temp = storePath + '.' + process.pid + '.tmp';
    fs.writeFileSync(temp, JSON.stringify(store));
    fs.renameSync(temp, storePath);
  }

  // Archives are read again only when they changed; most hold no lesson and are skipped before parsing.
  function scan() {
    let names = [];
    try { names = fs.readdirSync(sessionsDir); } catch {}
    for (const name of names) {
      if (!name.endsWith('.json.gz')) continue;
      const file = path.join(sessionsDir, name);
      let info;
      try { info = fs.statSync(file); } catch { continue; }
      const known = scanned.get(name);
      if (known && known.size === info.size && known.mtime === info.mtimeMs) continue;
      let lessons = [];
      try {
        const json = zlib.gunzipSync(fs.readFileSync(file), {maxOutputLength: MAX_ARCHIVE}).toString('utf8');
        if (json.includes('语法学习')) lessons = lessonsOf(JSON.parse(json));
      } catch { continue; }
      scanned.set(name, {size: info.size, mtime: info.mtimeMs, lessons});
    }
  }

  // Lessons from this computer's archives and those learnt from the server, newest first, without the ones a later
  // lesson replaced. The books are written from this, so the phone shows the same.
  function lessons() {
    scan();
    const all = new Map();
    for (const lesson of Object.values(load().lessons)) if (validLesson(lesson)) all.set(lesson.id, lesson);
    for (const {lessons: found} of scanned.values()) for (const lesson of found) all.set(lesson.id, (all.get(lesson.id)?.v || 0) > lesson.v ? all.get(lesson.id) : lesson);
    return newestOnly([...all.values()].sort((a, b) => b.at - a.at || (a.id < b.id ? -1 : 1)));
  }

  // Every id a book may use, so the AI records sync leaves them alone.
  function ids(key) {
    const set = new Set();
    for (const month of monthsUntil(now())) for (let part = 0; part < MAX_PARTS; part++) set.add(grammarId(key, partLabel(month, part)));
    return set;
  }

  // remote: Map id -> {rev} from the blob listing; fetchBlob(id) -> {rev, envelope} or null; putBlob(id, plain) -> rev;
  // seal / unseal / pack / unpack as in ai-sync.cjs.
  async function sync({key, vault, remote, fetchBlob, putBlob, unseal, pack, unpack}) {
    load();
    if (store.vault !== vault) store = {version: 1, vault, lessons: {}, months: {}};
    const months = monthsUntil(now());
    const idOf = (month, part) => grammarId(key, partLabel(month, part));
    let downloaded = 0, uploaded = 0;
    const blocked = new Set();

    // 1. Books other computers wrote since this one last looked: their lessons join the kept ones.
    for (const month of months) {
      const first = remote.get(idOf(month, 0));
      const known = store.months[month] || {};
      if (!first || known.rev === first.rev) continue;
      const parts = [];
      let header = null;
      for (let part = 0; header === null || part < header.parts; part++) {
        const id = idOf(month, part), blob = await fetchBlob(id);
        if (!blob) break;
        let unpacked;
        try { unpacked = unpack(unseal(key, vault, id, blob.envelope)); } catch { break; }
        if (part === 0) {
          header = unpacked.header;
          if (header.format !== FORMAT || header.month !== month || !Number.isInteger(header.parts) || header.parts < 1 || header.parts > MAX_PARTS) { header = null; break; }
        } else if (unpacked.header.hash !== header.hash) break;
        parts.push(unpacked.slice);
      }
      if (!header || parts.length !== header.parts) { blocked.add(month); continue; }
      const bytes = Buffer.concat(parts);
      if (sha256(bytes) !== header.hash) { blocked.add(month); continue; }
      let list;
      try { list = JSON.parse(zlib.gunzipSync(bytes, {maxOutputLength: MAX_ARCHIVE}).toString('utf8')); } catch { blocked.add(month); continue; }
      for (const lesson of Array.isArray(list) ? list : []) if (validLesson(lesson) && lesson.day.slice(0, 7) === month) store.lessons[lesson.id] = better(store.lessons[lesson.id], lesson);
      store.months[month] = {...known, rev: first.rev, digest: header.digest, parts: header.parts};
      downloaded++;
    }

    // 2. Books whose lessons differ from what the server holds are written again, each part one blob.
    const byMonth = new Map();
    for (const lesson of lessons()) {
      const month = lesson.day.slice(0, 7);
      if (!byMonth.has(month)) byMonth.set(month, []);
      byMonth.get(month).push(lesson);
    }
    for (const [month, list] of byMonth) {
      if (blocked.has(month) || month < FIRST_MONTH) continue;
      list.sort((a, b) => (a.id < b.id ? -1 : 1));
      const json = JSON.stringify(list), digest = sha256(json);
      const known = store.months[month] || {};
      const first = remote.get(idOf(month, 0));
      if (known.digest === digest && first && first.rev === known.rev) continue;
      const bytes = zlib.gzipSync(json), hash = sha256(bytes);
      const slices = [];
      for (let at = 0; at === 0 || at < bytes.length; at += SLICE) slices.push(bytes.subarray(at, at + SLICE));
      if (slices.length > MAX_PARTS) continue;
      let rev0 = 0;
      for (let part = 0; part < slices.length; part++) {
        const rev = await putBlob(idOf(month, part), pack({format: FORMAT, month, part, parts: slices.length, hash, digest, size: bytes.length}, slices[part]));
        if (part === 0) rev0 = rev;
      }
      // Parts left from a longer earlier book are emptied so they stop taking space.
      for (let part = slices.length; part < (known.parts || 0); part++) await putBlob(idOf(month, part), pack({format: FORMAT, month, part, parts: 0}, Buffer.alloc(0)));
      store.months[month] = {rev: rev0, digest, parts: slices.length};
      for (const lesson of list) store.lessons[lesson.id] = lesson;
      uploaded++;
    }
    save();
    return {downloaded, uploaded};
  }

  return {lessons, ids, sync, root};
}

module.exports = {createGrammar, grammarId, grammarSection, syntaxOf, lessonsOf, monthsUntil, wallClock, FIRST_MONTH, MAX_PARTS, FORMAT};
