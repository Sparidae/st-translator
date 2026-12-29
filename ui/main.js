import { mergeLine } from './live-line.js';

const { core: { invoke }, event: { listen }, webviewWindow } = window.__TAURI__;
const $ = selector => document.querySelector(selector);
const pages = { file: '文件翻译', live: '实时字幕', history: '翻译历史', settings: '设置' };
const languages = { auto: '自动检测', zh: '中文', en: '英语', ja: '日语', ko: '韩语' };
const transcripts = { file: $('#lines'), live: $('#live-lines') };
const status = { file: {}, live: {} };
const downloads = new Map();
let savingModel = false;
let app, page = 'file', path = '', update = null;

function element(tag, text, className) {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  if (className) el.className = className;
  return el;
}

function report(error) {
  $('#error span').textContent = String(error);
  $('#error').hidden = false;
  $('#error').scrollIntoView({ block: 'nearest' });
}

function confirmAction(title, note, label, action) {
  const dialog = $('dialog');
  $('dialog h2').textContent = title;
  $('dialog p').textContent = note;
  $('dialog .primary').textContent = label;
  $('dialog .primary').classList.toggle('danger', label === '清空');
  dialog.returnValue = '';
  dialog.onclose = () => {
    if (dialog.returnValue === 'ok') action().catch(report);
  };
  dialog.showModal();
}

function navigate(next) {
  page = next;
  $('main').scrollTop = 0;
  $('#title').textContent = pages[page];
  for (const button of document.querySelectorAll('nav button')) {
    if (button.dataset.page === page) button.setAttribute('aria-current', 'page');
    else button.removeAttribute('aria-current');
  }
  $('#history').hidden = page !== 'history';
  $('#settings').hidden = page !== 'settings';
  $('#models-folder').hidden = page !== 'settings';
  $('#local').hidden = !transcripts[page];
  $('#workspace').hidden = !transcripts[page];
  if (page === 'history') renderHistory();
  if (page === 'settings') refresh().catch(report);
  render();
  if (transcripts[page]) transcripts[page].scrollTop = transcripts[page].scrollHeight;
}

function missingModels() {
  const { source, target, asr, liveAsr, mt } = app.settings;
  const recognizer = page === 'live' ? liveAsr : asr;
  return app.models.filter(m => !m.ready && (m.id === recognizer || (m.id === mt && source !== target)));
}

function render() {
  const busy = app.mode !== 'idle';
  const { settings } = app;
  $('#models').disabled = busy || savingModel;
  $('#liveAsr').disabled = busy || savingModel || downloads.has(settings.liveAsr);
  $('#device').disabled = downloads.has(settings.mt);
  $('#clear').hidden = page !== 'history' || !app.history.length;
  $('#update').disabled = busy || $('#update').hasAttribute('aria-busy');
  for (const mode of ['file', 'live']) {
    $('nav [data-page=' + mode + ']').classList.toggle('active', app.mode === mode);
  }
  if (!transcripts[page]) return;

  const file = page === 'file';
  const active = page === app.mode;
  const other = busy && !active;
  const missing = missingModels();
  const result = status[page];
  const preview = active || transcripts[page].childElementCount > 0;
  $('#drop').hidden = !file;
  $('#drop').disabled = busy;
  $('#drop').classList.toggle('compact', preview);
  $('#capture').hidden = file;
  $('#live').checked = app.mode === 'live';
  $('#live').disabled = other || (!busy && missing.length > 0);
  $('#live-label').textContent = app.mode === 'live' ? '正在翻译' : '实时翻译';
  $('#lines').hidden = !file || !preview;
  $('#live-lines').hidden = file;
  $('#languages').hidden = file && active;
  $('#options').hidden = !file || active;
  for (const field of document.querySelectorAll('#languages select, #options input, #bilingual')) {
    field.disabled = busy;
  }
  if (!file && !$('#live-lines p')) {
    const placeholder = element('div', '', 'empty');
    placeholder.append($('nav [data-page=live] svg').cloneNode(true),
      active ? '等待系统播放声音…' : '开启实时翻译后，字幕会显示在屏幕上');
    transcripts.live.replaceChildren(placeholder);
  }
  const action = $('#action');
  action.hidden = !file && !other && (active || !missing.length);
  action.disabled = !busy && !missing.length && file && !path;
  action.classList.toggle('danger', active);
  action.textContent = other ? '查看任务' : active ? '停止翻译' : missing.length ? '管理模型' :
    settings.source === settings.target ? '开始转写' : '开始翻译';
  const message = other ? pages[app.mode] + '进行中' :
    !busy && missing.length ? '还需下载 ' + missing.length + ' 个模型' : result.message || '';
  $('#message').textContent = $('#message').title = message;
  $('#reveal').hidden = !file || busy || !result.output;
  $('#reveal').title = result.output || '';
  const bar = $('progress');
  bar.hidden = !file || !active;
  if (result.progress == null) bar.removeAttribute('value');
  else bar.value = result.progress;
}

