'use strict';
// The phone's log as it is written, and a command line on the phone.

const LEVELS = ['V', 'D', 'I', 'W', 'E', 'F'];
// 12-24 10:01:02.003  1234  1250 I Tag  : text
const LINE = /^(\d\d-\d\d \d\d:\d\d:\d\d\.\d{3})\s+(\d+)\s+(\d+) ([VDIWEFS]) (.*?)\s*: ?(.*)$/;

addPage(1, 'log', '日志', 0xE8FD, '手机上所有应用的 logcat，边写边看', async (root, page) => {
  const KEEP = 30000;
  const SHOW = 1500;
  const level = h('select', { ariaLabel: '级别' }, [['V', '全部级别'], ['D', '调试以上'], ['I', '信息以上'], ['W', '警告以上'], ['E', '只看错误']].map(([value, text]) => h('option', { value }, text)));
  const search = h('input', { type: 'search', placeholder: '搜索标签或内容，空格隔开表示都要有', ariaLabel: '搜索', spellcheck: false });
  const app = h('input', { type: 'text', placeholder: '应用包名，空着看全部', ariaLabel: '应用包名', spellcheck: false });
  const buffer = h('select', { ariaLabel: '来源', onchange: () => { sessionStorage.setItem('log-buffer', buffer.value); draw_(); } }, h('option', { value: '' }, '应用日志'), h('option', { value: 'crash' }, '只看崩溃'), h('option', { value: 'all' }, '全部来源'));
  buffer.value = sessionStorage.getItem('log-buffer') || '';
  const list = h('div.lines', { tabIndex: 0 });
  const status = h('span.muted');
  const draw_ = () => draw();
  let paused = false;
  let lines = [];
  let fresh = [];
  let gone = 0;
  let pids = null;
  let stick = true;
  const pause = button('暂停', () => { paused = !paused; pause.lastChild.textContent = paused ? '继续' : '暂停'; pause.firstChild.textContent = paused ? '\uE768' : '\uE769'; if (!paused) redraw(); }, '', 0xE769);
  const shown = () => lines.filter(fits);
  root.append(h('div.bar', {}, level, search, app, button('当前应用', () => attempt(async () => { const now = await page.call('load'); app.value = now.app; await filter(); }), '', 0xE8EA), buffer),
    h('div.bar', {}, pause, button('清空', () => attempt(async () => { await page.call('clear-log'); lines = []; fresh = []; gone = 0; redraw(); }), '', 0xE75C),
      button('复制显示的', () => copy(shown().map(line => line.raw).join('\n')), '', 0xE8C8),
      button('保存到电脑', () => {
        const link = h('a', { href: URL.createObjectURL(new Blob([shown().map(line => line.raw).join('\r\n')], { type: 'text/plain' })), download: `手机日志-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, '')}.txt` });
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 60000);
      }, '', 0xE74E), h('span.grow'), status), list);

  let words = [];
  function fits(line) {
    if (LEVELS.indexOf(line.level) < LEVELS.indexOf(level.value)) return false;
    if (pids && !pids.has(line.pid)) return false;
    if (words.length) { const text = line.raw.toLowerCase(); return words.every(word => text.includes(word)); }
    return true;
  }
  function row(line) {
    return line.tag === undefined ? h('div.line.plain', {}, line.raw)
      : h('div.line.' + line.level, {}, h('time', {}, line.time.slice(6)), h('b', {}, line.level), h('span.tag', { title: `${line.tag}　进程 ${line.pid}　线程 ${line.thread}` }, line.tag), h('span.text', {}, line.text));
  }
  function trim() { while (list.childElementCount > SHOW) list.firstChild.remove(); }
  function follow_() { if (stick) list.scrollTop = list.scrollHeight; }
  function redraw() {
    fresh = [];
    const fitting = shown();
    list.replaceChildren(...fitting.slice(-SHOW).map(row));
    say(fitting.length);
    follow_();
  }
  let fitted = 0;
  function say(count) { fitted = count; status.textContent = `${count} 条${count > SHOW ? `，显示最后 ${SHOW} 条` : ''}${gone ? '，更早的已丢弃' : ''}`; }
  async function filter() {
    words = search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const name = app.value.trim();
    pids = name ? new Set((await page.call('pids', { app: name })).pids) : null;
    redraw();
  }
  let later = 0;
  search.addEventListener('input', () => { clearTimeout(later); later = setTimeout(() => attempt(filter), 200); });
  level.addEventListener('change', redraw);
  app.addEventListener('change', () => attempt(filter));
  list.addEventListener('scroll', () => { stick = list.scrollHeight - list.scrollTop - list.clientHeight < 40; });
  // An app that was started again has another process; what the ended one wrote stays in sight.
  page.every(3, async () => {
    if (!pids) return;
    const before = pids.size;
    try { for (const pid of (await page.call('pids', { app: app.value.trim() })).pids) pids.add(pid); } catch (error) { if (error.name === 'AbortError') throw error; }
    if (pids.size !== before) redraw();
  });
  const ticker = setInterval(() => {
    if (paused || !fresh.length || document.hidden) return;
    const some = fresh.filter(fits);
    fresh = [];
    if (!some.length) return;
    list.append(...some.slice(-SHOW).map(row));
    if (stick) trim();
    else while (list.childElementCount > SHOW * 4) list.firstChild.remove();
    say(fitted + some.length);
    follow_();
  }, 200);
  page.signal.addEventListener('abort', () => { clearInterval(ticker); clearTimeout(later); });

  const text = new TextDecoder();
  let rest = '';
  await follow('log', { serial: page.serial, buffer: buffer.value }, page.signal, part => {
    rest += text.decode(part, { stream: true });
    const some = rest.split('\n');
    rest = some.pop();
    for (const raw of some) {
      if (!raw || raw.startsWith('--------- beginning of')) continue;
      const found = LINE.exec(raw);
      const line = found ? { raw, time: found[1], pid: +found[2], thread: +found[3], level: found[4], tag: found[5], text: found[6] } : { raw, level: 'V', pid: 0 };
      lines.push(line);
      fresh.push(line);
    }
    if (lines.length > KEEP * 1.1) { gone += lines.length - KEEP; lines = lines.slice(-KEEP); }
    if (fresh.length > KEEP) fresh = fresh.slice(-KEEP);
  });
  toast('日志中断了，点“日志”重新开始', true);
});

