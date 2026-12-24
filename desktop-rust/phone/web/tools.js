'use strict';
// The phone at a glance, the layout of a screen, web pages in apps, ports, wireless connections, emulators.

const SWITCHES = [['awake', '充电时不息屏', '插着数据线时屏幕一直亮着'], ['touches', '显示点按位置', '手指点到的地方出现圆点，录屏时有用'], ['bounds', '显示布局边界', '画出每个控件的边框和间距'], ['dark', '深色模式', '看应用的深色界面'], ['still', '关闭动画', '界面切换不播放动画，测试更快']];

addPage(0, 'info', '概览', 0xE946, '手机信息和常用开关', async (root, page) => {
  root.append(empty('正在读取…', 0xE895));
  const draw_ = async () => {
    const info = await page.call('info');
    const hours = Math.floor(info.uptime / 3600);
    const share = (used, all) => { const bar = h('i'); bar.style.width = `${all ? used / all * 100 : 0}%`; return h('div.meter', {}, bar); };
    const [memory, disk] = [[info.memory - info.free, info.memory], [info.disk - info.diskFree, info.disk]];
    const facts = [['型号', [info.brand, info.model, info.code && `（${info.code}）`].filter(Boolean).join(' ')], ['系统', `Android ${info.android}（API ${info.sdk}）${info.skin ? `，MIUI ${info.skin}` : ''}`], ['版本号', info.build], ['安全补丁', info.patch], ['处理器', `${info.chip || ''}，${info.cores} 核`], ['架构', info.abi], ['屏幕', `${info.size}，${info.density} dpi`], ['Wi-Fi 地址', info.address || '没有连 Wi-Fi'], ['序列号', page.serial], ['已开机', hours >= 24 ? `${Math.floor(hours / 24)} 天 ${hours % 24} 小时` : `${hours} 小时 ${Math.floor(info.uptime % 3600 / 60)} 分钟`]];
    const restart = (text, mode, note) => button(text, () => attempt(async () => {
      if (await ask({ title: `${text}？`, text: note, yes: '重启', danger: true })) toast((await page.call('restart', { mode })).message);
    }), '', 0xE777);
    root.replaceChildren(
      h('div.cards.three', {},
        h('section.card', {}, h('h2', {}, '电池'), h('div.value', {}, h('strong', {}, `${info.battery}%`), h('span.muted', {}, `${(info.temperature / 10).toFixed(1)} °C${info.charging ? '，充电中' : ''}`)), share(info.battery, 100)),
        h('section.card', {}, h('h2', {}, '内存'), h('div.value', {}, h('strong', {}, bytes(memory[0] * 1024)), h('span.muted', {}, `已用，共 ${bytes(memory[1] * 1024)}`)), share(...memory)),
        h('section.card', {}, h('h2', {}, '存储'), h('div.value', {}, h('strong', {}, bytes(disk[0] * 1024)), h('span.muted', {}, `已用，剩 ${bytes(info.diskFree * 1024)}`)), share(...disk))),
      h('div.cards.two', {},
        h('section.card', {}, h('h2', {}, info.title || '手机'), h('dl', {}, facts.filter(([, value]) => value).flatMap(([label, value]) => [h('dt', {}, label), h('dd', { title: '点一下复制', onclick: () => copy(value) }, value)]))),
        h('section.card', {}, h('h2', {}, '开关'), SWITCHES.map(([name, title, hint]) => {
          const box = h('input', { type: 'checkbox', checked: info.switches[name], onchange: () => attempt(async () => {
            const on = box.checked;
            try { await page.call('switch', { name, on }); } catch (error) { box.checked = !on; throw error; }
          }, box) });
          return h('label.switch', {}, h('span', {}, h('b', {}, title), h('small', {}, hint)), box, h('i'));
        }), h('h2', {}, '重启'), h('div.actions', {}, restart('重启手机', '', '没有保存的内容会丢失。'), restart('进入 Recovery', 'recovery', '进入恢复模式，在那里可以再选择重启回系统。'), restart('进入 Bootloader', 'bootloader', '进入刷机模式，长按电源键可以重启回系统。')))),
      h('div.row.end', {}, button('刷新', () => attempt(draw_), '', 0xE72C)));
  };
  await draw_();
});

