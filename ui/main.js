import { mergeLine } from './live-line.js';

const { core: { invoke }, event: { listen }, webviewWindow } = window.__TAURI__;
const $ = selector => document.querySelector(selector);
const pages = { file: '文件翻译', live: '实时字幕', history: '翻译历史', settings: '设置' };
const languages = { auto: '自动检测', zh: '中文', en: '英语', ja: '日语', ko: '韩语' };
const transcripts = { file: $('#lines'), live: $('#live-lines') };
const status = { file: {}, live: {} };
const downloads = new Map();
let savingModel = false;
let version = '';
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
  if (page === 'settings' && app) reload();
  if (page === 'history') {
    if (app) renderHistory();
    else $('#history').replaceChildren(element('div', '历史记录暂不可用', 'empty'));
  }
  render();
  if (transcripts[page]) transcripts[page].scrollTop = transcripts[page].scrollHeight;
}

function recognition() {
  const { source, target, asr, liveAsr } = app.settings;
  const id = page === 'live' ? liveAsr : asr;
  const locked = guides[id].japanese;
  const language = locked ? 'ja' : source;
  return { id, locked, language, transcribe: language === target };
}

function missingModels({ id, transcribe } = recognition()) {
  return app.models.filter(m => !m.ready && (m.id === id || (m.id === app.settings.mt && !transcribe)));
}

