import { mergeLine } from './live-line.js';

const { core: { invoke }, event: { listen }, webviewWindow } = window.__TAURI__;
const $ = selector => document.querySelector(selector);
const pages = { file: '文件翻译', live: '实时字幕', history: '翻译历史', settings: '设置' };
const languages = { auto: '自动检测', zh: '中文', en: '英语', ja: '日语', ko: '韩语' };
const transcripts = { file: $('#lines'), live: $('#live-lines') };
const status = { file: {}, live: {} };
const downloads = new Map();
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
  const { source, target, asr, liveAsr } = app.settings;
  const recognizer = page === 'live' ? liveAsr : asr;
  return app.models.filter(m => !m.ready && (m.id === recognizer || (m.kind === 'mt' && source !== target)));
}

function render() {
  const busy = app.mode !== 'idle';
  const { settings } = app;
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
  for (const field of document.querySelectorAll('#languages select, #liveAsr, #options input, #bilingual')) {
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

function renderModels() {
  const list = $('#models');
  list.replaceChildren();
  for (const model of app.models) {
    const row = element('div', '', 'setting');
    const info = element('label', model.name, 'name');
    if (model.kind === 'asr') {
      const radio = element('input');
      radio.type = 'radio';
      radio.name = 'asr';
      radio.id = model.id;
      radio.checked = app.settings.asr === model.id;
      radio.onchange = () => save('asr', model.id);
      info.htmlFor = radio.id;
      row.append(radio);
    }
    const usage = { asr: '文件识别模型', live: '实时识别专用', mt: '文本翻译' };
    info.append(element('small', usage[model.kind] + ' · ' + model.size));
    row.append(info);
    if (model.ready) row.append(element('span', '已安装', 'ready'));
    else if (downloads.has(model.id)) row.append(downloads.get(model.id));
    else {
      const button = element('button', '下载', 'outline');
      button.onclick = async () => {
        const transfer = element('div', '', 'transfer');
        const progress = element('progress');
        progress.max = 100;
        transfer.append(element('span', '准备下载…'), progress);
        downloads.set(model.id, transfer);
        $('#useProxy').disabled = true;
        button.replaceWith(transfer);
        $('#error').hidden = true;
        try { await invoke('download_model', { id: model.id }); }
        catch (err) { report(err); }
        finally {
          downloads.delete(model.id);
          $('#useProxy').disabled = downloads.size > 0 || $('#test-connection').disabled;
          refresh().catch(report);
        }
      };
      row.append(button);
    }
    list.append(row);
  }
}

async function refresh() {
  app = await invoke('get_state');
  $('#version').textContent = 'v' + app.version;
  $('#models-folder').title = app.modelDir;
  $('#update').hidden = !app.updateEnabled;
  if (!update) $('#update-note').textContent = '听译 ' + app.version + (app.updateEnabled ? '' : ' · 此版本未配置在线更新');
  for (const id of ['source', 'target', 'liveAsr', 'fontSize']) $('#' + id).value = app.settings[id];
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
  try { await invoke('save_settings', { settings: app.settings }); }
  catch (err) {
    report(err);
    await refresh().catch(report);
  }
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
  for (const id of ['source', 'target', 'liveAsr']) $('#' + id).onchange = e => save(id, e.target.value);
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
    const transfer = downloads.get(payload.id);
    if (!transfer) return;
    transfer.querySelector('span').textContent = Math.round(payload.progress) + '%';
    transfer.querySelector('progress').value = payload.progress;
  });
  await webviewWindow.getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
    if (app.mode !== 'idle') return;
    $('#drop').classList.toggle('over', payload.type === 'enter' || payload.type === 'over');
    if (payload.type === 'drop' && payload.paths.length) setFile(payload.paths[0]);
  });
}

init().catch(report);
