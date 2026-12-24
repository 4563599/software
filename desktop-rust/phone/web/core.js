'use strict';
// What every page uses: requests, elements, messages, and switching between pages and phones.

// The key comes in the address when the window opens; kept for a reload, taken out of the address.
if (location.hash.length > 20) {
  sessionStorage.setItem('key', location.hash.slice(1));
  history.replaceState(null, '', '/');
}
const KEY = sessionStorage.getItem('key') || '';
// The same tab got a new address: the program was started again.
addEventListener('hashchange', () => { if (location.hash.length > 20) location.reload(); });

const $ = (selector, root = document) => root.querySelector(selector);

/** h('button.main', {onclick, title}, 'text', child…) */
function h(kind, props, ...children) {
  const [tag, ...classes] = kind.split('.');
  const element = document.createElement(tag || 'div');
  if (classes.length) element.className = classes.join(' ');
  for (const [name, value] of Object.entries(props || {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith('on')) element.addEventListener(name.slice(2), value);
    else if (name in element && name !== 'list') element[name] = value;
    else element.setAttribute(name, value === true ? '' : value);
  }
  element.append(...children.flat().filter(child => child !== null && child !== undefined && child !== false));
  return element;
}
const glyph = (code, props) => h('span.glyph', { ariaHidden: 'true', ...props }, String.fromCharCode(code));
const button = (text, onclick, kind = '', code = 0) =>
  h('button' + kind, { type: 'button', onclick }, code ? glyph(code) : null, text);

class Problem extends Error {}

async function request(path, options = {}) {
  let response;
  try {
    response = await fetch(path, { ...options, headers: { 'X-Key': KEY } });
  } catch (error) {
    if (error.name === 'AbortError') throw error;
    throw new Problem('手机助手的后台已经退出，请从开发工具里重新打开');
  }
  if (!response.ok) {
    let text = '';
    try { text = (await response.json()).error; } catch { }
    throw new Problem(text || '操作没有成功');
  }
  return response;
}

const call = async (name, fields = {}, signal) =>
  (await request('/api/' + name, { method: 'POST', body: JSON.stringify(fields), signal })).json();
const address = (name, fields) => `/api/${name}?${new URLSearchParams(fields)}`;

/** Reads an answer that keeps coming; `take` gets each piece of bytes. */
async function follow(name, fields, signal, take) {
  const reader = (await request(address(name, fields), { signal })).body.getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    take(value);
  }
}

// ---- Words

const pad = number => String(number).padStart(2, '0');
function bytes(count) {
  if (count === null || count === undefined) return '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let unit = 0;
  while (count >= 1024 && unit < 4) { count /= 1024; unit++; }
  return `${count.toFixed(unit && count < 100 ? 1 : 0)} ${units[unit]}`;
}
function moment(seconds) {
  if (!seconds) return '';
  const time = new Date(seconds * 1000);
  return `${time.getFullYear()}-${pad(time.getMonth() + 1)}-${pad(time.getDate())} ${pad(time.getHours())}:${pad(time.getMinutes())}`;
}
const clock = seconds => `${pad(Math.floor(seconds / 60))}:${pad(Math.floor(seconds % 60))}`;

// ---- Messages

function toast(text, problem = false, action = null) {
  const box = h('div.toast' + (problem ? '.problem' : ''), {}, h('span', {}, text));
  if (action) box.append(button(action.text, () => { action.run(); box.remove(); }, '.link'));
  box.append(h('button.glyph.close', { type: 'button', ariaLabel: '关闭', onclick: () => box.remove() }, '\uE711'));
  const all = $('#toasts');
  // The same message again replaces the first.
  for (const old of all.children) if ($('span', old).textContent === text) old.remove();
  all.append(box);
  while (all.children.length > 4) all.firstChild.remove();
  if (!problem) setTimeout(() => box.remove(), action ? 9000 : 3500);
  else setTimeout(() => box.remove(), 12000);
}
const revealed = (text, path) => toast(text, false, { text: '打开所在位置', run: () => attempt(() => call('reveal', { path })) });

