// Quản lý mẫu: AI proposes a text map per template, the user corrects and approves it once.
// User and template text is always rendered via textContent.
import { $, api, el, toast } from './ui-helpers.js';

const ACTIONS = [
  ['fill', 'Điền theo khuôn'],
  ['keep', 'Giữ nguyên'],
  ['ai', 'AI viết lại mỗi đơn'],
  ['manual', 'Sửa tay mỗi đơn'],
];
const STATUS = { approved: ['Đã duyệt', 'ok'], draft: ['Bản nháp', ''] };
const state = { meta: null, map: null, checks: [], onlyActive: true, busy: false };

function statusChip(status) {
  const [text, cls] = STATUS[status] ?? ['?', 'muted'];
  return el('span', { class: `chip ${cls}`, text });
}

async function loadList() {
  const { meta, templates } = await api('/api/templates');
  state.meta = meta;
  $('tpl-count').textContent = `${templates.filter((t) => t.status === 'approved').length}/${templates.length} đã duyệt`;
  $('tpl-list').replaceChildren(
    ...(templates.length
      ? templates.map((t) =>
          el('div', { class: 'tpl-row' }, [
            el('div', { class: 'tpl-row-main' }, [el('strong', { text: t.title }), el('small', { text: `${t.fillCount} ô điền theo khuôn · ${t.boxCount} ô chữ · ${t.designId}` })]),
            statusChip(t.status),
            el('button', { type: 'button', class: 'btn ghost small', text: 'Mở', onclick: () => openMap(t.designId) }),
          ]),
        )
      : [el('p', { class: 'hint', text: 'Chưa có mẫu nào. Dán link template ở trên rồi bấm "AI đề xuất".' })]),
  );
}

async function openMap(designId) {
  showMap(await api(`/api/templates/${encodeURIComponent(designId)}`));
  // Checking whether the template changed needs a Canva read; do it after the map is on screen.
  api(`/api/templates/${encodeURIComponent(designId)}?check=1`).then((view) => {
    if (state.map?.designId === designId) {
      state.map.stale = view.stale;
      renderBanner();
    }
  }).catch(() => undefined);
}

function showMap(view) {
  const { checks, ...map } = view;
  state.map = map;
  state.checks = checks;
  $('tpl-editor').hidden = false;
  $('tpl-title').textContent = map.title;
  $('tpl-status').replaceWith(Object.assign(statusChip(map.status), { id: 'tpl-status' }));
  renderBanner();
  renderSampleValues();
  renderBoxes();
  $('tpl-editor').scrollIntoView({ behavior: 'smooth', block: 'start' });
}

function renderBanner() {
  const m = state.map;
  const items = [];
  if (m.stale) items.push(el('div', { class: 'note bad' }, [el('h4', { text: 'Mẫu trong Canva đã thay đổi' }), el('p', { text: 'Ô chữ của mẫu khác với lúc lập bản đồ. Các đơn đang dùng cách cũ (AI tự đoán). Bấm "AI đề xuất" lại với link mẫu này rồi duyệt.' })]));
  else if (m.status !== 'approved') items.push(el('div', { class: 'note warn' }, [el('h4', { text: 'Chưa duyệt' }), el('p', { text: 'Đơn dùng mẫu này vẫn để AI tự đoán từng ô cho tới khi bạn bấm "Duyệt bản đồ".' })]));
  $('tpl-banner').replaceChildren(...items);
}

function renderSampleValues() {
  const fields = state.meta.fields;
  $('tpl-sample-values').replaceChildren(
    ...Object.entries(fields).map(([f, label]) =>
      el('label', { class: 'tpl-sample' }, [
        el('span', { text: label }),
        el('input', {
          type: 'text',
          value: state.map.sampleValues[f] ?? '',
          placeholder: f.endsWith('_solar_date') ? 'YYYY-MM-DD' : '',
          oninput: (e) => {
            state.map.sampleValues[f] = e.target.value;
            recheckAll();
          },
        }),
      ]),
    ),
  );
}

