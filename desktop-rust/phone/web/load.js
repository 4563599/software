'use strict';
// Processes, and how busy the phone is.

addPage(1, 'processes', '进程', 0xE9D9, 'CPU 占用以一个核心为 100%，点列名排序', async (root, page) => {
  const search = h('input', { type: 'search', placeholder: '搜索进程名', ariaLabel: '搜索', spellcheck: false });
  const only = h('input', { type: 'checkbox', checked: true });
  const count = h('span.muted');
  const list = h('div.table.processes');
  root.append(h('div.bar', {}, search, h('label.check', {}, only, '只看应用'), h('span.grow'), count), list);
  let rows = [];
  let before = null;
  let order = 'cpu';
  const columns = [['name', '进程'], ['pid', 'PID'], ['cpu', 'CPU'], ['memory', '内存'], ['user', '用户']];

  function draw() {
    const word = search.value.trim().toLowerCase();
    const shown = rows.filter(row => (!only.checked || row.app) && (!word || row.name.toLowerCase().includes(word)))
      .sort((a, b) => typeof a[order] === 'string' ? a[order].localeCompare(b[order]) : order === 'pid' ? a.pid - b.pid : b[order] - a[order] || b.memory - a.memory);
    count.textContent = `${shown.length} 个，内存合计 ${bytes(shown.reduce((sum, row) => sum + row.memory, 0))}（共用部分重复计算）`;
    const top = list.scrollTop;
    list.replaceChildren(h('div.row.top', {}, columns.map(([key, text]) => h('button' + (key === order ? '.on' : ''), { type: 'button', onclick: () => { order = key; draw(); } }, text + (key === order ? ' ↓' : ''))), h('span')),
      ...shown.slice(0, 400).map(row => h('div.row', {}, h('span.name', { title: row.name }, row.name), h('span.number', {}, row.pid), h('span.number', {}, before ? `${row.cpu.toFixed(1)}%` : '…'), h('span.number', {}, bytes(row.memory)), h('span', {}, row.user),
        row.app ? h('button.link', { type: 'button', onclick: event => attempt(async () => {
          const id = row.name.split(':')[0];
          if (!await ask({ title: `结束“${id}”？`, text: '相当于在手机设置里点“强行停止”，没保存的内容会丢失。', yes: '结束', danger: true })) return;
          toast((await page.call('end-process', { name: row.name })).message);
        }, event.target) }, '结束') : h('span'))));
    list.scrollTop = top;
  }
  search.addEventListener('input', draw);
  only.addEventListener('change', draw);
  await page.every(2, async () => {
    const now = await page.call('processes');
    const old = new Map((before ? before.processes : []).map(row => [row.pid, row.ticks]));
    const total = before ? now.total - before.total : 0;
    rows = now.processes.map(row => ({ ...row, cpu: total > 0 && old.has(row.pid) ? Math.max(0, (row.ticks - old.get(row.pid)) / total * now.cores * 100) : 0 }));
    before = now;
    // A row under the mouse button must not move away.
    if (!list.matches(':active')) draw();
  });
});

/** One measure over the last two minutes: the value now, a line, and the value at the mouse. */
function trend(title, limit, words, least = 1) {
  const NS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('viewBox', '0 0 300 90');
  svg.setAttribute('preserveAspectRatio', 'none');
  const draw = (tag, name) => { const element = document.createElementNS(NS, tag); element.setAttribute('class', name); svg.append(element); return element; };
  const grids = [0, 45, 89].map(y => { const line = draw('line', 'grid'); for (const [key, value] of [['x1', 0], ['x2', 300], ['y1', y], ['y2', y]]) line.setAttribute(key, value); return line; });
  const area = draw('path', 'area');
  const path = draw('path', 'trend');
  const cross = draw('line', 'cross');
  cross.setAttribute('y1', 0); cross.setAttribute('y2', 90);
  const now = h('strong', {}, '–');
  const about = h('span.muted');
  const top = h('span.scale');
  const tip = h('div.tip', { hidden: true });
  const plot = h('div.plot', {}, svg, top, tip);
  const box = h('section.card', {}, h('h2', {}, title), h('div.value', {}, now, about), plot);
  const values = [];
  const SPAN = 120;
  let high = limit;
  const x = at => 300 - (values.length - 1 - at) / (SPAN - 1) * 300;
  const y = value => 89 - Math.min(1, value / high) * 88;
  plot.addEventListener('pointermove', event => {
    const size = plot.getBoundingClientRect();
    const at = Math.round(values.length - 1 - (1 - (event.clientX - size.left) / size.width) * (SPAN - 1));
    const value = values[at];
    tip.hidden = value === null || value === undefined;
    svg.classList.toggle('hover', !tip.hidden);
    if (tip.hidden) return;
    cross.setAttribute('x1', x(at)); cross.setAttribute('x2', x(at));
    tip.textContent = `${words(value)}　${values.length - 1 - at ? `${values.length - 1 - at} 秒前` : '现在'}`;
    const left = x(at) / 300 * size.width;
    tip.style.left = `${Math.min(size.width - tip.offsetWidth, Math.max(0, left - tip.offsetWidth / 2))}px`;
  });
  plot.addEventListener('pointerleave', () => { tip.hidden = true; svg.classList.remove('hover'); });
  return {
    box,
    add(value, text = '') {
      values.push(value);
      if (values.length > SPAN) values.shift();
      // The scale grows with what was seen and never cuts the line off.
      high = limit || Math.max(least, Math.max(...values.map(value => value || 0)) * 1.15);
      now.textContent = value === null ? '–' : words(value);
      about.textContent = text;
      top.textContent = words(high);
      let line = '';
      let pen = false;
      values.forEach((value, at) => { if (value === null) { pen = false; return; } line += `${pen ? 'L' : 'M'}${x(at).toFixed(1)} ${y(value).toFixed(1)}`; pen = true; });
      path.setAttribute('d', line);
      const first = values.findIndex(value => value !== null);
      area.setAttribute('d', line && !values.slice(first).includes(null) ? `${line}L300 89L${x(first).toFixed(1)} 89Z` : '');
    },
    /** For saving. */
    values,
  };
}

