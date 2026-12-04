// Three-step wizard: 1) order input, 2) review/edit, 3) result. User text is always rendered via textContent.

import { $, api, el, toast } from './ui-helpers.js';

const SIDE_ORDER = ['nha_gai', 'nha_trai', 'chung'];
const state = {
  step: 1,
  files: [],
  previews: new Map(), // File -> object URL
  review: null,
  flagged: {}, // side -> Set(field) still needing attention
  assignments: {},
  selectedSlot: null,
  activeSide: null,
  onlyFlagged: false,
  poolFilter: 'all',
  result: null,
  busy: false,
};


function note(kind, title, items) {
  if (!items?.length) return null;
  return el('div', { class: `note ${kind}` }, [el('h4', { text: title }), el('ul', {}, items.map((i) => (i instanceof Node ? el('li', {}, i) : el('li', { text: i }))))]);
}

// ---------- Progress / busy state ----------
function setBusy(message) {
  state.busy = Boolean(message);
  $('primary').disabled = state.busy;
  $('back').disabled = state.busy;
  const progress = $('progress');
  clearInterval(setBusy.timer);
  progress.className = 'progress';
  if (!message) return progress.replaceChildren();
  const started = Date.now();
  const text = el('span', { text: message });
  progress.replaceChildren(el('span', { class: 'spinner' }), text);
  setBusy.timer = setInterval(() => (text.textContent = `${message} · ${Math.round((Date.now() - started) / 1000)}s`), 1000);
}

function showError(error) {
  setBusy(null);
  const progress = $('progress');
  progress.className = 'progress error';
  progress.textContent = error.message || String(error);
}

// ---------- Step navigation ----------
const PRIMARY_LABEL = { 1: 'Đọc nội dung & chọn ảnh', 2: 'Điền vào Canva', 3: 'Làm đơn mới' };

function goTo(step) {
  state.step = step;
  for (const n of [1, 2, 3]) $(`step-${n}`).hidden = n !== step;
  document.querySelectorAll('.stepper li').forEach((li) => {
    const n = Number(li.dataset.step);
    li.classList.toggle('active', n === step);
    li.classList.toggle('done', n < step);
    if (n === step) li.setAttribute('aria-current', 'step');
    else li.removeAttribute('aria-current');
  });
  $('primary').textContent = PRIMARY_LABEL[step];
  $('back').hidden = step !== 2;
  $('step-label').textContent = `Bước ${step}/3`;
  $('progress').replaceChildren();
  window.scrollTo({ top: 0, behavior: 'smooth' });
}

$('primary').addEventListener('click', () => {
  if (state.busy) return;
  if (state.step === 1) analyze();
  else if (state.step === 2) fill();
  else resetOrder();
});
$('back').addEventListener('click', () => !state.busy && goTo(1));

// ---------- Status ----------
async function loadStatus() {
  const s = await api('/api/status');
  const items = [
    el('span', { class: `pill ${s.canvaConnected ? 'ok' : 'bad'}`, text: s.canvaConnected ? 'Canva đã kết nối' : 'Canva chưa kết nối' }),
    el('span', { class: `pill ${s.geminiConfigured ? 'ok' : 'bad'}`, text: s.geminiConfigured ? 'Gemini sẵn sàng' : 'Thiếu Gemini key' }),
  ];
  if (!s.canvaConfigured) items.push(el('span', { text: 'Thiếu CANVA_CLIENT_ID/SECRET trong .env' }));
  else items.push(el('a', { href: '/oauth/start', text: s.canvaConnected ? 'Kết nối lại' : 'Kết nối Canva' }));
  $('status').replaceChildren(...items);
}

