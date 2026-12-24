'use strict';
// The apps on the phone.

addPage(0, 'apps', '应用', 0xE71D, '打开、停止、卸载、导出安装包', async (root, page) => {
  const search = h('input', { type: 'search', placeholder: '搜索名称或包名', ariaLabel: '搜索', spellcheck: false });
  const kind = h('select', { ariaLabel: '范围' }, h('option', { value: 'own' }, '自己安装的'), h('option', { value: 'system' }, '系统自带的'), h('option', { value: 'off' }, '已停用的'), h('option', { value: '' }, '全部'));
  const count = h('span.muted');
  const list = h('div.list');
  const side = h('aside.detail', {}, empty('点左边的应用看详细信息', 0xE71D));
  root.append(h('div.bar', {}, search, kind, count, h('span.grow'), button('刷新', () => attempt(load), '', 0xE72C)), h('div.split', {}, list, side));

  const looks = new Map();
  let apps = [];
  let chosen = '';

  // Names and icons are read from the APKs, so only for what is in sight, three at a time.
  const wanted = [];
  let busy = 0;
  const sight = new IntersectionObserver(entries => {
    for (const entry of entries) {
      const at = wanted.indexOf(entry.target);
      if (entry.isIntersecting && at < 0) wanted.push(entry.target);
      if (!entry.isIntersecting && at >= 0) wanted.splice(at, 1);
    }
    next();
  }, { root: list, rootMargin: '200px' });
  page.signal.addEventListener('abort', () => { sight.disconnect(); wanted.length = 0; for (const look of looks.values()) if (look.picture) URL.revokeObjectURL(look.picture); });

  async function look(app) {
    if (!looks.has(app.id)) {
      const found = await page.call('app-look', { id: app.id, path: app.path, code: app.code || '' }).catch(error => { if (error.name === 'AbortError') throw error; return {}; });
      if (found.icon) found.picture = URL.createObjectURL(new Blob([found.icon], { type: 'image/svg+xml' }));
      looks.set(app.id, found);
    }
    return looks.get(app.id);
  }
  function next() {
    while (busy < 3 && wanted.length) {
      const row = wanted.shift();
      if (row.looked) continue;
      row.looked = true;
      sight.unobserve(row);
      busy++;
      look(row.app).then(found => dress(row, found), () => { row.looked = false; }).finally(() => { busy--; next(); });
    }
  }
  function dress(row, found) {
    const icon = $('.icon', row);
    if (found.picture) icon.replaceChildren(h('img', { src: found.picture, alt: '', width: 36, height: 36 }));
    if (found.name) {
      $('strong', row).textContent = found.name;
      if (!found.picture) icon.textContent = [...found.name][0];
    }
  }
  const icon = app => h('span.icon', {}, (app.id.split('.').pop()[0] || '?').toUpperCase());

  function draw() {
    const word = search.value.trim().toLowerCase();
    const shown = apps.filter(app => (kind.value === 'own' ? !app.system : kind.value === 'system' ? app.system : kind.value === 'off' ? app.disabled : true)
      && (!word || app.id.toLowerCase().includes(word) || (looks.get(app.id)?.name || '').toLowerCase().includes(word)));
    count.textContent = `${shown.length} 个`;
    sight.disconnect();
    wanted.length = 0;
    list.replaceChildren(...shown.map(app => {
      const row = h('button.app' + (app.id === chosen ? '.on' : ''), { type: 'button', onclick: () => attempt(() => open(app)) }, icon(app),
        h('span.names', {}, h('strong', {}, app.id.split('.').pop()), h('small', {}, app.id)),
        app.disabled && h('em', {}, '已停用'), h('span.size', {}, bytes(app.size)));
      row.app = app;
      if (looks.has(app.id)) dress(row, looks.get(app.id));
      else sight.observe(row);
      return row;
    }));
    if (!shown.length) list.append(empty(word ? '没有找到，换个词试试' : '这里没有应用'));
  }

  async function open(app) {
    chosen = app.id;
    for (const row of list.children) row.classList.toggle('on', row.app === app);
    side.replaceChildren(empty('正在读取…', 0xE895));
    const [info, found] = await Promise.all([page.call('app-info', { id: app.id }), look(app)]).catch(error => { side.replaceChildren(empty(error.message, 0xE783)); throw error; });
    if (chosen !== app.id) return;
    const act = (text, action, code, question = null) => {
      const control = button(text, () => attempt(async () => {
        if (question && !await ask({ title: `${text}“${name}”？`, text: question, yes: text, danger: true })) return;
        toast((await page.call('app-action', { id: app.id, action })).message);
        if (question || action === 'enable') { await load(); const still = apps.find(other => other.id === app.id); if (still) await open(still); else { chosen = ''; side.replaceChildren(empty('点左边的应用看详细信息', 0xE71D)); } }
      }, control), question && action === 'uninstall' ? '.danger' : '', code);
      return control;
    };
    const name = found.name || app.id;
    const save = button('导出安装包', () => attempt(async () => {
      const saved = await page.call('app-export', { id: app.id });
      revealed(saved.count > 1 ? `安装包分成 ${saved.count} 个文件，已保存到“下载”里的文件夹` : '安装包已保存到“下载”文件夹', saved.path);
    }, save), '', 0xE896);
    const facts = [['包名', app.id], ['版本', [info.version, info.code && `(${info.code})`].filter(Boolean).join(' ')], ['系统要求', `最低 API ${info.min || '?'}，目标 API ${info.target || '?'}`],
      ['安装时间', info.installed], ['更新时间', info.updated], ['来源', info.installer], ['占用', app.size ? `${bytes(app.size)}（系统每天统计一次）` : ''], ['架构', info.abi], ['安装位置', info.folder], ['数据目录', info.data]];
    side.replaceChildren(
      h('div.head', {}, found.picture ? h('img', { src: found.picture, alt: '', width: 52, height: 52 }) : h('span.icon.big', {}, [...name][0]),
        h('div', {}, h('h2', {}, name), h('div.tags', {}, h('span', {}, app.system ? '系统应用' : '自己安装'), info.debug && h('span.blue', {}, 'debug 包'), app.disabled && h('span', {}, '已停用')))),
      h('div.actions', {}, act('打开', 'open', 0xE768), act('强行停止', 'stop', 0xE71A), save, act('手机上的设置', 'settings', 0xE713),
        info.debug && button('私有目录', () => { sessionStorage.setItem('path', `/data/data/${app.id}`); show('files'); }, '', 0xF12B),
        app.disabled ? act('启用', 'enable', 0xE73E) : act('停用', 'disable', 0xF140, '停用后桌面上看不到它，也不能运行，随时可以在这里重新启用。'),
        act('清除数据', 'clear', 0xE75C, '登录状态、设置和它保存的文件都会清空，不能恢复。'),
        act('卸载', 'uninstall', 0xE74D, app.system ? '这是系统自带的应用，卸载后某些功能可能不能用。' : '应用和它的数据都会删除，不能恢复。')),
      h('dl', {}, facts.filter(([, value]) => value).flatMap(([label, value]) => [h('dt', {}, label), h('dd', { title: '点一下复制', onclick: () => copy(value) }, value)])),
      h('details', {}, h('summary', {}, `权限 ${info.permissions.length} 项`),
        h('ul.permissions', {}, info.permissions.map(permission => h('li', {}, h('span', {}, permission.name.replace(/^android\.permission\./, '')), h('em' + (permission.granted ? '.yes' : ''), {}, permission.granted === undefined ? '' : permission.granted ? '已允许' : '未允许'))))));
  }

  async function load() {
    apps = (await page.call('apps')).apps;
    draw();
  }
  search.addEventListener('input', draw);
  kind.addEventListener('change', draw);
  list.append(empty('正在读取应用列表…', 0xE895));
  await load();
  // Searching by name needs the names of apps not yet looked at; those of the user's own come in quietly.
  for (const app of apps.filter(app => !app.system)) {
    if (page.signal.aborted) return;
    if (!looks.has(app.id)) await look(app);
  }
});