function setFile(selected) {
  path = selected;
  status.file = {};
  transcripts.file.replaceChildren();
  const i = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
  $('#filename').textContent = path.slice(i + 1);
  $('#filename').title = path;
  $('#choose').textContent = '更换文件';
  $('#destination').textContent = $('#destination').title = path.slice(0, i + 1);
  $('#error').hidden = true;
  navigate('file');
}

function appendLine(container, line) {
  const p = element('p');
  if (line.original !== line.translation) p.append(element('small', line.original));
  p.append(line.translation);
  container.append(p);
}

function updateLiveLine(line) {
  const lines = transcripts.live;
  let row = lines.querySelector('[data-id="' + line.id + '"]');
  if (!line.preview && !line.translation) {
    row?.remove();
    if (!lines.childElementCount) render();
    return;
  }
  if (!row) {
    row = element('p');
    row.dataset.id = line.id;
    row.append(element('span', '', 'line-language'), element('span', '', 'original'), element('span'));
    lines.append(row);
    if (lines.childElementCount > 200) lines.firstElementChild.remove();
  }
  const next = mergeLine(row.line, line);
  row.line = next;
  row.classList.toggle('preview', next.preview);
  const [language, original, translation] = row.children;
  const label = next.source === 'auto' ? '' : languages[next.source] || '';
  const text = next.original === next.translation ? '' : next.original;
  if (language.textContent !== label) language.textContent = label;
  if (original.textContent !== text) original.textContent = text;
  if (translation.textContent !== next.translation) translation.textContent = next.translation;
}

function renderHistory() {
  const history = $('#history');
  history.replaceChildren();
  if (!app.history.length) {
    const empty = element('div', '', 'empty');
    empty.append($('nav [data-page=history] svg').cloneNode(true),
      app.settings.saveHistory ? '完成翻译后，记录会显示在这里' : '当前未保存翻译历史');
    if (!app.settings.saveHistory) {
      const button = element('button', '前往设置', 'outline');
      button.onclick = () => navigate('settings');
      empty.append(button);
    }
    history.append(empty);
  }
  for (const record of app.history) {
    const details = element('details');
    const summary = element('summary');
    const title = element('div', record.title, 'record-title');
    title.title = record.title;
    summary.append(title, element('span', languages[record.source] + ' → ' + languages[record.target]),
      element('time', new Date(record.time).toLocaleString('zh-CN')), $('.select svg').cloneNode(true));
    details.append(summary);
    details.ontoggle = () => {
      if (!details.open || details.childElementCount > 1) return;
      const lines = element('div', '', 'lines');
      for (const line of record.lines) appendLine(lines, line);
      details.append(lines);
      if (record.output) {
        const open = element('button', '打开字幕目录', 'outline');
        open.title = record.output;
        open.onclick = () => invoke('open_folder', { path: record.output }).catch(report);
        details.append(open);
      }
    };
    history.append(details);
  }
}