/** Runs something for a click; the button waits, a failure is said. */
async function attempt(work, control = null) {
  if (control) control.disabled = true;
  try { return await work(); }
  catch (error) { if (error.name !== 'AbortError') toast(error.message, true); }
  finally { if (control) control.disabled = false; }
  return undefined;
}

/** A question in the middle of the window. Answers null when it was closed. */
function ask({ title, text = '', fields = [], yes = '确定', danger = false }) {
  return new Promise(resolve => {
    const inputs = fields.map(field => h('input', { type: 'text', value: field.value || '', placeholder: field.hint || '', name: field.name, spellcheck: false, autocomplete: 'off' }));
    const form = h('form', { method: 'dialog' },
      h('h2', {}, title), text && h('p', {}, text),
      fields.map((field, at) => h('label.field', {}, h('span', {}, field.label), inputs[at])),
      h('div.row.end', {}, button('取消', () => dialog.close()), h('button' + (danger ? '.danger' : '.main'), { type: 'submit', value: 'yes' }, yes)));
    const dialog = h('dialog', {}, form);
    dialog.addEventListener('close', () => {
      resolve(dialog.returnValue === 'yes' ? Object.fromEntries(inputs.map(input => [input.name, input.value.trim()])) : null);
      dialog.remove();
    });
    document.body.append(dialog);
    dialog.showModal();
    if (inputs[0]) inputs[0].select();
    else if (danger) $('button', dialog).focus();
  });
}

function empty(text, code = 0xE946) {
  return h('div.empty', {}, glyph(code), h('p', {}, text));
}

async function copy(text, said = '已复制') {
  try { await navigator.clipboard.writeText(text); toast(said); }
  catch { toast('没有复制成功，请再点一次', true); }
}

// ---- Pages

const groups = [['手机', []], ['调试', []], ['连接', []]];
const pages = {};
/** open(root, page) draws a page. `page.signal` ends with it, `page.call` asks about its phone. */
function addPage(group, name, title, code, hint, open, needsPhone = true) {
  pages[name] = { name, title, code, hint, open, needsPhone };
  groups[group][1].push(name);
}

const state = { page: '', devices: [], serial: localStorage.getItem('serial') || '', known: false, seen: null, leave: null };
const listeners = new Set();
const current = () => state.devices.find(device => device.serial === state.serial);
const nameOf = device => device.model || device.serial;

function drawNav() {
  $('#nav').replaceChildren(...groups.flatMap(([title, names]) => [
    h('h2', {}, title),
    ...names.map(name => h('button' + (name === state.page ? '.on' : ''), { type: 'button', ariaCurrent: name === state.page ? 'page' : null, onclick: () => show(name) }, glyph(pages[name].code), pages[name].title)),
  ]));
}

function show(name) {
  if (!pages[name]) name = 'info';
  state.page = name;
  localStorage.setItem('page', name);
  drawNav();
  draw();
}

function draw() {
  if (state.leave) state.leave.abort();
  const leave = state.leave = new AbortController();
  const page = pages[state.page];
  const root = h('div.body.' + page.name);
  $('#title').textContent = page.title;
  $('#hint').textContent = page.hint;
  $('#page').replaceChildren(root);
  const device = current();
  if (page.needsPhone && (!device || device.state !== 'device')) {
    const text = !state.known ? '正在找手机…'
      : !device && state.seen ? `“${state.seen}”断开了，接好以后会自动继续。要换一台手机，请在右上角选`
      : !device ? '没有连接手机。插上数据线并打开 USB 调试，或者到“无线连接”里连接'
        : device.state === 'unauthorized' ? '请在手机上点“允许 USB 调试”'
          : device.state === 'offline' ? '手机处于离线状态，请重新插一下数据线' : `手机还没有准备好（${device.state}）`;
    root.append(empty(text, 0xE8EA));
    return;
  }
  const serial = state.serial;
  const context = {
    serial, device, signal: leave.signal, root,
    call: (what, fields = {}) => call(what, { serial, ...fields }, leave.signal),
    news(listener) { listeners.add(listener); leave.signal.addEventListener('abort', () => listeners.delete(listener)); },
    /** Again and again, but never two at once, and not while the window is minimized. */
    async every(seconds, work) {
      while (!leave.signal.aborted) {
        if (!document.hidden) {
          try { await work(); }
          catch (error) { if (error.name === 'AbortError') return; throw error; }
        }
        await new Promise(done => setTimeout(done, seconds * 1000));
      }
    },
  };
  Promise.resolve(page.open(root, context)).catch(error => {
    if (error.name === 'AbortError' || leave.signal.aborted) return;
    const said = empty(error.message, 0xE783);
    said.append(button('重试', draw, '.main'));
    root.replaceChildren(said);
  });
}