addPage(1, 'load', '性能', 0xE9D2, 'CPU、内存、帧率和电池，每秒更新一次', async (root, page) => {
  const app = h('input', { type: 'text', placeholder: '跟随手机上打开的应用', ariaLabel: '应用包名', spellcheck: false, value: sessionStorage.getItem('load-app') || '' });
  const watched = h('span.muted');
  const percent = value => `${value.toFixed(value < 10 ? 1 : 0)}%`;
  const cpu = trend('手机 CPU', 100, percent);
  const memory = trend('手机内存', 0, bytes);
  const own = trend('应用 CPU', 0, percent, 20);
  const ownMemory = trend('应用内存', 0, bytes);
  const frames = trend('应用帧率', 0, value => `${Math.round(value)} FPS`, 60);
  const cores = h('div.cores');
  const battery = h('section.card', {}, h('h2', {}, '各核心和电池'), cores, h('dl.facts'));
  const record = [];
  root.append(h('div.bar', {}, h('label.line', {}, h('span', {}, '应用'), app), watched, h('span.grow'),
    button('复制记录', () => { if (!record.length) { toast('还没有数据', true); return; } copy([['时间', '应用', '手机CPU%', '手机内存MB', '应用CPU%', '应用内存MB', '帧率', '电池温度'], ...record].map(row => row.join('\t')).join('\n'), `已复制 ${record.length} 秒的记录，可以粘贴到 Excel`); }, '', 0xE8C8)),
    h('div.cards', {}, cpu.box, memory.box, battery, own.box, ownMemory.box, frames.box),
    h('p.muted', {}, '应用 CPU 以一个核心为 100%。帧率是每秒画出的界面帧数，界面不动时本来就是 0；游戏和视频直接画到屏幕上，这里统计不到。'));
  app.addEventListener('change', () => { sessionStorage.setItem('load-app', app.value.trim()); before = null; });
  let before = null;
  await page.every(1, async () => {
    const now = await page.call('load', { app: app.value.trim() });
    const used = now.memory.total - now.memory.free;
    memory.box.querySelector('h2').textContent = `手机内存（共 ${bytes(now.memory.total * 1024)}）`;
    watched.textContent = now.app ? `正在看 ${now.app}${now.running ? '' : '（没有运行）'}` : '';
    memory.add(used * 1024, '已用');
    const share = at => { const all = now.cpu[at][1] - before.cpu[at][1]; return all > 0 ? (now.cpu[at][0] - before.cpu[at][0]) / all * 100 : 0; };
    const together = before && before.app === now.app && before.running && now.running;
    const seconds = before ? now.time - before.time : 0;
    const whole = before ? share(0) : null;
    const mine = together && seconds > 0 ? Math.max(0, (now.ticks - before.ticks) / (now.cpu[0][1] - before.cpu[0][1]) * (now.cpu.length - 1) * 100) : null;
    const drawn = together && seconds > 0 && now.frames !== null && before.frames !== null && now.frames >= before.frames ? (now.frames - before.frames) / seconds : null;
    if (before) cpu.add(whole);
    own.add(mine);
    ownMemory.add(now.running ? now.resident : null);
    frames.add(drawn, drawn && now.late >= before.late && now.frames > before.frames ? `卡顿 ${Math.round((now.late - before.late) / (now.frames - before.frames) * 100)}%` : '');
    if (before) cores.replaceChildren(...now.cpu.slice(1).map((_, at) => {
      const value = before.cpu[at + 1] ? share(at + 1) : 0;
      const bar = h('i'); bar.style.height = `${Math.max(2, value)}%`;
      const mhz = now.clock[at] > 1000 ? `，${(now.clock[at] / 1e6).toFixed(2)} GHz` : '';
      return h('span', { title: `核心 ${at}：${percent(value)}${mhz}` }, h('b', {}, bar), h('small', {}, at));
    }));
    const { level, temperature, voltage, charging } = now.battery;
    $('dl', battery).replaceChildren(h('dt', {}, '电量'), h('dd', {}, `${level}%${charging ? '，充电中' : ''}`), h('dt', {}, '电池温度'), h('dd', {}, `${(temperature / 10).toFixed(1)} °C`), h('dt', {}, '电压'), h('dd', {}, `${(voltage / 1000).toFixed(2)} V`));
    if (before) {
      const time = new Date();
      const round = value => value === null ? '' : value.toFixed(1);
      record.push([`${pad(time.getHours())}:${pad(time.getMinutes())}:${pad(time.getSeconds())}`, now.app, round(whole), Math.round(used / 1024), round(mine), now.running ? Math.round(now.resident / 1048576) : '', round(drawn), (temperature / 10).toFixed(1)]);
      if (record.length > 7200) record.shift();
    }
    before = now;
  });
});