async function selectModel(key, value) {
  savingModel = true;
  await save(key, value);
  savingModel = false;
  renderModels();
  render();
}

async function downloadModel(id) {
  downloads.set(id, null);
  $('#useProxy').disabled = true;
  $('#error').hidden = true;
  renderModels();
  render();
  try { await invoke('download_model', { id }); }
  catch (err) { report(err); }
  finally {
    downloads.delete(id);
    $('#useProxy').disabled = downloads.size > 0 || $('#test-connection').disabled;
    await refresh().catch(report);
  }
}

function renderModels() {
  const { device, liveAsr } = app.settings;
  $('#device').value = device;
  for (const key of ['liveAsr', 'asr', 'mt']) {
    const select = $('#model-' + key);
    const row = select.closest('.setting');
    const choices = app.models.filter(m => m.kind === key ||
      (key === 'liveAsr' && (m.kind === 'live' || m.kind === 'asr')));
    const model = choices.find(m => m.id === app.settings[key]);
    select.replaceChildren(...choices.map(m => new Option(m.name, m.id)));
    select.value = model.id;
    select.disabled = downloads.has(model.id);
    select.onchange = () => selectModel(key, select.value);
    if (key === 'liveAsr') {
      $('#liveAsr').replaceChildren(...choices.map(m => new Option(m.name, m.id)));
      $('#liveAsr').value = liveAsr;
    }

    const usage = key === 'mt' && device === 'vulkan'
      ? 'Vulkan · 显存' + model.vram
      : 'CPU · 最多 ' + model.threads + ' 线程 · 内存' + model.ram;
    const detail = row.querySelector('small');
    detail.textContent = usage + ' · 下载 ' + model.size;
    const gpu = key === 'mt' && device === 'vulkan';
    const measured = model.id === 'sense' ? '约 5–6%' :
      model.id === 'hy' ? (gpu ? '约 3.7%' : '约 8.8%') :
      model.id === 'zhiyi' ? (gpu ? '约 1.8%' : '约 2.7%') : '';
    detail.title = measured ? '实时回放参考 · Ryzen 7 9800X3D / RTX 5070 Ti · 此模型进程平均占整机 CPU ' + measured :
      '内存为估算值，实际用量随音频和硬件变化';
    const install = row.querySelector('.install');
    if (model.ready) install.replaceChildren(element('span', '已安装', 'ready'));
    else if (downloads.has(model.id)) {
      const value = downloads.get(model.id);
      const transfer = element('div', '', 'transfer');
      transfer.dataset.model = model.id;
      const progress = element('progress');
      progress.max = 100;
      if (value !== null) progress.value = value;
      transfer.append(element('span', value === null ? '准备下载…' : value + '%'), progress);
      install.replaceChildren(transfer);
    } else {
      const button = element('button', '下载', 'outline');
      button.onclick = () => downloadModel(model.id);
      install.replaceChildren(button);
    }
  }
}

async function refresh() {
  app = await invoke('get_state');
  $('#version').textContent = 'v' + app.version;
  $('#models-folder').title = app.modelDir;
  $('#update').hidden = !app.updateEnabled;
  if (!update) $('#update-note').textContent = '听译 ' + app.version + (app.updateEnabled ? '' : ' · 此版本未配置在线更新');
  for (const id of ['source', 'target', 'fontSize']) $('#' + id).value = app.settings[id];
  $('output').value = app.settings.fontSize + ' px';
  for (const id of ['saveHistory', 'bilingual', 'useProxy']) $('#' + id).checked = app.settings[id];
  $('input[value=' + app.settings.format + ']').checked = true;
  renderModels();
  if (page === 'history') renderHistory();
  render();
}