// ---------- Step 1: template ----------
let lastChecked = '';
async function checkTemplate(force = false) {
  const link = $('design-link').value.trim();
  const info = $('template-info');
  if (!link || (!force && link === lastChecked)) return;
  lastChecked = link;
  info.replaceChildren(el('div', { class: 'progress' }, [el('span', { class: 'spinner' }), el('span', { text: 'Đang đọc template…' })]));
  try {
    const t = await api('/api/template/check', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ designLink: link }) });
    const rows =
      t.mode === 'edit'
        ? [
            el('div', { class: 'ti-title' }, [el('span', { text: t.title || 'Template' }), ' ', el('span', { class: 'chip', text: 'AI tự nhận diện' })]),
            el('div', { class: 'ti-meta', text: `${t.pageCount} trang · ${t.textCount} ô chữ · ${t.imageCount} ảnh. Chưa gắn nhãn: AI sẽ tự chọn ô chữ và ảnh cưới mẫu cần thay.` }),
          ]
        : [
            el('div', { class: 'ti-title' }, [el('span', { text: 'Template đã gắn nhãn' }), ' ', el('span', { class: 'chip ok', text: 'Autofill' })]),
            el('div', { class: 'ti-meta', text: `${t.textFields.length} ô chữ · ${t.imageSlots.length} ô ảnh: ${t.textFields.join(', ') || 'không có ô chữ'}` }),
          ];
    info.replaceChildren(...rows, note('warn', 'Cần chú ý', t.warnings) || '');
  } catch (error) {
    lastChecked = '';
    info.replaceChildren(el('div', { class: 'progress error', text: error.message }));
  }
}
$('check-template').addEventListener('click', () => checkTemplate(true));
$('design-link').addEventListener('change', () => checkTemplate());
$('design-link').addEventListener('paste', () => setTimeout(() => checkTemplate(), 0));

// ---------- Step 1: content kind ----------
function updateContentKind() {
  const text = $('content').value;
  const chip = $('content-kind');
  const kinds = [];
  if (/docs\.google\.com\/spreadsheets/.test(text)) kinds.push('Google Sheet form');
  else if (text.trim()) kinds.push('Tin nhắn');
  if (/drive\.google\.com/.test(text)) kinds.push('có link ảnh Drive');
  chip.hidden = !kinds.length;
  chip.textContent = kinds.join(' · ');
}
$('content').addEventListener('input', updateContentKind);

// ---------- Step 1: read a paper invitation (OCR) into the content box ----------
const MAX_CARD_PHOTOS = 6;
const cardOcr = { busy: false, urls: [] };

function clearCardOcr() {
  cardOcr.urls.forEach((url) => URL.revokeObjectURL(url));
  cardOcr.urls = [];
  $('card-ocr-body').replaceChildren();
}

function cardThumbs(files) {
  cardOcr.urls = files.filter((f) => !/\.(heic|heif)$/i.test(f.name)).map((f) => URL.createObjectURL(f));
  return el('div', { class: 'card-ocr-thumbs' }, cardOcr.urls.map((src) => el('a', { href: src, target: '_blank', rel: 'noopener' }, el('img', { src, alt: 'Ảnh thiệp' }))));
}

async function readCards(fileList) {
  const files = [...fileList].filter(isImage).slice(0, MAX_CARD_PHOTOS);
  if (!files.length || cardOcr.busy) return;
  clearCardOcr();
  const body = $('card-ocr-body');
  const thumbs = cardThumbs(files);
  body.replaceChildren(thumbs, el('div', { class: 'progress' }, [el('span', { class: 'spinner' }), el('span', { text: 'Đang đọc thông tin trên thiệp (khoảng 10–30 giây)…' })]));
  cardOcr.busy = true;
  $('add-card').disabled = true;
  const form = new FormData();
  files.forEach((f) => form.append('cards', f, f.name));
  try {
    const { items } = await api('/api/card-ocr', { method: 'POST', body: form });
    renderCardItems(thumbs, items);
  } catch (error) {
    body.replaceChildren(thumbs, el('div', { class: 'progress error', text: error.message }));
  } finally {
    cardOcr.busy = false;
    $('add-card').disabled = false;
  }
}