addPage(1, 'layout', '布局', 0xE7B5, '看界面上每个控件的 id、文字、大小和层级', async (root, page) => {
  const image = h('img', { alt: '手机界面' });
  const marks = h('div.marks');
  const stage = h('div.stage.layout', {}, h('div.sheet', {}, image, marks));
  const tree = h('div.tree', { tabIndex: 0 });
  const about = h('div.about');
  const status = h('span.muted.grow');
  const search = h('input', { type: 'search', placeholder: '搜索 id、文字、类名，回车找下一个', ariaLabel: '搜索', spellcheck: false });
  const again = button('重新读取', () => attempt(load, again), '.main', 0xE72C);
  root.append(h('div.bar', {}, again, search, status), h('div.split.three', {}, stage, tree, about));
  let nodes = [];
  let chosen = null;
  let density = 1;
  let address_ = '';
  page.signal.addEventListener('abort', () => { URL.revokeObjectURL(address_); watcher.disconnect(); });

  function fit() {
    const sheet = $('.sheet', stage);
    if (!image.naturalWidth) return;
    const scale = Math.min((stage.clientWidth - 2) / image.naturalWidth, (stage.clientHeight - 2) / image.naturalHeight);
    sheet.style.width = `${image.naturalWidth * scale}px`;
    sheet.style.height = `${image.naturalHeight * scale}px`;
  }
  const watcher = new ResizeObserver(fit);
  watcher.observe(stage);

  function frame(node, name) {
    const [left, top, right, bottom] = node.box;
    const mark = h('i.' + name);
    Object.assign(mark.style, { left: `${left / image.naturalWidth * 100}%`, top: `${top / image.naturalHeight * 100}%`, width: `${(right - left) / image.naturalWidth * 100}%`, height: `${(bottom - top) / image.naturalHeight * 100}%` });
    return mark;
  }
  const short = name => name.split('.').pop();
  const id = node => node.id.split('/').pop();

  function choose(node, scroll = true) {
    chosen = node;
    marks.replaceChildren(frame(node, 'chosen'));
    for (const old of tree.querySelectorAll('.on')) old.classList.remove('on');
    for (let up = node.parent; up; up = up.parent) up.row.parentElement.open = true;
    node.row.classList.add('on');
    if (scroll) node.row.scrollIntoView({ block: 'nearest' });
    const [left, top, right, bottom] = node.box;
    const dp = value => `${+(value / density).toFixed(1)}`;
    const states = [['clickable', '可点击'], ['long-clickable', '可长按'], ['scrollable', '可滚动'], ['checkable', '可勾选'], ['checked', '已勾选'], ['selected', '已选中'], ['focused', '有焦点'], ['password', '密码框']].filter(([key]) => node.all[key] === 'true').map(([, text]) => text);
    if (node.all.enabled === 'false') states.push('不可用');
    const facts = [['类名', node.all.class], ['id', node.id], ['文字', node.text], ['描述', node.all['content-desc']], ['大小', `${right - left} × ${bottom - top} px，${dp(right - left)} × ${dp(bottom - top)} dp`], ['位置', `左 ${left}，上 ${top}，右 ${right}，下 ${bottom} px`], ['状态', states.join('、')], ['包名', node.all.package]];
    about.replaceChildren(h('h2', {}, short(node.all.class)), h('dl', {}, facts.filter(([, value]) => value).flatMap(([label, value]) => [h('dt', {}, label), h('dd', { title: '点一下复制', onclick: () => copy(value) }, value)])));
  }

  // The smallest element under the mouse; of equal ones the inner.
  function under(event) {
    const size = image.getBoundingClientRect();
    const x = (event.clientX - size.left) / size.width * image.naturalWidth;
    const y = (event.clientY - size.top) / size.height * image.naturalHeight;
    let best = null;
    for (const node of nodes) {
      const [left, top, right, bottom] = node.box;
      const area = (right - left) * (bottom - top);
      if (x >= left && x < right && y >= top && y < bottom && area > 0 && (!best || area <= best.area)) best = { node, area };
    }
    return best && best.node;
  }
  stage.addEventListener('pointermove', event => { const node = under(event); marks.replaceChildren(...(chosen ? [frame(chosen, 'chosen')] : []), ...(node && node !== chosen ? [frame(node, 'over')] : [])); });
  stage.addEventListener('pointerleave', () => marks.replaceChildren(...(chosen ? [frame(chosen, 'chosen')] : [])));
  stage.addEventListener('click', event => { const node = under(event); if (node) choose(node); });

  function branch(element, parent, depth) {
    const all = Object.fromEntries([...element.attributes].map(({ name, value }) => [name, value]));
    const node = { all, id: all['resource-id'] || '', text: all.text || '', box: (all.bounds || '').match(/-?\d+/g)?.map(Number) || [0, 0, 0, 0], parent };
    nodes.push(node);
    const children = [...element.children].map(child => branch(child, node, depth + 1));
    node.row = h(children.length ? 'summary' : 'div.leaf', { onclick: event => { if (event.offsetX > 16 || !children.length) { event.preventDefault(); choose(node, false); } } },
      h('b', {}, short(all.class || '')), node.id && h('span.id', {}, id(node)), (node.text || all['content-desc']) && h('span.words', {}, (node.text || all['content-desc']).slice(0, 40)));
    return children.length ? h('details', { open: true }, node.row, children) : node.row;
  }

  async function load() {
    status.textContent = '正在读取，要一两秒…';
    const [found, info] = [await page.call('layout'), await page.call('info')];
    const picture = await (await request(address('shot', { serial: page.serial }), { signal: page.signal })).blob();
    URL.revokeObjectURL(address_);
    address_ = URL.createObjectURL(picture);
    image.src = address_;
    await image.decode();
    density = (parseInt(info.density, 10) || 160) / 160;
    nodes = [];
    chosen = null;
    marks.replaceChildren();
    const xml = new DOMParser().parseFromString(found.xml, 'text/xml');
    tree.replaceChildren(...[...xml.documentElement.children].map(child => branch(child, null, 0)));
    about.replaceChildren(empty('点画面或列表里的控件看详细信息', 0xE8B0));
    status.textContent = `${found.activity || ''}　${nodes.length} 个控件`;
    fit();
  }
  search.addEventListener('keydown', event => {
    if (event.key !== 'Enter') return;
    const word = search.value.trim().toLowerCase();
    if (!word) return;
    const from = nodes.indexOf(chosen) + 1;
    const found = [...nodes.slice(from), ...nodes.slice(0, from)].find(node => [node.id, node.text, node.all['content-desc'], node.all.class].some(text => text && text.toLowerCase().includes(word)));
    if (found) choose(found); else toast('没有找到');
  });
  about.append(empty('正在读取界面…', 0xE895));
  await load();
});