async function save(key, value) {
  app.settings[key] = value;
  render();
  try {
    await invoke('save_settings', { settings: app.settings });
    return true;
  }
  catch (err) {
    report(err);
    await refresh().catch(report);
  }
}

function initGlossary() {
  const target = $('#glossary-target');
  const text = $('#glossary-text');
  const clear = $('#glossary-clear');
  const submit = $('#glossary-save');
  const note = $('#glossary-status');
  const examples = { zh: 'お兄ちゃん=哥哥', en: 'お兄ちゃん=Big brother', ja: '哥哥=お兄ちゃん', ko: '哥哥=오빠' };
  let drafts = {};
  for (const code of Object.keys(examples)) target.add(new Option(languages[code], code));
  target.value = app.settings.target;
  target.onchange = () => {
    text.value = drafts[target.value] ?? app.settings.glossary[target.value] ?? '';
    text.placeholder = '每行一组原文=译名，例如 ' + examples[target.value];
    clear.disabled = !text.value;
  };
  target.onchange();
  text.oninput = () => {
    if (text.value === (app.settings.glossary[target.value] ?? '')) delete drafts[target.value];
    else drafts[target.value] = text.value;
    const pending = Object.keys(drafts);
    note.textContent = pending.length ? pending.map(id => languages[id]).join('、') + '待保存' : '';
    submit.disabled = !pending.length;
    submit.textContent = pending.length > 1 ? '保存全部译名' : '保存译名';
    clear.disabled = !text.value;
  };
  clear.onclick = () => {
    text.value = '';
    text.oninput();
    text.focus();
  };
  submit.onclick = async () => {
    const updated = { ...app.settings.glossary, ...drafts };
    for (const key of Object.keys(updated)) if (!updated[key].trim()) delete updated[key];
    $('#glossary-editor').disabled = true;
    $('#error').hidden = true;
    note.textContent = '正在保存…';
    if (await save('glossary', updated)) {
      drafts = {};
      submit.disabled = true;
      submit.textContent = '保存译名';
      note.textContent = app.mode === 'idle' ? '已保存' : '已保存，下次翻译生效';
      target.onchange();
    } else note.textContent = '保存失败，已保留草稿';
    $('#glossary-editor').disabled = false;
  };
}

async function updateApp() {
  const button = $('#update');
  const note = $('#update-note');
  button.disabled = true;
  button.setAttribute('aria-busy', 'true');
  note.textContent = update ? '正在下载更新…' : '正在检查更新…';
  try {
    if (update) await invoke('install_update', { version: update });
    else {
      update = await invoke('check_update');
      note.textContent = update ? '发现新版本 ' + update : '已是最新版本 ' + app.version;
      if (update) button.textContent = '安装更新';
    }
  } catch (err) {
    update = null;
    button.textContent = '重新检查';
    note.textContent = '更新失败';
    report(err);
  } finally {
    button.removeAttribute('aria-busy');
    button.disabled = app.mode !== 'idle';
  }
}

function task(command, args) {
  $('#error').hidden = true;
  $('#action').disabled = $('#live').disabled = true;
  invoke(command, args).catch(error => {
    report(error);
    render();
  });
}