function drawDevices() {
  const list = $('#devices');
  const label = device => {
    const what = device.state === 'unauthorized' ? '（等待允许调试）' : device.state !== 'device' ? '（离线）' : device.wireless ? '（无线）' : device.emulator ? '（模拟器）' : '';
    return nameOf(device) + what;
  };
  list.replaceChildren(...(state.devices.length ? state.devices.map(device => h('option', { value: device.serial, title: device.serial }, label(device))) : [h('option', { value: '' }, state.known ? '没有连接手机' : '正在找手机…')]));
  if (state.seen && !current()) list.append(h('option', { value: state.serial }, `${state.seen}（已断开）`));
  list.disabled = state.devices.length === 0;
  list.value = state.serial;
}

function choose(serial, keep = true) {
  state.serial = serial;
  state.seen = current() ? nameOf(current()) : null;
  if (keep) localStorage.setItem('serial', serial);
  drawDevices();
  draw();
}

function devicesChanged(devices, problem) {
  const before = JSON.stringify(current());
  const first = !state.known;
  state.devices = devices;
  state.known = true;
  // A phone in use stays chosen while it is away: what is meant for it must not reach another one.
  if (!current() && !state.seen) {
    const ready = devices.find(device => device.state === 'device') || devices[0];
    if (ready) state.serial = ready.serial;
  }
  if (current()) state.seen = nameOf(current());
  drawDevices();
  if (problem) toast(problem, true);
  if (first || JSON.stringify(current()) !== before) draw();
}

async function news() {
  let rest = '';
  const text = new TextDecoder();
  const take = part => {
    rest += text.decode(part, { stream: true });
    const lines = rest.split('\n');
    rest = lines.pop();
    for (const line of lines) {
      const value = JSON.parse(line);
      if (value.devices) devicesChanged(value.devices, value.problem);
      if (value.show) {
        if (value.show.serial) { state.serial = value.show.serial; state.seen = null; if (state.known) devicesChanged(state.devices); }
        if (value.show.page || !state.page) show(value.show.page || localStorage.getItem('page') || 'info');
      }
      for (const listener of listeners) listener(value);
    }
  };
  for (let failed = 0; failed < 3;) {
    const began = Date.now();
    try { await follow('events', {}, undefined, take); } catch { }
    failed = Date.now() - began > 5000 ? 0 : failed + 1;
    await new Promise(done => setTimeout(done, 600));
  }
  if (state.leave) state.leave.abort();
  $('#page').replaceChildren(empty('手机助手的后台已经退出，请关掉这个窗口，从开发工具里重新打开', 0xE783));
}

$('#devices').addEventListener('change', event => choose(event.target.value));
addEventListener('DOMContentLoaded', () => {
  // After a reload no page is asked for; the last one comes back.
  setTimeout(() => { if (!state.page) show(localStorage.getItem('page') || 'info'); }, 400);
  news();
});
// A file dropped beside a place for files would replace the page.
for (const name of ['dragover', 'drop']) addEventListener(name, event => event.preventDefault());