/** Preview of what the AI read: every item can be unticked before it goes into the content box. */
function renderCardItems(thumbs, items) {
  const body = $('card-ocr-body');
  if (!items.length) {
    return body.replaceChildren(thumbs, el('div', { class: 'note warn' }, [el('h4', { text: 'Không đọc được thông tin nào' }), el('p', { text: 'Ảnh có thể mờ hoặc không phải thiệp cưới. Hãy thử ảnh rõ hơn, hoặc gõ tay vào ô nội dung.' })]));
  }
  const boxes = items.map((item) => el('input', { type: 'checkbox', checked: true }));
  const addButton = el('button', { type: 'button', class: 'btn primary small' });
  const toggleAll = el('button', { type: 'button', class: 'btn ghost small' });
  const refresh = () => {
    const n = boxes.filter((b) => b.checked).length;
    addButton.textContent = `Thêm ${n} mục vào nội dung`;
    addButton.disabled = n === 0;
    toggleAll.textContent = n === boxes.length ? 'Bỏ chọn tất cả' : 'Chọn tất cả';
  };
  boxes.forEach((b) => b.addEventListener('change', refresh));
  toggleAll.addEventListener('click', () => {
    const check = boxes.some((b) => !b.checked);
    boxes.forEach((b) => (b.checked = check));
    refresh();
  });
  addButton.addEventListener('click', () => {
    const lines = items.filter((_, i) => boxes[i].checked).map((item) => `${item.label}: ${item.value}`);
    const current = $('content').value.trimEnd();
    $('content').value = [current, ['Thông tin từ thiệp giấy:', ...lines].join('\n')].filter(Boolean).join('\n\n');
    updateContentKind();
    clearCardOcr();
    toast(`Đã thêm ${lines.length} mục vào nội dung`);
  });
  refresh();
  body.replaceChildren(
    thumbs,
    el('p', { class: 'hint', text: `AI đọc được ${items.length} mục. Bỏ tích mục không muốn dùng, có thể sửa chữ sau khi thêm vào nội dung.` }),
    el('div', { class: 'card-ocr-list' }, items.map((item, i) => el('label', { class: 'card-ocr-item' }, [boxes[i], el('span', { class: 'ocr-label', text: item.label }), el('span', { class: 'ocr-value', text: item.value })]))),
    el('div', { class: 'card-ocr-actions' }, [toggleAll, el('button', { type: 'button', class: 'btn ghost small', text: 'Huỷ', onclick: clearCardOcr }), addButton]),
  );
}

$('add-card').addEventListener('click', () => $('card-photos').click());
$('card-photos').addEventListener('change', (e) => {
  readCards(e.target.files);
  e.target.value = '';
});
const cardZone = $('card-ocr');
cardZone.addEventListener('dragover', (e) => {
  if (![...e.dataTransfer.types].includes('Files')) return;
  e.preventDefault();
  cardZone.classList.add('dragover');
});
cardZone.addEventListener('dragleave', (e) => !cardZone.contains(e.relatedTarget) && cardZone.classList.remove('dragover'));
cardZone.addEventListener('drop', (e) => {
  e.preventDefault();
  cardZone.classList.remove('dragover');
  readCards(e.dataTransfer.files);
});

// ---------- Step 1: photos ----------
const isImage = (f) => f.type.startsWith('image/') || /\.(heic|heif)$/i.test(f.name);

function addFiles(fileList) {
  const known = new Set(state.files.map((f) => `${f.name}:${f.size}`));
  for (const f of [...fileList].filter(isImage)) if (!known.has(`${f.name}:${f.size}`)) state.files.push(f);
  renderPhotoGrid();
}

function removeFile(file) {
  state.files = state.files.filter((f) => f !== file);
  URL.revokeObjectURL(state.previews.get(file));
  state.previews.delete(file);
  renderPhotoGrid();
}