/** Inserts "{field}" at the cursor of a pattern textarea. */
function insertAtCursor(textarea, snippet) {
  const { selectionStart: a, selectionEnd: b, value } = textarea;
  textarea.value = value.slice(0, a) + snippet + value.slice(b);
  textarea.selectionStart = textarea.selectionEnd = a + snippet.length;
  textarea.focus();
  textarea.dispatchEvent(new Event('input'));
}

function checkLine(check) {
  if (!check) return null;
  const parts = [];
  if (check.problems.length) parts.push(el('span', { class: 'tpl-bad', text: `✗ ${check.problems.join(' ')}` }));
  else if (check.reproduces) parts.push(el('span', { class: 'tpl-ok', text: '✓ Dựng lại đúng chữ mẫu' }));
  else parts.push(el('span', { class: 'tpl-warn', text: '△ Chưa dựng lại được chữ mẫu: kiểm tra khuôn hoặc thông tin cặp mẫu' }));
  for (const n of check.notes ?? []) parts.push(el('span', { class: 'tpl-warn', text: `△ ${n}` }));
  if (check.demo !== null) parts.push(el('span', { class: 'tpl-demo', text: `Ví dụ: ${check.demo}` }));
  return el('div', { class: 'tpl-check' }, parts);
}

const timers = new Map();
function recheck(i) {
  clearTimeout(timers.get(i));
  timers.set(i, setTimeout(async () => {
    const box = state.map.boxes[i];
    if (box.action !== 'fill') return;
    state.checks[i] = await api('/api/templates/check-box', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ pattern: box.pattern ?? '', sample: box.sample, sampleValues: state.map.sampleValues }),
    }).catch(() => state.checks[i]);
    document.querySelector(`[data-box="${i}"] .tpl-check-slot`)?.replaceChildren(checkLine(state.checks[i]) ?? '');
    renderSummary();
  }, 250));
}
const recheckAll = () => state.map.boxes.forEach((b, i) => b.action === 'fill' && recheck(i));

function renderSummary() {
  const boxes = state.map.boxes;
  const count = (a) => boxes.filter((b) => b.action === a).length;
  const bad = boxes.filter((b, i) => b.action === 'fill' && state.checks[i] && (!state.checks[i].reproduces || state.checks[i].notes?.length)).length;
  $('tpl-summary').textContent = `${count('fill')} điền theo khuôn · ${count('ai')} AI viết lại · ${count('manual')} sửa tay · ${count('keep')} giữ nguyên${bad ? ` · ${bad} ô cần xem lại` : ''}`;
}

function fieldPicker(textarea) {
  const options = [['', '+ Chèn trường…']];
  for (const [f, label] of Object.entries({ ...state.meta.fields, ...state.meta.computedFields })) {
    options.push([`{${f}}`, label]);
    if (/_name$/.test(f) && f !== 'ceremony_name') options.push([`{${f}|last2}`, `${label} · tên gọi 2 chữ`], [`{${f}|last1}`, `${label} · tên gọi 1 chữ`]);
    if (f.endsWith('_solar_date')) options.push([`{${f}|weekday}`, `${label} · thứ`], [`{${f}|lunar}`, `${label} · ngày âm đầy đủ`], [`{${f}|lunar_dm}`, `${label} · ngày/tháng âm`]);
  }
  return el('select', {
    class: 'tpl-picker',
    'aria-label': 'Chèn trường vào khuôn',
    onchange: (e) => {
      if (e.target.value) insertAtCursor(textarea, e.target.value);
      e.target.value = '';
    },
  }, options.map(([v, t]) => el('option', { value: v, text: t })));
}