function render() {
  const file = page === 'file';
  $('#clear').hidden = page !== 'history' || !app?.history.length;
  $('#models-folder').disabled = !app;
  if (transcripts[page]) {
    $('#drop').hidden = !file;
    $('#capture').hidden = $('#liveAsr').hidden = file;
    $('#options').hidden = !file;
    $('#action').hidden = !file;
  }
  if (!app) return;
  const busy = app.mode !== 'idle';
  $('#models').disabled = busy || savingModel;
  $('#liveAsr').disabled = busy || savingModel;
  for (const mode of ['file', 'live']) {
    $('nav [data-page=' + mode + ']').classList.toggle('active', app.mode === mode);
  }
  if (!transcripts[page]) return;

  const active = page === app.mode;
  const other = busy && !active;
  const current = recognition();
  const missing = missingModels(current);
  const result = status[page];
  const preview = active || transcripts[page].childElementCount > 0;
  $('#drop').disabled = busy;
  $('#drop').classList.toggle('compact', preview);
  $('#live').checked = app.mode === 'live';
  $('#live').disabled = other || (!busy && missing.length > 0);
  const operation = current.transcribe ? '转写' : '翻译';
  $('#live-label').textContent = (app.mode === 'live' ? '正在' : '实时') + operation;
  $('#live').setAttribute('aria-label', '实时' + operation);
  $('#lines').hidden = !file || !preview;
  $('#live-lines').hidden = file;
  $('#languages').hidden = file && active;
  $('#options').hidden = !file || active;
  $('#source').value = current.language;
  $('#source').disabled = busy || current.locked;
  for (const field of document.querySelectorAll('#target, #options input, #bilingual')) {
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
    '开始' + operation;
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

// CPU timings use 4 recognition threads. Each mode measures only the named stage.
const guides = {
  sense:  { live: '34 ms', file: '0.68 秒', liveGpu: '198 ms', fileGpu: '3.67 秒', use: '实时首选 · 低延迟', fileUse: '多语速记', gpuUse: '推荐用 CPU', directML: true },
  reazon: { live: '85 ms', file: '1.42 秒', liveGpu: '234 ms', fileGpu: '3.62 秒', use: '仅日语 · 实时', gpuUse: '仅日语 · CPU 更快', japanese: true, directML: true },
  kotoba: { live: '5.66 秒', file: '31 秒', liveGpu: '66 ms', fileGpu: '0.60 秒', use: '仅日语 · 建议 GPU', gpuUse: '仅日语 · GPU 推荐', japanese: true },
  tiny:   { live: '81 ms', file: '1.98 秒', liveGpu: '27 ms', fileGpu: '1.20 秒', use: '占用最低', fileUse: '轻量初稿' },
  base:   { live: '145 ms', file: '2.23 秒', liveGpu: '28 ms', fileGpu: '0.67 秒', use: '日常对话', fileUse: '快速初稿' },
  small:  { live: '472 ms', file: '7.28 秒', liveGpu: '51 ms', fileGpu: '0.94 秒', use: '速度与精度均衡', fileUse: '均衡首选' },
  medium: { live: '1.64 秒', file: '18.6 秒', liveGpu: '100 ms', fileGpu: '1.53 秒', use: '复杂对白' },
  turbo:  { live: '2.05 秒', file: '38.8 秒', liveGpu: '80 ms', fileGpu: '1.10 秒', use: '兼顾精度和内存' },
  large:  { live: '2.48 秒', file: '35.8 秒', liveGpu: '157 ms', fileGpu: '2.27 秒', use: '精度优先' },
  zhiyi:  { cpu: '100 ms', vulkan: '14 ms', use: '速度首选 · 短句' },
  hy:     { cpu: '310 ms', vulkan: '28 ms', use: '质量首选 · 上下文' },
};

function gpuBackend(id) {
  return guides[id].directML ? 'DirectML' : 'Vulkan';
}

function modelOption(model, key, settings, compact = false) {
  const label = element('label');
  const radio = element('input');
  radio.type = 'radio';
  radio.name = compact ? 'live-choice' : key;
  radio.value = model.id;
  radio.checked = settings[key] === model.id;
  radio.onchange = () => selectModel(key, model.id);
  const name = model.name.split(' · ')[0];
  label.append(radio, element('strong', compact ? name.replace('Whisper ', '') : name));
  label.title = model.name;
  if (compact && guides[model.id].japanese) label.append(element('span', '仅日语', 'backend'));
  return label;
}

function renderModels(state = app) {
  const { models, settings } = state;
  const { device, liveAsrDevice, asrDevice } = settings;
  for (const radio of document.querySelectorAll('#models .segments input')) {
    radio.checked = radio.value === settings[radio.name];
  }
  $('#live-device').textContent = liveAsrDevice === 'gpu' ? 'GPU · ' + gpuBackend(settings.liveAsr) : 'CPU';
  const live = models.filter(m => m.kind !== 'mt');
  $('#liveAsr > div').replaceChildren(...live.map(m => modelOption(m, 'liveAsr', settings, true)));

  for (const key of ['liveAsr', 'asr', 'mt']) {
    const choices = key === 'liveAsr' ? live : models.filter(m => m.kind === key);
    const gpu = key === 'mt' ? device === 'vulkan' : settings[key + 'Device'] === 'gpu';
    const group = $('#model-' + key);
    group.replaceChildren();
    for (const model of choices) {
      const guide = guides[model.id];
      const row = element('div', '', 'model-row');
      const label = modelOption(model, key, settings);
      if (gpu && key !== 'mt') {
        label.querySelector('strong').append(element('span', gpuBackend(model.id), 'backend'));
      }
      const usage = gpu ? '显存' + model.vram : '内存' + model.ram;
      const detail = element('small');
      const advice = gpu && guide.gpuUse || key === 'asr' && guide.fileUse || guide.use;
      const pick = guide.japanese || advice.includes('首选') || advice.includes('优先');
      detail.append(element('span', advice, pick ? 'rating' : ''), ' · ' + usage);
      label.append(detail);
      label.title += ' · ' + (gpu ? gpuBackend(model.id) : 'CPU 最多 ' + model.threads + ' 线程') + ' · ' + usage;
      const stage = key === 'asr' ? 'file' : 'live';
      const time = key === 'mt' ? guide[device] : guide[stage + (gpu ? 'Gpu' : '')];
      const metric = element('div', '', 'metric');
      metric.title = key === 'asr' ? '60 秒日语录音的处理时间，不含模型加载和文本翻译' :
        key === 'mt' ? '模型预热后，日语短句译为中文的中位耗时' : '收到 2–4 秒日语片段后的识别中位耗时，不含翻译';
      metric.append(element('span', '约 ' + time));
      if (model.ready) {
        metric.append(element('small', '已安装 · ' + model.size));
      } else if (downloads.has(model.id)) {
        const value = downloads.get(model.id);
        const transfer = element('span', value === null ? '准备中…' : value + '%', 'transfer');
        transfer.dataset.model = model.id;
        metric.append(transfer);
      } else {
        const download = element('button', '下载 ' + model.size);
        download.setAttribute('aria-label', '下载 ' + model.name);
        download.onclick = () => downloadModel(model.id);
        metric.append(download);
      }
      row.append(label, metric);
      row.onclick = e => {
        if (!e.target.closest('label, button')) label.querySelector('input').click();
      };
      group.append(row);
    }
  }
  const threads = Math.max(...models.map(m => m.threads));
  const usingGpu = device === 'vulkan' || liveAsrDevice === 'gpu' || asrDevice === 'gpu';
  $('#timing-note').textContent = 'CPU 最多 ' + threads + ' 线程 / 模型。' +
    '参考 9800X3D' + (usingGpu ? ' 和 RTX 5070 Ti' : '') +
    ' 日语样例，按阶段估算，不含加载和等待停顿。SenseVoice 和 Reazon 支持滚动听写，Whisper 和 Kotoba 在 GPU 下支持预览。';
}

async function refresh() {
  const state = await invoke('get_state');
  const { settings } = state;
  $('#models-folder').title = state.modelDir;
  for (const id of ['source', 'target', 'fontSize']) $('#' + id).value = settings[id];
  $('output').value = settings.fontSize + ' px';
  for (const id of ['saveHistory', 'bilingual', 'useProxy']) $('#' + id).checked = settings[id];
  for (const radio of document.querySelectorAll('[name=format]')) radio.checked = radio.value === settings.format;
  renderModels(state);
  app = state;
  $('#temporary').hidden = !app.loadError;
  $('#temporary').textContent = app.loadError ? app.loadError + '。本次更改仅临时生效，原文件已保留。' : '';
  $('#settings-data').inert = $('#workspace').inert = false;
  $('#retry').hidden = true;
  if (page === 'history') renderHistory();
  render();
}

function reload() {
  refresh().catch(error => {
    $('#retry').hidden = false;
    report('无法载入翻译数据，仍可切换页面和检查更新。' + error);
  });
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
      note.textContent = app.loadError ? '仅本次生效' : app.mode === 'idle' ? '已保存' : '已保存，下次翻译生效';
      target.onchange();
    } else note.textContent = '保存失败，已保留草稿';
    $('#glossary-editor').disabled = false;
  };
}