async function init() {
  for (const [id, label] of Object.entries(languages)) {
    if (id !== 'auto') {
      $('#source').add(new Option(label, id));
      $('#target').add(new Option(label, id));
    }
  }
  await refresh();
  for (const button of document.querySelectorAll('nav button')) button.onclick = () => navigate(button.dataset.page);
  $('#glossary').addEventListener('toggle', initGlossary, { once: true });
  $('#liveAsr').onchange = e => selectModel('liveAsr', e.target.value);
  $('#device').onchange = e => selectModel('device', e.target.value);
  for (const id of ['source', 'target']) $('#' + id).onchange = e => save(id, e.target.value);
  for (const id of ['bilingual', 'saveHistory']) $('#' + id).onchange = e => save(id, e.target.checked);
  $('#useProxy').onchange = async e => {
    $('#connection-result').textContent = '';
    $('#model-settings').disabled = true;
    await save('useProxy', e.target.checked);
    $('#model-settings').disabled = false;
  };
  $('#test-connection').onclick = async () => {
    const result = $('#connection-result');
    $('#test-connection').disabled = $('#useProxy').disabled = true;
    result.classList.remove('danger');
    result.textContent = '正在测试…';
    try { result.textContent = await invoke('test_connection'); }
    catch (err) {
      result.classList.add('danger');
      result.textContent = String(err);
    } finally {
      $('#test-connection').disabled = false;
      $('#useProxy').disabled = downloads.size > 0;
    }
  };
  for (const radio of document.querySelectorAll('[name=format]')) radio.onchange = () => save('format', radio.value);
  $('#fontSize').oninput = e => { $('output').value = e.target.value + ' px'; };
  $('#fontSize').onchange = e => save('fontSize', Number(e.target.value));
  $('#error button').onclick = () => { $('#error').hidden = true; };
  $('#drop').onclick = () => invoke('choose_file').then(file => { if (file) setFile(file); }).catch(report);
  $('#models-folder').onclick = () => {
    window.addEventListener('focus', () => refresh().catch(report), { once: true });
    invoke('open_models').catch(report);
  };
  $('#reveal').onclick = () => invoke('open_folder', { path: status.file.output }).catch(report);
  $('#action').onclick = () => {
    if (app.mode !== 'idle' && app.mode !== page) navigate(app.mode);
    else if (app.mode === 'file') task('stop');
    else if (missingModels().length) navigate('settings');
    else task('start_file', { path });
  };
  $('#live').onchange = e => task(e.target.checked ? 'start_live' : 'stop');
  $('#clear').onclick = () => confirmAction('清空翻译历史？', '本机翻译记录将永久删除，已导出的字幕文件会保留。', '清空', async () => {
    await invoke('clear_history');
    await refresh();
  });
  $('#update').onclick = () => {
    if (update) confirmAction('安装听译 ' + update + '？', '下载完成后，应用将退出并重新启动。', '安装并重启', updateApp);
    else updateApp();
  };
  await listen('navigate', e => navigate(e.payload));
  await listen('history-error', e => report(e.payload));
  await listen('status', ({ payload }) => {
    const mode = payload.mode === 'idle' ? app.mode : payload.mode;
    if (mode !== 'idle') {
      if (app.mode === 'idle') transcripts[mode].replaceChildren();
      status[mode] = payload;
    }
    app.mode = payload.mode;
    if (mode === 'live' && app.mode === 'idle') {
      transcripts.live.querySelectorAll('.preview').forEach(row => row.remove());
    }
    if (payload.error) report(payload.message);
    render();
    if (app.mode === 'idle') refresh().catch(report);
  });
  await listen('line', e => {
    const lines = transcripts[app.mode];
    if (!lines) return;
    const follow = lines.scrollHeight - lines.clientHeight - lines.scrollTop < 50;
    lines.querySelector('.empty')?.remove();
    if (lines === transcripts.live) updateLiveLine(e.payload);
    else appendLine(lines, e.payload);
    if (follow) lines.scrollTop = lines.scrollHeight;
  });
  await listen('download-progress', ({ payload }) => {
    if (!downloads.has(payload.id)) return;
    const value = Math.round(payload.progress);
    downloads.set(payload.id, value);
    for (const transfer of document.querySelectorAll('#models .transfer[data-model="' + payload.id + '"]')) {
      transfer.querySelector('span').textContent = value + '%';
      transfer.querySelector('progress').value = value;
    }
  });
  await webviewWindow.getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
    if (app.mode !== 'idle') return;
    $('#drop').classList.toggle('over', payload.type === 'enter' || payload.type === 'over');
    if (payload.type === 'drop' && payload.paths.length) setFile(payload.paths[0]);
  });
}

init().catch(report);