addPage(1, 'web', '网页调试', 0xE774, '用电脑上的开发者工具调试应用里的网页和手机浏览器', async (root, page) => {
  const list = h('div.stack');
  root.append(h('div.bar', {}, h('span.muted.grow', {}, '应用里的网页要在代码里打开 WebView.setWebContentsDebuggingEnabled(true) 才会出现在这里'), button('刷新', () => attempt(load), '', 0xE72C)), list);
  async function load() {
    const { views } = await page.call('webviews');
    list.replaceChildren(...views.map(view => h('section.card', {}, h('h2', {}, view.app || view.socket), h('p.muted', {}, view.browser || ''),
      view.error && h('p.bad', {}, view.error),
      view.pages.map(web => {
        const open = button('调试', () => attempt(async () => { await page.call('inspect', { socket: view.socket, id: web.id }); toast('调试窗口正在打开'); }, open), '.main');
        return h('div.item', {}, h('span.names', {}, h('strong', {}, web.title || '（没有标题）'), h('small', { title: web.url }, web.url)), button('复制网址', () => copy(web.url)), open);
      }), !view.pages.length && !view.error && h('p.muted', {}, '没有打开的网页'))));
    if (!views.length) list.append(empty('没有可以调试的网页。先在手机上打开带网页的界面，再点刷新', 0xE774));
  }
  await load();
});