function renderPhotoGrid() {
  const tiles = state.files.map((f) => {
    const isHeic = /\.(heic|heif)$/i.test(f.name);
    if (!isHeic && !state.previews.has(f)) state.previews.set(f, URL.createObjectURL(f));
    return el('div', { class: 'thumb', title: f.name }, [
      isHeic ? el('div', { class: 'file-only', text: f.name }) : el('img', { src: state.previews.get(f), alt: f.name, loading: 'lazy' }),
      isHeic ? null : el('span', { class: 'name', text: f.name }),
      el('button', { type: 'button', class: 'remove', 'aria-label': `Bỏ ảnh ${f.name}`, text: '×', onclick: () => removeFile(f) }),
    ]);
  });
  $('photo-grid').replaceChildren($('add-photos'), ...tiles);
  const count = $('photo-count');
  count.textContent = state.files.length ? `${state.files.length} ảnh` : 'Chưa có ảnh';
  count.className = `chip ${state.files.length ? '' : 'muted'}`;
}

$('add-photos').addEventListener('click', () => $('photos').click());
$('photos').addEventListener('change', (e) => {
  addFiles(e.target.files);
  e.target.value = '';
});
const grid = $('photo-grid');
grid.addEventListener('dragover', (e) => {
  if (![...e.dataTransfer.types].includes('Files')) return;
  e.preventDefault();
  grid.classList.add('dragover');
});
grid.addEventListener('dragleave', (e) => !grid.contains(e.relatedTarget) && grid.classList.remove('dragover'));
grid.addEventListener('drop', (e) => {
  e.preventDefault();
  grid.classList.remove('dragover');
  addFiles(e.dataTransfer.files);
});

// ---------- Step 1 -> 2: analyze ----------
async function analyze() {
  if (!$('design-link').value.trim()) return showError(new Error('Hãy dán link template Canva trước.'));
  if (cardOcr.busy) return showError(new Error('Đang đọc ảnh thiệp, đợi xong rồi bấm lại.'));
  if (!$('content').value.trim() && !state.files.length) return showError(new Error('Hãy dán nội dung khách gửi hoặc thêm ảnh.'));
  const form = new FormData();
  form.append('designLink', $('design-link').value.trim());
  form.append('content', $('content').value);
  form.append('copyMode', document.querySelector('input[name="copyMode"]:checked').value);
  state.files.forEach((f) => form.append('photos', f, f.name));
  setBusy('Đang đọc template, nội dung và chọn ảnh (thường 30–90 giây)');
  try {
    const review = await api('/api/orders', { method: 'POST', body: form });
    setBusy(null);
    state.review = review;
    state.assignments = { ...review.assignment.assignments };
    state.selectedSlot = null;
    state.flagged = Object.fromEntries(review.copies.map((c) => [c.side, new Set(c.missing)]));
    state.activeSide = review.copies[0]?.side ?? null;
    state.poolFilter = 'all';
    goTo(2);
    renderReview();
  } catch (error) {
    showError(error);
  }
}

// ---------- Step 2: review ----------
const photoById = (id) => state.review.photos.find((p) => p.id === id);
const slotOfPhoto = (photoId) => Object.keys(state.assignments).find((slot) => state.assignments[slot] === photoId);
const copyOf = (side) => state.review.copies.find((c) => c.side === side);

function renderReview() {
  const r = state.review;
  $('review-sub').textContent =
    r.mode === 'edit'
      ? 'AI đã tự chọn ô chữ và ảnh cần thay. Tên mỗi ô là chữ mẫu trong template; ô để trống sẽ giữ nguyên chữ mẫu.'
      : 'Sửa chữ nếu cần, bấm vào ô ảnh rồi chọn ảnh khác để đổi.';
  renderTabs();
  renderFields();
  renderSlides();
  renderSideNotes();
}

function renderTabs() {
  const copies = state.review.copies;
  const tabs = $('copy-tabs');
  tabs.hidden = copies.length < 2;
  tabs.replaceChildren(
    ...[...copies]
      .sort((a, b) => SIDE_ORDER.indexOf(a.side) - SIDE_ORDER.indexOf(b.side))
      .map((c) => {
        const flagged = state.flagged[c.side]?.size ?? 0;
        return el('button', { type: 'button', role: 'tab', class: c.side === state.activeSide ? 'active' : '', 'aria-selected': String(c.side === state.activeSide), onclick: () => { state.activeSide = c.side; renderTabs(); renderFields(); } }, [
          el('span', { text: c.label }),
          flagged ? el('span', { class: 'count', text: String(flagged) }) : null,
        ]);
      }),
  );
}