function showUpdate(available) {
  update = available;
  $('#version').textContent = update ? '有更新' : version;
  $('#update-note').textContent = update ? '发现新版本 v' + update : '已是最新版本 ' + version;
  $('#update').textContent = update ? '安装更新' : '检查更新';
}

async function updateApp(confirmed) {
  const button = $('#update');
  const note = $('#update-note');
  button.disabled = true;
  button.setAttribute('aria-busy', 'true');
  note.textContent = confirmed ? '正在下载更新…' : '正在检查更新…';
  try {
    if (confirmed) await invoke('install_update', { version: confirmed });
    else showUpdate(await invoke('check_update'));
  } catch (err) {
    update = null;
    $('#version').textContent = version;
    button.textContent = '重新检查';
    note.textContent = '更新失败';
    report(err);
  } finally {
    button.removeAttribute('aria-busy');
    button.disabled = false;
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

function initShell() {
  for (const button of document.querySelectorAll('nav button')) button.onclick = () => navigate(button.dataset.page);
  $('#update').onclick = () => {
    if (update && app && app.mode !== 'idle') return report('请在翻译结束后再安装更新。');
    const selected = update;
    if (selected) confirmAction('安装听译 v' + selected + '？', '下载完成后，应用将退出并重新启动。', '安装并重启', () => updateApp(selected));
    else updateApp();
  };
  $('#error button:last-child').onclick = () => { $('#error').hidden = true; };
  $('#retry').onclick = () => {
    $('#error').hidden = true;
    reload();
  };
  listen('navigate', e => navigate(e.payload)).catch(report);
  listen('update-available', e => {
    if (!$('#update').disabled) showUpdate(e.payload);
  }).then(() => invoke('update_info')).then(info => {
    version = 'v' + info.version;
    if ($('#update').disabled) return;
    if (update || info.available) return showUpdate(update || info.available);
    $('#version').textContent = version;
    $('#update-note').textContent = '听译 ' + version + (info.enabled ? ' · 自动检查更新' : ' · 未配置在线更新');
  }).catch(report);
}

async function init() {
  for (const [id, label] of Object.entries(languages)) {
    if (id !== 'auto') {
      $('#source').add(new Option(label, id));
      $('#target').add(new Option(label, id));
    }
  }
  $('#glossary').addEventListener('toggle', initGlossary, { once: true });
  for (const radio of document.querySelectorAll('#models .segments input')) {
    radio.onchange = () => selectModel(radio.name, radio.value);
  }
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

  listen('history-error', e => report(e.payload)).catch(report);
  listen('status', ({ payload }) => {
    if (!app) { reload(); return; }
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
  }).catch(report);
  listen('line', e => {
    const lines = transcripts[app?.mode];
    if (!lines) return;
    const follow = lines.scrollHeight - lines.clientHeight - lines.scrollTop < 50;
    lines.querySelector('.empty')?.remove();
    if (lines === transcripts.live) updateLiveLine(e.payload);
    else appendLine(lines, e.payload);
    if (follow) lines.scrollTop = lines.scrollHeight;
  }).catch(report);
  listen('download-progress', ({ payload }) => {
    if (!downloads.has(payload.id)) return;
    const value = Math.round(payload.progress);
    downloads.set(payload.id, value);
    for (const transfer of document.querySelectorAll('#models .transfer[data-model="' + payload.id + '"]')) {
      transfer.textContent = value + '%';
    }
  }).catch(report);
  await webviewWindow.getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
    if (app?.mode !== 'idle') return;
    $('#drop').classList.toggle('over', payload.type === 'enter' || payload.type === 'over');
    if (payload.type === 'drop' && payload.paths.length) setFile(payload.paths[0]);
  });
}

initShell();
render();
init().catch(report);
reload();
