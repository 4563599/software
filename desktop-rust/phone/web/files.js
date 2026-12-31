'use strict';
// Files on the phone.

const PLACES = [['内部存储', '/sdcard'], ['下载', '/sdcard/Download'], ['照片', '/sdcard/DCIM'], ['截图', '/sdcard/Pictures'], ['应用文件', '/sdcard/Android/data'], ['临时目录', '/data/local/tmp'], ['根目录', '/']];
const PICTURE = /\.(png|jpe?g|webp|gif|bmp|svg)$/i;
const VIDEO = /\.(mp4|webm|m4v|mov)$/i;
const SOUND = /\.(mp3|m4a|aac|ogg|wav|flac)$/i;

addPage(0, 'files', '文件', 0xF12B, '上传、下载、新建、改名、删除', async (root, page) => {
  const crumbs = h('div.crumbs');
  const list = h('div.table.files', { tabIndex: 0 });
  const side = h('aside.detail', {}, empty('双击进入文件夹，点一个文件预览。把电脑上的文件或文件夹拖到左边就能上传', 0xE7C3));
  const status = h('span.muted');
  const search = h('input', { type: 'search', placeholder: '在这个文件夹里找', ariaLabel: '搜索', spellcheck: false });
  let path = sessionStorage.getItem('path') || '/sdcard';
  let entries = [];
  const picked = new Set();
  let shownFile = '';
  let address = '';
  page.signal.addEventListener('abort', () => URL.revokeObjectURL(address));
  const join = name => (path === '/' ? '/' : path + '/') + name;

  const input = h('input', { type: 'file', multiple: true, hidden: true, onchange: () => { attempt(() => upload([...input.files].map(file => [file.name, file]))); input.value = ''; } });
  const save = button('下载到电脑', () => attempt(pull, save), '', 0xE896);
  const rename = button('改名', () => attempt(async () => {
    const [name] = picked;
    const answer = await ask({ title: '改名', fields: [{ name: 'name', label: '新名字', value: name }], yes: '改名' });
    if (!answer || !answer.name || answer.name === name) return;
    if (answer.name.includes('/')) throw new Problem('名字里不能有 /');
    await page.call('file-rename', { path: join(name), to: join(answer.name) });
    await open(path);
  }), '', 0xE8AC);
  const remove = button('删除', () => attempt(async () => {
    const names = [...picked];
    const text = names.length === 1 ? `“${names[0]}”` : `这 ${names.length} 项`;
    if (!await ask({ title: `删除${text}？`, text: '会直接从手机上删掉，不进回收站，不能恢复。', yes: '删除', danger: true })) return;
    await page.call('file-delete', { paths: names.map(join) });
    toast('已删除');
    await open(path);
  }, remove), '.danger', 0xE74D);
  root.append(
    h('div.places', {}, PLACES.map(([name, place]) => button(name, () => attempt(() => open(place)), '.chip'))),
    h('div.bar', {}, h('button.glyph', { type: 'button', title: '上一级', ariaLabel: '上一级', onclick: () => attempt(() => open(path.replace(/\/[^/]*$/, '') || '/')) }, '\uE74A'), crumbs, search),
    h('div.bar', {}, button('上传文件', () => input.click(), '.main', 0xE898), input, button('新建文件夹', () => attempt(async () => {
      const answer = await ask({ title: '新建文件夹', fields: [{ name: 'name', label: '名字' }], yes: '新建' });
      if (!answer || !answer.name) return;
      if (answer.name.includes('/')) throw new Problem('名字里不能有 /');
      await page.call('file-new', { path: join(answer.name) });
      await open(path);
    }), '', 0xE710), save, rename, remove, h('span.grow'), status, button('刷新', () => attempt(() => open(path)), '', 0xE72C)),
    h('div.split', {}, list, side));

  async function open(next) {
    const answer = await page.call('files', { path: next });
    path = answer.path;
    sessionStorage.setItem('path', path);
    entries = answer.entries;
    picked.clear();
    search.value = '';
    draw();
    list.scrollTop = 0;
  }

  function choose(event, name) {
    const names = [...list.querySelectorAll('.item')].map(row => row.name);
    if (event.shiftKey && picked.size) {
      const from = names.indexOf([...picked].pop()), to = names.indexOf(name);
      for (const between of names.slice(Math.min(from, to), Math.max(from, to) + 1)) picked.add(between);
    } else if (event.ctrlKey || event.target.type === 'checkbox') {
      if (picked.has(name)) picked.delete(name); else picked.add(name);
    } else { picked.clear(); picked.add(name); }
    mark();
  }
  function mark() {
    for (const row of list.querySelectorAll('.item')) { const on = picked.has(row.name); row.classList.toggle('on', on); $('input', row).checked = on; }
    save.disabled = remove.disabled = picked.size === 0;
    rename.disabled = picked.size !== 1;
    status.textContent = picked.size ? `已选 ${picked.size} 项` : `${entries.length} 项`;
  }

  function draw() {
    const parts = path.split('/').filter(Boolean);
    crumbs.replaceChildren(button('/', () => attempt(() => open('/')), '.link'), ...parts.flatMap((part, at) => [at ? h('span', {}, '›') : '', button(part, () => attempt(() => open('/' + parts.slice(0, at + 1).join('/'))), '.link')]));
    const word = search.value.trim().toLowerCase();
    const shown = entries.filter(entry => !word || entry.name.toLowerCase().includes(word));
    list.replaceChildren(h('div.row.top', {}, h('span'), h('span', {}, '名称'), h('span', {}, '大小'), h('span', {}, '修改时间')), ...shown.map(entry => {
      const row = h('div.row.item', {
        onclick: event => { choose(event, entry.name); if (!entry.folder && picked.size === 1) attempt(() => preview(entry)); },
        ondblclick: () => { if (entry.folder) attempt(() => open(join(entry.name))); },
      }, h('input', { type: 'checkbox', ariaLabel: `选择 ${entry.name}` }), h('span.name', {}, glyph(entry.folder ? 0xF12B : PICTURE.test(entry.name) ? 0xEB9F : VIDEO.test(entry.name) ? 0xE714 : 0xE7C3, { className: 'glyph' + (entry.folder ? ' folder' : '') }), h('span', {}, entry.name), entry.link && h('small', {}, '链接')),
        h('span.number', {}, entry.folder ? '' : bytes(entry.size)), h('span.number', {}, moment(entry.time)));
      row.name = entry.name;
      return row;
    }));
    if (!shown.length) list.append(empty(word ? '没有找到' : '这个文件夹是空的', 0xF12B));
    mark();
  }
  search.addEventListener('input', draw);
  list.addEventListener('keydown', event => {
    if (event.key === 'Backspace') attempt(() => open(path.replace(/\/[^/]*$/, '') || '/'));
    if (event.key === 'Delete' && picked.size) remove.click();
    if (event.key === 'Enter' && picked.size === 1) { const entry = entries.find(entry => picked.has(entry.name)); if (entry.folder) attempt(() => open(join(entry.name))); }
    if (event.key === 'a' && event.ctrlKey) { event.preventDefault(); for (const row of list.querySelectorAll('.item')) picked.add(row.name); mark(); }
  });

  async function preview(entry) {
    const file = shownFile = join(entry.name);
    const about = h('p.muted', {}, `${bytes(entry.size)}　${moment(entry.time)}`);
    const frame = (...content) => { if (shownFile === file) side.replaceChildren(h('h2', {}, entry.name), about, ...content.filter(Boolean)); };
    const media = PICTURE.test(entry.name) || VIDEO.test(entry.name) || SOUND.test(entry.name);
    if (media && entry.size > 60 << 20) { frame(empty('文件比较大，请下载到电脑上打开', 0xE896)); return; }
    frame(empty('正在读取…', 0xE895));
    let data;
    try { data = await (await request(`/api/file?${new URLSearchParams({ serial: page.serial, path: file, limit: media ? 64 << 20 : 256 << 10 })}`, { signal: page.signal })).arrayBuffer(); }
    catch (error) { frame(empty(error.message, 0xE783)); return; }
    if (shownFile !== file) return;
    if (media) {
      URL.revokeObjectURL(address);
      address = URL.createObjectURL(new Blob([data], { type: /svg$/i.test(entry.name) ? 'image/svg+xml' : '' }));
      if (PICTURE.test(entry.name)) frame(h('img.preview', { src: address, alt: entry.name }));
      else frame(h(VIDEO.test(entry.name) ? 'video.preview' : 'audio', { src: address, controls: true }));
      return;
    }
    const head = new Uint8Array(data, 0, Math.min(data.byteLength, 4096));
    if (head.includes(0)) { frame(empty('这种文件不能预览，可以下载到电脑上打开', 0xE7C3)); return; }
    let text = new TextDecoder().decode(data);
    if (/\.json$/i.test(entry.name) && data.byteLength === entry.size) try { text = JSON.stringify(JSON.parse(text), null, 2); } catch { }
    frame(h('pre', { tabIndex: 0 }, text || '（空文件）'), entry.size > data.byteLength && h('p.muted', {}, `只显示了前 ${bytes(data.byteLength)}`));
  }

  async function pull() {
    const items = entries.filter(entry => picked.has(entry.name)).map(entry => ({ path: join(entry.name), folder: entry.folder }));
    const done = await page.call('file-pull', { items });
    mark();
    const missing = done.skipped.length ? `，有 ${done.skipped.length} 个手机不允许读取，没有下载` : '';
    revealed(`已下载 ${done.files} 个文件（${bytes(done.bytes)}）到“下载”文件夹${missing}`, done.path);
  }
  page.news(value => { if (value.copied) status.textContent = `已下载 ${bytes(value.copied)}…`; });

  async function upload(files) {
    if (!files.length) return;
    const names = new Set(files.map(([name]) => name.split('/')[0]));
    const taken = entries.filter(entry => names.has(entry.name));
    if (taken.length && !await ask({ title: '覆盖同名的文件？', text: `手机上已经有“${taken[0].name}”${taken.length > 1 ? ` 等 ${taken.length} 个` : ''}，继续会覆盖同名文件。`, yes: '覆盖', danger: true })) return;
    const target = path;
    let at = 0;
    for (const [name, file] of files) {
      status.textContent = `正在上传 ${++at}/${files.length}：${name}`;
      await request(address_('upload', { path: `${target === '/' ? '' : target}/${name}`, time: Math.floor(file.lastModified / 1000) }), { method: 'POST', body: file, signal: page.signal });
    }
    toast(`已上传 ${files.length} 个文件`);
    if (path === target) await open(path);
  }
  const address_ = (name, fields) => `/api/${name}?${new URLSearchParams({ serial: page.serial, ...fields })}`;

  // Folders dropped here come with everything in them.
  async function gather(entry, before = '') {
    if (entry.isFile) return [[before + entry.name, await new Promise((good, bad) => entry.file(good, bad))]];
    const reader = entry.createReader();
    const all = [];
    for (;;) {
      const some = await new Promise((good, bad) => reader.readEntries(good, bad));
      if (!some.length) break;
      for (const inside of some) all.push(...await gather(inside, `${before}${entry.name}/`));
    }
    return all;
  }
  list.addEventListener('dragover', event => { event.preventDefault(); list.classList.add('drop'); });
  list.addEventListener('dragleave', () => list.classList.remove('drop'));
  list.addEventListener('drop', event => {
    event.preventDefault();
    list.classList.remove('drop');
    const dropped = [...event.dataTransfer.items].map(item => item.webkitGetAsEntry()).filter(Boolean);
    attempt(async () => { const files = []; for (const entry of dropped) files.push(...await gather(entry)); await upload(files); });
  });

  mark();
  await open(path).catch(error => { if (path === '/sdcard' || error.name === 'AbortError') throw error; toast(error.message, true); return open('/sdcard'); });
});