addPage(1, 'ports', '端口转发', 0xE8AB, '让手机和电脑互相访问对方的端口', async (root, page) => {
  const list = h('div.stack');
  const from = h('input', { type: 'text', placeholder: '8080', spellcheck: false, ariaLabel: '从' });
  const to = h('input', { type: 'text', placeholder: '8080', spellcheck: false, ariaLabel: '到' });
  const way = h('select', { ariaLabel: '方向' }, h('option', { value: 'back' }, '手机访问电脑（reverse）'), h('option', { value: '' }, '电脑访问手机（forward）'));
  const labels = [h('span'), h('span')];
  const say = () => { labels[0].textContent = way.value ? '手机端口' : '电脑端口'; labels[1].textContent = way.value ? '电脑端口' : '手机端口'; };
  way.addEventListener('change', say);
  say();
  const add = button('添加', () => attempt(async () => {
    const start = from.value.trim(), end = to.value.trim() || start;
    toast((await page.call('forward', { from: start, to: end, reverse: !!way.value })).message);
    from.value = to.value = '';
    await load();
  }, add), '.main', 0xE710);
  root.append(h('section.card', {}, h('div.bar', {}, way, h('label.line', {}, labels[0], from), glyph(0xE72A), h('label.line', {}, labels[1], to), add),
    h('p.muted', {}, '例：电脑上的服务开在 8080，选“手机访问电脑”，两边都填 8080，手机里访问 http://127.0.0.1:8080 就是电脑上的服务。数据线拔掉或手机重启后要重新添加。')), list);
  const plain = text => text.replace(/^tcp:/, '');
  async function load() {
    const { forwards } = await page.call('forwards');
    list.replaceChildren(...forwards.map(row => h('section.card.item', {}, h('span.names', {}, h('strong', {}, `${row.reverse ? '手机' : '电脑'} ${plain(row.from)} → ${row.reverse ? '电脑' : '手机'} ${plain(row.to)}`), h('small', {}, row.reverse ? 'reverse' : 'forward')),
      button('删除', () => attempt(async () => { await page.call('forward', { from: row.from, reverse: row.reverse, remove: true }); await load(); }), '', 0xE74D))));
    if (!forwards.length) list.append(empty('还没有转发', 0xE8AB));
  }
  await load();
});

addPage(2, 'wireless', '无线连接', 0xE701, '不插数据线连接手机', async (root, page) => {
  const list = h('section.card');
  const near = h('div');
  const device = current();
  const address_ = h('input', { type: 'text', placeholder: '192.168.1.5:5555', spellcheck: false, ariaLabel: '地址' });
  address_.value = localStorage.getItem('address') || '';
  const pair = h('input', { type: 'text', placeholder: '192.168.1.5:37123', spellcheck: false, ariaLabel: '配对地址' });
  const code = h('input.code', { type: 'text', placeholder: '6 位配对码', maxLength: 6, inputMode: 'numeric', ariaLabel: '配对码' });
  const join = button('连接', () => attempt(async () => {
    const where = address_.value.trim().replace(/^([^:]+)$/, '$1:5555');
    toast((await page.call('connect', { address: where })).message);
    localStorage.setItem('address', where);
  }, join), '.main');
  const match = button('配对', () => attempt(async () => { toast((await page.call('pair', { address: pair.value, code: code.value })).message); await look(); }, match), '.main');
  const cable = button('改成无线', () => attempt(async () => toast((await page.call('wireless')).message), cable), '.main');
  const usable = device && device.state === 'device' && !device.wireless && !device.emulator;
  const restart = button('重启 adb', () => attempt(async () => {
    if (await ask({ title: '重启 adb？', text: '所有手机会断开几秒再自动连上，Android Studio 正在进行的安装和调试会中断。', yes: '重启', danger: true })) toast((await call('restart-adb')).message);
  }, restart), '', 0xE777);
  root.append(
    h('div.cards.two', {},
      h('section.card', {}, h('h2', {}, '手机现在插着数据线'), h('p.muted', {}, '点一下就行，之后可以拔掉数据线。手机重启后要再来一次。'), h('div.bar', {}, h('span.grow', {}, usable ? device.model || device.serial : '没有用数据线连接的手机'), cable)),
      h('section.card', {}, h('h2', {}, '连接以前连过的手机'), h('p.muted', {}, '手机和电脑要在同一个 Wi-Fi。'), h('div.bar', {}, address_, join)),
      h('section.card', {}, h('h2', {}, '第一次用无线（Android 11 以上）'), h('p.muted', {}, '手机“开发者选项” → “无线调试” → “使用配对码配对设备”，把弹出的地址和配对码填进来；配对成功后，再用“无线调试”页面上的地址连接。'), h('div.bar', {}, pair, code, match), near),
      list),
    h('div.row.end', {}, restart));
  cable.disabled = !usable;
  const drawList = () => {
    list.replaceChildren(h('h2', {}, '已连接的设备'), ...state.devices.map(device => h('div.item', {}, h('span.names', {}, h('strong', {}, device.model || device.serial), h('small', {}, `${device.serial}　${device.state === 'device' ? device.emulator ? '模拟器' : device.wireless ? '无线' : '数据线' : '不可用'}`)),
      device.wireless && button('断开', () => attempt(async () => toast((await call('disconnect', { address: device.serial })).message))))));
    if (!state.devices.length) list.append(h('p.muted', {}, '还没有'));
  };
  drawList();
  page.news(value => { if (value.devices) drawList(); });
  const look = async () => {
    const { nearby } = await call('nearby', {}, page.signal).catch(error => { if (error.name === 'AbortError') throw error; return { nearby: [] }; });
    near.replaceChildren(...nearby.map(phone => button(`${phone.pairing ? '正在等配对' : '可以连接'}：${phone.address}`, () => { (phone.pairing ? pair : address_).value = phone.address; (phone.pairing ? code : join).focus(); }, '.chip')));
  };
  await page.every(3, look);
}, false);