const QUICK = [['当前界面', 'dumpsys window | grep mCurrentFocus'], ['应用列表', 'pm list packages -3'], ['存储空间', 'df -h /data'], ['网络地址', 'ip addr show wlan0'], ['占用最高', 'top -b -n 1 -m 10'], ['属性', 'getprop | grep version']];

addPage(1, 'shell', '命令行', 0xE756, '在手机上运行命令，相当于 adb shell', async (root, page) => {
  const out = h('pre.terminal', { tabIndex: 0 });
  const input = h('input', { type: 'text', placeholder: '输入命令，回车运行；↑ ↓ 找以前的命令', ariaLabel: '命令', spellcheck: false, autocomplete: 'off' });
  let id = 0;
  const type = data => attempt(() => page.call('type', { id, data }));
  const run = text => type(text + '\n');
  root.append(h('div.places', {}, QUICK.map(([name, command]) => button(name, () => { run(command); input.focus(); }, '.chip'))), out,
    h('div.bar', {}, input, button('停止 Ctrl+C', () => type('\x03'), '', 0xE71A), button('清屏', () => { rows = ['']; column = 0; dirty = true; }, '', 0xE75C), button('复制全部', () => copy(rows.join('\n')), '', 0xE8C8)));
  let history = JSON.parse(localStorage.getItem('commands') || '[]');
  let at = history.length;
  input.addEventListener('keydown', event => {
    if (event.isComposing) return;
    if (event.key === 'Enter') {
      const text = input.value;
      run(text);
      if (text.trim()) { history = [...history.filter(old => old !== text), text].slice(-100); localStorage.setItem('commands', JSON.stringify(history)); }
      at = history.length;
      input.value = '';
    } else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
      event.preventDefault();
      at = Math.max(0, Math.min(history.length, at + (event.key === 'ArrowUp' ? -1 : 1)));
      input.value = history[at] || '';
    } else if (event.key === 'c' && event.ctrlKey && input.selectionStart === input.selectionEnd) type('\x03');
  });

  // Enough of a terminal for commands that print: lines, returns to the start of a line, steps back.
  let rows = [''];
  let column = 0;
  let dirty = false;
  function put(text) {
    text = text.replace(/\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07|\x1b[=>()][0-9A-B]?/g, '');
    for (const part of text.split(/([\n\r\b\x07])/)) {
      if (part === '\n') { rows.push(''); column = 0; }
      else if (part === '\r') column = 0;
      else if (part === '\b') column = Math.max(0, column - 1);
      else if (part && part !== '\x07') {
        const line = rows[rows.length - 1];
        rows[rows.length - 1] = line.slice(0, column).padEnd(column) + part + line.slice(column + part.length);
        column += part.length;
      }
    }
    if (rows.length > 6000) rows = rows.slice(-5000);
    dirty = true;
  }
  const ticker = setInterval(() => {
    if (!dirty) return;
    dirty = false;
    const stick = out.scrollHeight - out.scrollTop - out.clientHeight < 40;
    out.textContent = rows.join('\n');
    if (stick) out.scrollTop = out.scrollHeight;
  }, 60);
  const size = () => { if (id) page.call('type', { id, rows: Math.max(10, Math.floor(out.clientHeight / 18)), columns: Math.max(40, Math.floor((out.clientWidth - 28) / 7.2)) }).catch(() => {}); };
  const watcher = new ResizeObserver(() => size());
  page.signal.addEventListener('abort', () => { clearInterval(ticker); watcher.disconnect(); });
  const text = new TextDecoder();
  let head = '';
  await follow('shell', { serial: page.serial }, page.signal, part => {
    const some = text.decode(part, { stream: true });
    if (id) { put(some); return; }
    head += some;
    const end = head.indexOf('\n');
    if (end < 0) return;
    id = JSON.parse(head.slice(0, end)).id;
    put(head.slice(end + 1));
    watcher.observe(out);
    input.focus();
  });
  put('\n[已断开]\n');
  root.append(h('div.row.center', {}, button('重新连接', draw, '.main')));
});