function renderFields() {
  const r = state.review;
  const copy = copyOf(state.activeSide);
  const list = $('field-list');
  if (!copy || !r.textFields.length) return list.replaceChildren(el('div', { class: 'empty-state', text: 'Không có ô chữ nào cần thay.' }));
  const flagged = state.flagged[copy.side];
  const fields = r.textFields.filter((f) => !state.onlyFlagged || flagged.has(f));
  if (!fields.length) return list.replaceChildren(el('div', { class: 'empty-state', text: 'Không còn ô nào cần kiểm tra ở bản này.' }));
  list.replaceChildren(
    ...fields.map((field) => {
      const label = r.fieldLabels?.[field];
      const isFlagged = flagged.has(field);
      const textarea = el('textarea', { rows: '1', 'data-field': field, 'aria-label': label ?? field });
      textarea.value = copy.values[field] ?? '';
      autoSize(textarea);
      textarea.addEventListener('input', () => {
        copy.values[field] = textarea.value;
        autoSize(textarea);
        const nowFlagged = !textarea.value.trim() && copy.missing.includes(field);
        if (nowFlagged !== flagged.has(field)) {
          nowFlagged ? flagged.add(field) : flagged.delete(field);
          wrapper.classList.toggle('flagged', nowFlagged);
          renderTabs();
          renderSideNotes();
        }
      });
      const wrapper = el('div', { class: `field ${isFlagged ? 'flagged' : ''}` }, [
        el('div', { class: 'field-name' }, [
          label ? el('span', { class: 'sample', title: label, text: label }) : el('code', { text: field }),
          isFlagged ? el('span', { class: 'flag', text: 'Cần kiểm tra' }) : null,
        ]),
        textarea,
      ]);
      return wrapper;
    }),
  );
}

function autoSize(textarea) {
  requestAnimationFrame(() => {
    textarea.style.height = 'auto';
    textarea.style.height = `${Math.min(textarea.scrollHeight + 2, 320)}px`;
  });
}

$('only-flagged').addEventListener('change', (e) => {
  state.onlyFlagged = e.target.checked;
  renderFields();
});

function slotTitle(slot, index) {
  const shape = slot.orientation === 'portrait' ? ' · dọc' : slot.orientation === 'landscape' ? ' · ngang' : '';
  return `Ảnh ${index + 1}${shape}`;
}

function renderSlides() {
  const r = state.review;
  const groups = new Map();
  for (const slot of r.imageSlots) {
    const key = slot.conforming ? `${r.mode === 'edit' ? 'Phần' : 'Slide'} ${slot.slide}` : 'Ô ảnh không theo quy ước';
    groups.set(key, [...(groups.get(key) ?? []), slot]);
  }
  const filled = r.imageSlots.filter((s) => state.assignments[s.name]).length;
  $('slot-count').textContent = r.imageSlots.length ? `${filled}/${r.imageSlots.length} ô có ảnh` : 'Không có ô ảnh';

  $('slide-list').replaceChildren(
    ...(r.imageSlots.length
      ? [...groups.entries()].map(([title, slots]) => {
          const themes = [...new Set(slots.map((s) => photoById(state.assignments[s.name])?.theme).filter(Boolean))];
          return el('div', { class: 'slide' }, [
            el('div', { class: 'slide-title' }, [el('span', { text: title }), themes.length ? el('small', { text: themes.join(', ') }) : null]),
            el('div', { class: 'slots' }, slots.map((slot, i) => renderSlot(slot, i))),
          ]);
        })
      : [el('div', { class: 'empty-state', text: 'Template này không có ô ảnh nào để thay.' })]),
  );
  renderPool();
}