addPage(2, 'emulators', '模拟器', 0xE977, '启动、关闭 Android Studio 里建好的模拟器', async (root, page) => {
  const list = h('div.stack');
  root.append(h('div.bar', {}, h('span.muted.grow', {}, '新建模拟器请在 Android Studio 的 Device Manager 里操作'), button('刷新', () => attempt(load), '', 0xE72C)), list);
  let drawn = '';
  async function load() {
    const { emulators, program } = await call('emulators', {}, page.signal);
    if (JSON.stringify(emulators) === drawn) return;
    drawn = JSON.stringify(emulators);
    const start = (text, name, mode, code, kind = '') => {
      const control = button(text, () => attempt(async () => {
        if (mode === 'wipe' && !await ask({ title: `清空“${name}”再启动？`, text: '模拟器里安装的应用和所有数据都会删除，不能恢复。', yes: '清空并启动', danger: true })) return;
        toast((await call('start-emulator', { name, mode })).message);
      }, control), kind, code);
      control.disabled = !program;
      return control;
    };
    list.replaceChildren(...emulators.map(row => {
      const facts = [row.width && `${row.width} × ${row.height}`, row.abi, row.memory && `内存 ${/^\d+$/.test(row.memory) ? row.memory + ' MB' : row.memory}`, (row.image || '').match(/android-[\w.]+/)?.[0]].filter(Boolean).join('　');
      return h('section.card.item', {}, h('span.names', {}, h('strong', {}, row.title || row.name), h('small', {}, facts)),
        row.serial ? [h('em.yes', {}, `运行中（${row.serial}）`), button('关闭', () => attempt(async () => toast((await call('stop-emulator', { serial: row.serial })).message)), '', 0xE71A)]
          : [start('启动', row.name, '', 0xE768, '.main'), start('冷启动', row.name, 'cold', 0xE7E8), start('清空数据再启动', row.name, 'wipe', 0xE74D)]);
    }));
    if (!emulators.length) list.append(empty(program ? '还没有模拟器，请先在 Android Studio 的 Device Manager 里新建' : '电脑上没有安装 Android 模拟器', 0xE977));
  }
  page.news(value => { if (value.devices) load().catch(() => {}); });
  await page.every(4, load);
}, false);

// The overview first, whatever file its page is in.
groups[0][1].sort((a, b) => (b === 'info') - (a === 'info'));
