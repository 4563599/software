'use strict';
// The phone's screen, live, with mouse and keyboard as fingers and keys.

const KEYS = { Enter: 66, NumpadEnter: 66, Backspace: 67, Delete: 112, Tab: 61, Escape: 4, ArrowUp: 19, ArrowDown: 20, ArrowLeft: 21, ArrowRight: 22, Home: 122, End: 123, PageUp: 92, PageDown: 93 };

addPage(0, 'screen', '投屏操控', 0xEC15, '用鼠标点按、拖动，滚轮翻页，键盘打字', (root, page) => {
  const canvas = h('canvas', { tabIndex: 0, ariaLabel: '手机画面' });
  const note = h('div.note', {}, '正在连接画面…');
  const stage = h('div.stage', {}, canvas, note);
  const brush = canvas.getContext('2d', { alpha: false, desynchronized: true });
  let display = null;
  let video = null;
  let decoder = null;
  let picture = 0;

  const say = text => { note.textContent = text; note.hidden = !text; };

  // ---- Picture

  function paint(frame) {
    // The phone keeps its proportions inside the video and centres them.
    const [width, height] = display;
    const ratio = height / width;
    let wide = video[0], high = Math.trunc(wide * ratio);
    if (high > video[1]) { high = video[1]; wide = Math.trunc(high / ratio); }
    if (canvas.width !== wide || canvas.height !== high) { canvas.width = wide; canvas.height = high; fit(); }
    brush.drawImage(frame, Math.trunc((video[0] - wide) / 2), Math.trunc((video[1] - high) / 2), wide, high, 0, 0, wide, high);
    frame.close();
    if (!note.hidden) say('');
  }

  function fit() {
    const scale = Math.min(stage.clientWidth / canvas.width, stage.clientHeight / canvas.height);
    canvas.style.width = `${Math.floor(canvas.width * scale)}px`;
    canvas.style.height = `${Math.floor(canvas.height * scale)}px`;
  }
  const watcher = new ResizeObserver(fit);
  watcher.observe(stage);

  function configure(info) {
    if (info.error) { say(info.error); return; }
    if (!info.codec) return;
    ({ display, video } = info);
    if (decoder && decoder.state !== 'closed') decoder.close();
    decoder = new VideoDecoder({ output: paint, error: () => { decoder = null; } });
    // The processor decodes without the delay graphics cards add, and a phone's screen is small enough for it.
    decoder.configure({ codec: info.codec, optimizeForLatency: true, hardwareAcceleration: 'prefer-software' });
  }

  async function watch() {
    while (!page.signal.aborted) {
      const again = new AbortController();
      try { await watchOnce(again); return; }
      catch (error) { if (page.signal.aborted || !again.signal.aborted) throw error; }
    }
  }
  async function watchOnce(again) {
    let rest = new Uint8Array(0);
    await follow('screen', { serial: page.serial, limit: localStorage.getItem('sharp') || 1280 }, AbortSignal.any([page.signal, again.signal]), part => {
      const all = new Uint8Array(rest.length + part.length);
      all.set(rest); all.set(part, rest.length);
      let at = 0;
      while (all.length - at >= 5) {
        const length = new DataView(all.buffer, at + 1, 4).getUint32(0, true);
        if (all.length - at - 5 < length) break;
        const data = all.subarray(at + 5, at + 5 + length);
        const kind = all[at];
        at += 5 + length;
        if (kind === 0) configure(JSON.parse(new TextDecoder().decode(data)));
        else if (decoder && decoder.state === 'configured') {
          // Each picture builds on the one before, so none can be left out: far behind, the picture starts anew.
          if (decoder.decodeQueueSize > 90) { again.abort(); return; }
          try { decoder.decode(new EncodedVideoChunk({ type: kind === 1 ? 'key' : 'delta', timestamp: picture++ * 1000, data })); } catch { }
        }
      }
      rest = all.slice(at);
    });
  }

  // ---- Fingers and keys, gathered for a moment and sent in order

  let waiting = [];
  let sending = false;
  async function send(act) {
    const last = waiting[waiting.length - 1];
    if (act[0] === 'move' && last && last[0] === 'move') waiting.pop();
    // Letters typed quickly go together.
    if (act[0] === 'text' && last && last[0] === 'text') last[1] += act[1];
    else waiting.push(act);
    if (sending) return;
    sending = true;
    while (waiting.length) {
      const acts = waiting;
      waiting = [];
      try { await page.call('input', { acts }); }
      catch (error) { if (error.name === 'AbortError') return; toast(error.message, true); }
    }
    sending = false;
  }
  page.news(value => { if (value.input && value.serial === page.serial) toast(value.input, true); });

  const place = event => {
    const box = canvas.getBoundingClientRect();
    const inside = (at, size) => Math.min(size - 1, Math.max(0, Math.round(at * size)));
    return [inside((event.clientX - box.left) / box.width, display[0]), inside((event.clientY - box.top) / box.height, display[1])];
  };
  // A press is told once it is clear what it is: a quick flick goes as one pull with its own speed, since Android
  // makes nothing of the few points that would arrive; held longer, the finger goes along with the mouse.
  let press = null;
  function hold() {
    clearTimeout(press.timer);
    press.told = true;
    if (!press.moved) { send(['down', ...press.from]); return; }
    // Lists do not count the first move, it only tells them that this is a pull: so a small one goes ahead.
    const far = Math.hypot(press.at[0] - press.from[0], press.at[1] - press.from[1]);
    const part = Math.min(1, Math.max(...display) / 60 / far);
    send(['pull', ...press.from, ...press.from.map((from, axis) => Math.round(from + (press.at[axis] - from) * part))]);
    send(['move', ...press.at]);
  }
  canvas.addEventListener('pointerdown', event => {
    if (!display) return;
    canvas.focus();
    if (event.button === 2) { send(['key', 4]); return; }
    if (event.button !== 0 || press) return;
    canvas.setPointerCapture(event.pointerId);
    const from = place(event);
    press = { from, at: from, since: event.timeStamp, moved: false, told: false, timer: setTimeout(hold, 220) };
  });
  canvas.addEventListener('pointermove', event => {
    if (!press) return;
    press.at = place(event);
    press.moved ||= Math.hypot(press.at[0] - press.from[0], press.at[1] - press.from[1]) > Math.max(...display) / 100;
    if (press.told && press.moved) send(['move', ...press.at]);
  });
  for (const name of ['pointerup', 'pointercancel']) canvas.addEventListener(name, event => {
    if (!press) return;
    clearTimeout(press.timer);
    const at = press.moved ? place(event) : press.from;
    if (press.told) send(['up', ...at]);
    else if (press.moved) send(['swipe', ...press.from, ...at, Math.max(40, Math.round(event.timeStamp - press.since))]);
    else { send(['down', ...at]); send(['up', ...at]); }
    press = null;
  });
  canvas.addEventListener('contextmenu', event => event.preventDefault());
  let turned = 0;
  canvas.addEventListener('wheel', event => {
    event.preventDefault();
    if (!display) return;
    // A turn of the wheel becomes one short pull; a fast one does not queue up pulls.
    turned += event.deltaY;
    if (Math.abs(turned) < 60 || (sending && waiting.length > 1)) return;
    const [x, y] = place(event);
    const way = Math.max(-1, Math.min(1, turned / 240)) * display[1] / 3;
    turned = 0;
    const to = Math.min(display[1] - 1, Math.max(0, Math.round(y - way)));
    send(['swipe', x, y, x, to, 120]);
  }, { passive: false });
  canvas.addEventListener('keydown', event => {
    if (event.isComposing || event.keyCode === 229) return;
    if ((event.ctrlKey || event.metaKey) && !event.altKey) {
      if (event.key.toLowerCase() === 'v') {
        event.preventDefault();
        navigator.clipboard.readText().then(text => { if (text) paste(text); }, () => toast('没有读到剪贴板', true));
      }
      return;
    }
    if (KEYS[event.key]) { event.preventDefault(); send(['key', KEYS[event.key]]); }
    else if (event.key.length === 1 && !event.altKey) { event.preventDefault(); paste(event.key); }
  });
  function paste(text) {
    // The phone's command takes a line at a time, and only what a keyboard types.
    if (!/^[\x20-\x7e\r\n\t]*$/.test(text)) { toast('系统的输入命令只能打英文、数字和符号，中文请在手机上输入', true); return; }
    text.replace(/\t/g, ' ').split(/\r?\n/).forEach((line, at) => {
      if (at) send(['key', 66]);
      for (const part of line.match(/.{1,200}/g) || []) send(['text', part]);
    });
  }

  // ---- Buttons

  const key = (text, code, sign) => h('button.key', { type: 'button', title: text, ariaLabel: text, onclick: () => { send(['key', code]); canvas.focus(); } }, glyph(sign), h('span', {}, text));
  let since = 0;
  const record = button('录屏', () => attempt(async () => {
    if (since) { await page.call('stop-record'); record.disabled = true; record.lastChild.textContent = '正在保存…'; return; }
    await page.call('record');
    since = Date.now();
  }), '', 0xE7C8);
  const timer = setInterval(() => { if (since && !record.disabled) { record.lastChild.textContent = `停止 ${clock((Date.now() - since) / 1000)}`; record.classList.add('live'); } }, 300);
  page.news(value => {
    if (value.recorded === undefined || value.serial !== page.serial) return;
    since = 0;
    record.disabled = false;
    record.classList.remove('live');
    record.lastChild.textContent = '录屏';
    if (value.recorded) revealed('录屏已保存到“下载”文件夹', value.recorded);
    else toast(value.problem, true);
  });
  const shot = button('截图', () => attempt(async () => revealed('截图已保存到“下载”文件夹', (await page.call('save-shot')).path), shot), '', 0xE722);
  const sharp = h('select', { ariaLabel: '清晰度', onchange: () => { localStorage.setItem('sharp', sharp.value); draw(); } },
    [[960, '流畅'], [1280, '标准'], [1920, '清晰']].map(([value, text]) => h('option', { value }, text)));
  sharp.value = localStorage.getItem('sharp') || 1280;

  root.append(stage, h('aside', {},
    h('div.keys', {}, key('返回', 4, 0xE72B), key('主页', 3, 0xE80F), key('最近任务', 187, 0xE7C4), key('电源', 26, 0xE7E8), key('音量加', 24, 0xE995), key('音量减', 25, 0xE993),
      key('亮屏', 224, 0xE706), h('button.key', { type: 'button', title: '通知栏', onclick: () => send(['notifications']) }, glyph(0xE7E7), h('span', {}, '通知栏'))),
    h('div.stack', {}, shot, record, h('label.line', {}, h('span', {}, '清晰度'), sharp)),
    h('ul.tips', {}, h('li', {}, '右键 = 返回'), h('li', {}, 'Ctrl+V 把电脑上复制的英文打进手机'), h('li', {}, '录屏每次最长 3 分钟，到时自动保存'))));
  page.signal.addEventListener('abort', () => { clearInterval(timer); watcher.disconnect(); if (decoder && decoder.state !== 'closed') decoder.close(); });
  if (!window.VideoDecoder) { say('这个浏览器不能解码画面，请更新 Microsoft Edge'); return null; }
  return watch();
});