/** [distance, mismatch] of a photo in a slot, or null when tone was not measured. */
const toneFit = (slotName, photoId) => state.review.tone?.fit?.[slotName]?.[photoId] ?? null;
const toneReason = (slotName, photoId) => `Mẫu: ${state.review.tone.slots[slotName]} · ảnh này: ${state.review.tone.photos[photoId]}`;
const mismatchedSlots = () => state.review.imageSlots.filter((s) => toneFit(s.name, state.assignments[s.name])?.[1]);

function renderSlot(slot, index) {
  const photo = photoById(state.assignments[slot.name]);
  const fit = photo ? toneFit(slot.name, photo.id) : null;
  const sampleTone = state.review.tone?.slots?.[slot.name];
  const button = el(
    'button',
    {
      type: 'button',
      class: `slot ${slot.orientation === 'landscape' ? 'ngang' : ''} ${state.selectedSlot === slot.name ? 'selected' : ''} ${fit?.[1] ? 'tone-bad' : ''}`,
      title: fit?.[1] ? toneReason(slot.name, photo.id) : sampleTone ? `Mẫu: ${sampleTone}` : slot.name,
      'aria-pressed': String(state.selectedSlot === slot.name),
      onclick: () => {
        state.selectedSlot = state.selectedSlot === slot.name ? null : slot.name;
        renderSlides();
      },
    },
    [
      el('span', { class: 'slot-frame' }, [
        photo ? el('img', { src: photo.thumbUrl, alt: photo.originalName }) : el('span', { class: 'empty', text: 'Trống' }),
        photo
          ? el('span', {
              class: 'remove slot-clear',
              role: 'button',
              'aria-label': 'Bỏ ảnh khỏi ô',
              text: '×',
              onclick: (e) => {
                e.stopPropagation();
                delete state.assignments[slot.name];
                renderSlides();
                renderSideNotes();
              },
            })
          : null,
      ]),
      fit?.[1] ? el('span', { class: 'tone-flag', text: 'Lệch tone' }) : null,
      el('span', { class: 'slot-label', text: slotTitle(slot, index) }),
      sampleTone ? el('span', { class: 'slot-tone', text: `mẫu: ${sampleTone}` }) : null,
    ],
  );
  button.addEventListener('dragover', (e) => {
    e.preventDefault();
    button.classList.add('drop');
  });
  button.addEventListener('dragleave', () => button.classList.remove('drop'));
  button.addEventListener('drop', (e) => {
    e.preventDefault();
    const photoId = e.dataTransfer.getData('text/photo-id');
    if (photoId) placePhoto(photoId, slot.name);
  });
  return button;
}

function renderPool() {
  const target = state.selectedSlot;
  const ranked = target && state.review.tone?.fit?.[target];
  const photos = state.review.photos
    .filter((p) => state.poolFilter === 'all' || !slotOfPhoto(p.id))
    // With a slot selected, the best tone fits come first.
    .sort((a, b) => (ranked ? toneFit(target, a.id)[0] - toneFit(target, b.id)[0] : 0));
  $('pool-hint').textContent = ranked
    ? `Xếp theo độ hợp tone với ô đã chọn (mẫu: ${state.review.tone.slots[target]}). Chấm xanh: hợp tone, chấm đỏ: lệch tone.`
    : state.review.tone ? 'Bấm một ô ảnh để xem ảnh nào hợp tone nhất với ô đó.' : '';
  $('photo-pool').replaceChildren(
    ...(photos.length
      ? photos.map((photo) => {
          const slot = slotOfPhoto(photo.id);
          const fit = ranked ? toneFit(target, photo.id) : null;
          const item = el('button', { type: 'button', class: `pool-photo ${slot ? 'used' : ''}`, draggable: 'true', title: `${photo.originalName} · ${photo.theme} · ${photo.quality}/10${state.review.tone ? ` · ${state.review.tone.photos[photo.id]}` : ''}`, onclick: () => placePhoto(photo.id, state.selectedSlot) }, [
            el('img', { src: photo.thumbUrl, alt: photo.originalName, loading: 'lazy' }),
            slot ? el('span', { class: 'badge', text: 'Đang dùng' }) : null,
            fit ? el('span', { class: `fit ${fit[1] ? 'bad' : 'good'}`, 'aria-label': fit[1] ? 'Lệch tone' : 'Hợp tone' }) : null,
            el('span', { class: 'meta', text: `${photo.theme} · ${photo.quality}/10` }),
          ]);
          item.addEventListener('dragstart', (e) => e.dataTransfer.setData('text/photo-id', photo.id));
          return item;
        })
      : [el('div', { class: 'empty-state', text: 'Mọi ảnh đều đang được dùng.' })]),
  );
}