function renderBox(box, i) {
  const pattern = el('textarea', {
    class: 'tpl-pattern',
    rows: Math.min(4, (box.pattern ?? box.sample).split('\n').length + 1),
    'aria-label': 'Khuôn chữ',
    oninput: (e) => {
      box.pattern = e.target.value;
      recheck(i);
    },
  });
  pattern.value = box.pattern ?? box.sample;
  const select = el('select', {
    'aria-label': 'Cách xử lý ô',
    onchange: (e) => {
      box.action = e.target.value;
      if (box.action === 'fill' && box.pattern === undefined) box.pattern = box.sample;
      renderBoxes();
      if (box.action === 'fill') recheck(i);
    },
  }, ACTIONS.map(([v, t]) => el('option', { value: v, text: t, selected: v === box.action })));
  return el('div', { class: `tpl-box action-${box.action}`, 'data-box': String(i) }, [
    el('div', { class: 'tpl-sample-text' }, [el('small', { text: `Trang ${box.page}` }), el('p', { text: box.sample })]),
    el('div', { class: 'tpl-box-edit' }, [
      select,
      box.action === 'fill' ? el('div', { class: 'tpl-pattern-wrap' }, [pattern, fieldPicker(pattern)]) : null,
      box.action === 'fill' ? el('div', { class: 'tpl-check-slot' }, [checkLine(state.checks[i])]) : null,
      box.action === 'ai' ? el('p', { class: 'hint', text: 'Mỗi đơn, AI viết lại ô này từ nội dung khách theo kiểu của chữ mẫu.' }) : null,
      box.action === 'manual' ? el('p', { class: 'hint', text: 'Mỗi đơn, ô này được đánh dấu để bạn sửa tay.' }) : null,
    ]),
  ]);
}

function renderBoxes() {
  const items = state.map.boxes.map((b, i) => [b, i]).filter(([b]) => !state.onlyActive || b.action !== 'keep');
  $('tpl-boxes').replaceChildren(...items.map(([b, i]) => renderBox(b, i)));
  renderSummary();
}

async function save(approve) {
  if (state.busy) return;
  if (approve) {
    const unchecked = state.map.boxes.filter((b, i) => b.action === 'fill' && state.checks[i] && !state.checks[i].reproduces).length;
    if (unchecked && !confirm(`Còn ${unchecked} ô chưa dựng lại được chữ mẫu (đánh dấu △/✗). Vẫn duyệt bản đồ?`)) return;
  }
  state.busy = true;
  const button = approve ? $('tpl-approve') : $('tpl-save');
  const label = button.textContent;
  button.disabled = true;
  button.textContent = approve ? 'Đang kiểm tra mẫu…' : 'Đang lưu…';
  try {
    const m = state.map;
    const view = await api(`/api/templates/${encodeURIComponent(m.designId)}`, {
      method: 'PUT',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ boxes: m.boxes.map(({ elementId, action, pattern }) => ({ elementId, action, pattern })), sampleValues: m.sampleValues, approve }),
    });
    showMap(view);
    toast(approve ? 'Đã duyệt bản đồ. Đơn mới dùng mẫu này sẽ điền theo bản đồ.' : 'Đã lưu nháp.');
    await loadList();
  } catch (error) {
    toast(error.message);
  } finally {
    state.busy = false;
    button.disabled = false;
    button.textContent = label;
  }
}

async function propose() {
  const link = $('tpl-link').value.trim();
  if (!link) return toast('Dán link template trước.');
  const button = $('tpl-propose');
  button.disabled = true;
  button.textContent = 'AI đang đọc mẫu…';
  try {
    showMap(await api('/api/templates/propose', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ designLink: link }) }));
    await loadList();
  } catch (error) {
    toast(error.message);
  } finally {
    button.disabled = false;
    button.textContent = 'AI đề xuất';
  }
}

$('tpl-propose').addEventListener('click', propose);
$('tpl-save').addEventListener('click', () => save(false));
$('tpl-approve').addEventListener('click', () => save(true));
$('tpl-only-active').addEventListener('change', (e) => {
  state.onlyActive = e.target.checked;
  renderBoxes();
});
loadList().catch((error) => toast(error.message));
const wanted = new URLSearchParams(location.search).get('id');
if (wanted) openMap(wanted).catch((error) => toast(error.message));