document.querySelectorAll('[data-pool]').forEach((button) =>
  button.addEventListener('click', () => {
    state.poolFilter = button.dataset.pool;
    document.querySelectorAll('[data-pool]').forEach((b) => b.classList.toggle('active', b === button));
    renderPool();
  }),
);

function placePhoto(photoId, target) {
  if (!target) return toast('Bấm chọn một ô ảnh trước, hoặc kéo ảnh thả vào ô.');
  const previousSlot = slotOfPhoto(photoId);
  const displaced = state.assignments[target];
  state.assignments[target] = photoId;
  if (previousSlot && previousSlot !== target) {
    if (displaced) state.assignments[previousSlot] = displaced;
    else delete state.assignments[previousSlot];
  }
  state.selectedSlot = null;
  renderSlides();
  renderSideNotes();
}

function photoSourceNote(r) {
  const links = (r.photoLinks ?? []).map((url) => el('a', { href: url, target: '_blank', rel: 'noopener', text: url }));
  if (r.photoSource === 'drive') return note('ok', `Đã tự tải ${r.photos.length} ảnh từ Google Drive`, links);
  if (r.photoSource === 'none' && r.imageSlots.length) {
    return note(
      'warn',
      links.length ? 'Chưa có ảnh: link ảnh không tự tải được' : 'Chưa có ảnh nào',
      links.length ? [...links, 'Tải ảnh về, quay lại bước 1 và thêm ảnh.'] : ['Quay lại bước 1 và thêm ảnh khách gửi.'],
    );
  }
  return null;
}

/** Whether the text came from the template's approved map; links to Quản lý mẫu when it did not. */
function templateMapNote(status) {
  const link = (text) => el('a', { href: `/templates.html?id=${encodeURIComponent(state.review.designId ?? '')}`, target: '_blank', text });
  if (status === 'approved') return note('ok', 'Mẫu đã duyệt', ['Chữ được điền theo bản đồ đã duyệt của mẫu này.']);
  if (status === 'stale') return note('warn', 'Mẫu đã đổi, cần duyệt lại', ['Mẫu trong Canva khác lúc duyệt nên AI tự đoán từng ô cho đơn này.', link('Mở Quản lý mẫu')]);
  if (status === 'unapproved') return note('info', 'Mẫu chưa duyệt', ['AI tự đoán từng ô chữ. Duyệt mẫu một lần để các đơn sau điền ổn định hơn.', link('Duyệt mẫu này')]);
  return null;
}

function renderSideNotes() {
  const r = state.review;
  const flaggedCount = Object.values(state.flagged).reduce((n, s) => n + s.size, 0);
  const offTone = mismatchedSlots();
  $('side-notes').replaceChildren(
    ...[
      note('warn', 'Cần hỏi lại khách', r.contentChecks),
      templateMapNote(r.templateMap),
      offTone.length
        ? note('bad', `${offTone.length} ô ảnh lệch tone`, ['Khách không có ảnh đủ hợp tone cho các ô viền đỏ. Bấm ô để xem ảnh hợp nhất, hoặc chỉnh màu trong Canva sau.'])
        : r.tone ? note('ok', 'Ảnh đã hợp tone với thiệp', ['Mọi ô ảnh đều nhận ảnh có tone gần với ảnh mẫu.']) : null,
      flaggedCount ? note('warn', `${flaggedCount} ô cần kiểm tra`, ['Các ô tô vàng vẫn chứa thông tin của mẫu hoặc chưa có dữ liệu. Điền hoặc để trống để giữ chữ mẫu.']) : null,
      photoSourceNote(r),
      note('info', 'Khách gửi nhưng template không có ô', r.unmatched),
      note('warn', 'Cần sửa tay trong Canva', r.warnings),
    ].filter(Boolean),
  );
}

// ---------- Step 2 -> 3: fill ----------
async function fill() {
  const copies = state.review.copies.map((c) => ({ side: c.side, values: c.values }));
  setBusy('Đang tải ảnh lên Canva và tạo thiệp (khoảng 1–3 phút)');
  try {
    state.result = await api(`/api/orders/${state.review.orderId}/fill`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ copies, assignments: state.assignments }) });
    setBusy(null);
    goTo(3);
    renderResult();
  } catch (error) {
    showError(error);
  }
}

// ---------- Step 3: result ----------
function renderResult() {
  const result = state.result;
  const labels = state.review.fieldLabels ?? {};
  $('result-links').replaceChildren(
    ...result.designs.map((d) =>
      el('div', { class: 'result-link' }, [
        el('div', { class: 'rl-body' }, [el('div', { class: 'rl-title', text: d.label }), el('div', { class: 'rl-url', text: d.editUrl })]),
        el('button', {
          type: 'button',
          class: 'btn ghost small',
          text: 'Sao chép',
          onclick: async () => {
            await navigator.clipboard.writeText(d.editUrl).catch(() => undefined);
            toast('Đã sao chép link');
          },
        }),
        el('a', { class: 'btn primary small', href: d.editUrl, target: '_blank', rel: 'noopener', text: 'Mở trong Canva' }),
      ]),
    ),
  );
  const short = (text) => (text.length > 70 ? `${text.slice(0, 70)}…` : text);
  const missing = result.designs.filter((d) => d.missing.length).map((d) => `${d.label}: ${d.missing.map((f) => short(labels[f] ?? f)).join(' · ')}`);
  const unused = result.unusedPhotos.length
    ? el('details', { class: 'note info' }, [
        el('summary', { text: `${result.unusedPhotos.length} ảnh không dùng` }),
        el('div', { class: 'unused-grid' }, result.unusedPhotos.map((p) => el('img', { src: p.thumbUrl, alt: p.name, title: p.name, loading: 'lazy' }))),
      ])
    : null;
  $('result-notes').replaceChildren(
    ...[
      note('warn', 'Cần hỏi lại khách', result.contentChecks),
      note('bad', 'Kiểm tra chữ sau khi điền: cần xem lại trong Canva', result.textIssues),
      result.textIssues && !result.textIssues.length ? note('ok', 'Đã kiểm tra chữ sau khi điền', ['Mọi ô đã điền đúng, không ô nào dài hơn chữ mẫu.']) : null,
      note('bad', 'Ảnh lệch tone với thiệp (chỉnh tay trong Canva nếu cần)', result.toneMismatch),
      note('warn', 'Ô vẫn giữ chữ mẫu, sửa tay trong Canva', missing),
      note('warn', 'Cần sửa tay trong Canva', result.warnings),
      note('info', 'Khách gửi nhưng template không có ô', result.unmatched),
      note('info', 'Ô ảnh để trống (giữ ảnh mẫu)', result.emptySlots),
      unused,
    ].filter(Boolean),
  );
}

function resetOrder() {
  for (const url of state.previews.values()) URL.revokeObjectURL(url);
  Object.assign(state, { files: [], previews: new Map(), review: null, result: null, assignments: {}, selectedSlot: null, flagged: {} });
  $('content').value = '';
  clearCardOcr();
  updateContentKind();
  renderPhotoGrid();
  goTo(1);
}

goTo(1);
renderPhotoGrid();
loadStatus().catch((error) => ($('status').textContent = error.message));
