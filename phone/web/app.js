'use strict';
// Everything from the computer goes in as text, never as HTML.
const $ = s => document.querySelector(s);
const cards = $('#cards'), live = $('#live'), snack = $('#snack'), tabs = $('#tabs'), title = $('h1');
let data = null, seen = 0, open = '', sure = '', busy = false, timer = 0, snackTimer = 0;
let day = -1, got = null, shot = null;   // the day tapped on the map, the shelf file on the phone, the picture on show

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function ago(t) {
  const m = Math.max(0, Math.floor((Date.now() / 1000 - t) / 60));
  return m < 1 ? 'now' : m < 60 ? m + 'm' : m < 1440 ? Math.floor(m / 60) + 'h' : Math.floor(m / 1440) + 'd';
}

function until(t) {
  const d = new Date(t * 1000), day = d.toDateString() === new Date().toDateString() ? '' : d.toLocaleDateString([], { weekday: 'short' }) + ' ';
  return day + d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }).replace(':00', '');
}

// ---- talking to the computer. The helper writes Mac or PC where {{PC}} stands
async function call(path, body) {
  const stop = new AbortController(), t = setTimeout(() => stop.abort(), 8000);
  try {
    const r = await fetch(path, body
      ? { method: 'POST', keepalive: true, headers: { 'Content-Type': 'application/json', 'X-Notch': '1' }, body: JSON.stringify(body), signal: stop.signal }
      : { cache: 'no-store', signal: stop.signal });
    const j = await r.json();
    if (!r.ok) throw Object.assign(new Error(j.error || 'That did not work'), { told: true });
    return j;
  } finally { clearTimeout(t); }
}

async function refresh() {
  clearTimeout(timer);
  if (document.hidden) return;
  if (!busy) {
    busy = true;
    try {
      data = await call('/api/state');
      seen = Date.now();
      // What was copied is never saved on the phone
      try { localStorage.setItem('last', JSON.stringify({ seen, data: { ...data, clips: undefined } })); } catch { }
      status(true);
    } catch (e) { status(false, e.told && e.message); }
    busy = false;
    draw();
  }
  clearTimeout(timer);
  timer = setTimeout(refresh, 4000);
}

function status(ok, why) {
  document.body.classList.toggle('offline', !ok);
  live.className = ok ? 'on' : 'off';
  live.textContent = ok ? 'Live' : why || (seen ? '{{PC}} not reachable, from ' + until(seen / 1000) : '{{PC}} not reachable');
}

async function act(path, body) {
  try {
    const r = await call(path, body);
    say(r.msg, r.undo);
  } catch (e) { say(e.told ? e.message : 'No answer from the {{PC}}, check before you try again'); }
  refresh();
}

function say(msg, token) {
  clearTimeout(snackTimer);
  snack.firstElementChild.textContent = msg;
  const b = snack.lastElementChild;
  b.hidden = !token;
  b.onclick = () => { snack.hidden = true; act('/api/undo', { token }); };
  snack.hidden = false;
  snackTimer = setTimeout(() => { snack.hidden = true; }, 6000);
}

// ---- drawing
function box(title, count) {
  const b = el('section', 'box');
  if (title) {
    const h = el('h2', '', title);
    h.append(el('span', '', count));
    b.append(h);
  }
  return b;
}

function pill(text, cls, tap) {
  const b = el('button', 'pill ' + cls, text);
  b.type = 'button';
  b.onclick = tap;
  return b;
}

function link(text, href, cls, tap) {
  const a = el('a', 'pill ' + cls, text);
  a.href = href;
  if (tap) a.addEventListener('click', tap);
  return a;
}

function row(key, r) {
  const d = el('div', 'item' + (r.done ? ' done' : '') + (open === key ? ' open' : ''));
  const h = el('button', 'head'), w = el('span', 'words');
  h.type = 'button';
  h.setAttribute('aria-expanded', open === key);
  w.append(el('b', '', r.title));
  if (r.sub) w.append(el('small', '', r.sub));
  if (r.color) {
    const dot = el('span', 'dot');
    dot.style.setProperty('--c', r.color);
    h.append(dot);
  }
  const side = el('span', 'side ' + (r.tone || ''), r.side || '');
  if (r.size) side.append(el('small', r.size[1], r.size[0]));
  h.append(w, side);
  h.onclick = () => { open = open === key ? '' : key; sure = ''; draw(true); };
  const more = el('div', 'more');
  if (open === key) more.append(...r.more());
  if (r.dim) d.className += ' faded';
  if (r.quick) { d.className += ' quick'; d.append(h, r.quick, more); } else d.append(h, more);
  return d;
}

function pills(...all) {
  const p = el('div', 'pills');
  p.append(...all.filter(Boolean));
  return p;
}

function todo(title, list) {
  if (!list.length) return null;
  const b = box(title, list.length);
  for (const i of list) {
    b.append(row(i.id, {
      title: i.what, sub: i.area, color: i.color, done: i.done, side: i.done ? 'Ticked' : i.when, tone: i.late ? 'red' : '',
      more: () => [
        ...(i.ctx ? [el('p', '', i.ctx)] : []),
        pills(link('Start in T3', i.link, 'main'),
          pill(i.done ? 'Clear' : 'Done', 'needs-pc', () => act('/api/do', { what: 'tick', id: i.id })),
          pill('Tomorrow', 'needs-pc', () => act('/api/do', { what: 'snooze', id: i.id })))],
    }));
  }
  return b;
}

const WORD = { needs: ['Needs you', 'red'], failed: ['Failed', 'red'], quiet: ['Quiet', 'yellow'], working: ['Working', 'green'], done: ['Done', ''] };

// How full the chat is, yellow from 120K and red from 150K, as on the notch
function room(n) {
  return n > 0 && [Math.round(n / 1000) + 'K', n >= 150000 ? 'red' : n >= 120000 ? 'yellow' : ''];
}

function chats(list) {
  const b = box('Chats', list.length || '');
  if (!list.length) b.append(el('p', 'none', 'No open chats'));
  for (const c of list) {
    const [word, tone] = WORD[c.status] || ['Idle', ''];
    b.append(row('chat ' + (c.link || c.name + c.area), {
      title: c.name, sub: c.task, color: c.color, side: word + ' ' + ago(c.t), tone, size: room(c.size),
      more: () => [el('p', '', [c.area, 'last update ' + (ago(c.t) === 'now' ? 'just now' : ago(c.t) + ' ago')].filter(Boolean).join(', ')),
        c.size > 0 && el('p', '', Math.round(c.size / 1000) + 'K tokens in the context window' + (c.size >= 150000 ? ', time to compact' : '')),
        c.link ? pills(link('Open in T3', c.link, 'main')) : el('p', '', 'This one runs on the {{PC}}, not in T3')].filter(Boolean),
    }));
  }
  return b;
}

async function copy(text) {
  try { await navigator.clipboard.writeText(text); say('Copied, it stays here'); } catch { say('The phone blocked the copy, select the text above'); }
}

// Only this takes a card away, and only on a second tap. A phone is easy to touch by mistake.
function clear(id) {
  if (sure !== id) return pill('Clear', 'needs-pc apart', () => {
    sure = id; draw(true);
    setTimeout(() => { if (sure === id) { sure = ''; draw(true); } }, 4000);
  });
  return pill('Tap again to clear', 'needs-pc apart sure', () => { sure = ''; draw(true); return act('/api/do', { what: 'take', id }); });
}

function handoffs(list) {
  if (!list.length) return null;
  const b = box('Handoffs', list.length);
  for (const h of list) {
    b.append(row(h.id, {
      title: h.title, sub: h.area, color: h.color, side: ago(h.t),
      more: () => [el('pre', '', h.text), pills(
        link('Start in T3', h.link, 'main'),
        pill('Copy', '', () => copy(h.text)),
        clear(h.id))],
    }));
  }
  return b;
}

function top(event) {
  if (!event) return null;
  const b = box(), n = el('div', 'next');
  n.append(el('b', '', event.title), el('small', '', event.when));
  b.append(n);
  return b;
}

// ---- usage. One graph for both accounts, their bars under it, then the computer. Drawn as on the notch.
function draws(parent, tag, attrs, color) {
  const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  if (color) e.style.setProperty('--c', color);
  parent.append(e);
  return e;
}

function graph(list) {
  const W = 300, H = 84, x = v => +(Math.min(1, Math.max(0, v)) * W).toFixed(1), y = v => +(4 + (1 - Math.min(100, Math.max(0, v)) / 100) * (H - 8)).toFixed(1);
  const g = el('div', 'graph'), head = el('div', 'legend'), scale = el('div', 'scale');
  head.append(el('span', '', 'Week so far'), el('span', 'even', 'even pace'));
  for (const v of ['100%', '50%', '0%']) scale.append(el('span', '', v));
  g.append(head);
  const svg = draws(g, 'svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': 'Week so far, ' + list.map(a => a.name + ' ' + (a.week === undefined ? 'has reset' : Math.round(a.week) + '%')).join(', ') });
  for (const v of [0, 50, 100]) draws(svg, 'line', { class: 'grid', x1: 0, x2: W, y1: y(v), y2: y(v) });
  draws(svg, 'line', { class: 'pace', x1: 0, y1: y(0), x2: W, y2: y(100) });
  for (const a of list) {
    const line = a.line || [], last = line[line.length - 1];
    if (!last) continue;
    // a week begins at 0%, so a line that was recorded later starts there too
    const pts = (line[0][0] > 0 ? [[0, 0]] : []).concat(line).map(p => x(p[0]) + ',' + y(p[1]));
    draws(svg, 'polygon', { class: 'under', points: [x(line[0][0] > 0 ? 0 : line[0][0]) + ',' + y(0), ...pts, x(last[0]) + ',' + y(0)].join(' ') }, a.color);
    if (a.ahead) draws(svg, 'line', { class: 'ahead', x1: x(last[0]), y1: y(last[1]), x2: x(a.ahead[0]), y2: y(a.ahead[1]) }, a.color);
    draws(svg, 'polyline', { class: 'line', points: pts.join(' ') }, a.color);
    draws(svg, 'circle', { class: 'end', cx: x(last[0]), cy: y(last[1]), r: 3 }, a.color);
  }
  g.append(scale);
  return g;
}

function account(a) {
  const d = el('div', 'acc' + (a.old ? ' old' : '')), h = el('div', 'who'), dot = el('span', 'dot');
  d.style.setProperty('--c', a.color || '#2563eb');
  h.append(dot, el('b', '', a.name === 'Session' ? 'Claude' : a.name));
  if (typeof a.over === 'number') {         // never green over a week that runs out
    h.append(el('em', a.over > 0 || a.week_out ? 'yellow' : 'green', a.over ? Math.abs(a.over) + '% ' + (a.over > 0 ? 'over' : 'under') : 'on pace'));
  }
  d.append(h);
  for (const [name, pct, reset, out, len] of [['Session', a.pct, a.reset, a.out, 5], ['Week', a.week, a.week_reset, a.week_out, 168]]) {
    const gone = pct === undefined, bar = el('div', 'bar'), i = el('i');
    i.style.width = Math.min(100, pct || 0) + '%';
    bar.append(i);
    if (reset) {
      const tick = el('u');
      tick.style.left = Math.min(1, Math.max(0, 1 - (reset - Date.now() / 1000) / 3600 / len)) * 100 + '%';
      bar.append(tick);
    }
    d.append(el('b', 'pct' + (!gone && !a.old && pct >= 80 ? ' yellow' : ''), gone ? name : name + ' ' + Math.round(pct) + '%'), bar,
      el('small', out && !gone && !a.old ? 'yellow' : '', gone ? 'has reset' : a.old ? 'From ' + until(a.t) : out ? 'Out ' + until(out) : reset ? 'Resets ' + until(reset) : 'Not started'));
  }
  return d;
}

const gauges = el('div', 'gauges');         // kept, so the busy numbers never redraw the page under a finger
function busyPc(pc) {
  const of = ([used, all]) => all > 0 ? [used / all, used + '/' + all + ' GB'] : null;
  gauges.replaceChildren(...(pc ? [['CPU', typeof pc.cpu === 'number' ? [pc.cpu / 100, pc.cpu + '%'] : null], ['Memory', of(pc.memory)], ['Disk', of(pc.disk)]] : []).map(([name, got]) => {
    const d = el('div', got && got[0] >= 0.9 ? 'full' : ''), h = el('div'), bar = el('div', 'bar'), i = el('i');
    h.append(el('small', '', name), el('b', '', got ? got[1] : ''));
    i.style.width = got ? Math.min(100, got[0] * 100) + '%' : '0';
    bar.append(i);
    d.append(h, bar);
    return d;
  }));
}

function use(list) {
  const b = box();
  if (list && list.length) {
    const two = el('div', 'accs');
    two.append(...list.map(account));
    b.append(graph(list), two);
  }
  b.append(gauges);
  return list && list.length || data.pc ? b : null;
}

// ---- numbers, written the way the notch writes them
function brief(n) {
  for (const [size, mark, two] of [[1e9, 'B', true], [1e6, 'M'], [1e3, 'K']]) {
    if (n >= size) return (n / size).toFixed(two && n < 10 * size ? 2 : n < 100 * size ? 1 : 0) + mark;
  }
  return String(Math.round(n));
}

const money = n => n >= 10000 ? '$' + (n / 1000).toFixed(1) + 'K' : '$' + Math.round(n).toLocaleString('en-US');

function hours(s) {
  const h = s / 3600;
  return h >= 10 ? Math.round(h) + 'h' : h >= 1 ? h.toFixed(1).replace('.0', '') + 'h' : Math.floor(s / 60) + 'm';
}

function bytes(n) {
  return n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB';
}

function plus(iso, n) {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, m - 1, d + n);
}

const date = (d, week) => d.toLocaleDateString('en-US', { ...(week && { weekday: 'short' }), month: 'short', day: 'numeric' }).replace(',', '');

// ---- tokens
function tokens(t) {
  if (!t) return null;
  const b = box('Tokens all time', ''), big = el('div', 'big'), by = el('span', 'by');
  by.append(el('b', '', brief(t.written)), el('small', '', 'written by Claude'));
  big.append(el('strong', '', t.all.toLocaleString('en-US')), by);

  const map = el('div', 'map'), names = el('div', 'months'), days = el('div', 'days'), heat = el('div', 'heat');
  for (const [col, name] of t.months) {
    const m = el('span', '', name);
    m.style.gridColumn = (col + 1) + ' / -1';
    names.append(m);
  }
  for (const d of ['M', '', 'W', '', 'F', '', '']) days.append(el('span', '', d));
  t.cells.forEach(([, level], i) => heat.append(el('i', 'h' + level + (i === t.at ? ' now' : '') + (i === day ? ' pick' : ''))));
  heat.setAttribute('role', 'img');
  heat.setAttribute('aria-label', 'Tokens per day, ' + brief(t.average) + ' a day');
  heat.onclick = e => {           // the squares are small, so the tap finds the day under it
    const r = heat.getBoundingClientRect(), cols = t.cells.length / 7;
    const at = (v, from, size, n) => Math.min(n - 1, Math.max(0, Math.floor((v - from) / size * n)));
    const i = at(e.clientX, r.left, r.width, cols) * 7 + at(e.clientY, r.top, r.height, 7);
    day = i === day || i > t.at ? -1 : i;
    draw(true);
  };
  map.append(names, days, heat);

  const cap = el('div', 'cap');
  cap.append(day >= 0 && t.cells[day] ? el('b', '', date(plus(t.start, day), true) + '   ' + brief(t.cells[day][0]) + ' tokens')
    : el('span', '', 'Best ' + date(plus(t.best[0], 0)) + ', ' + brief(t.best[1])));
  if (t.average) cap.append(el('span', '', brief(t.average) + ' a day' + (t.streak > 1 ? ', ' + t.streak + ' days in a row' : '')));

  const tiles = el('div', 'tiles'), up = t.last > 0 && (t.week - t.last) / t.last * 100;
  for (const [name, v] of [['Today', brief(t.today)], ['This week', brief(t.week)], ['This month', brief(t.month)], ['API value', money(t.cost)]]) {
    const d = el('div'), n = el('b', '', v);
    if (name === 'This week' && up !== false) n.append(el('em', up >= 0 ? 'green' : 'red', (up >= 0 ? '▲' : '▼') + Math.abs(up).toFixed(0) + '%'));
    d.append(el('small', '', name), n);
    tiles.append(d);
  }
  b.append(big, map, cap, tiles);
  return b;
}

// ---- screen time
function week(w) {
  const b = box('Screen time this week', '');
  if (!w || !w.total) { b.append(el('p', 'none', 'Counting starts now, away time skipped')); return b; }
  const big = el('div', 'big'), by = el('span', 'by'), more = w.total - w.last;
  by.append(el('b', '', hours(w.own) + ' on your areas'));
  if (w.last > 0) by.append(el('small', '', (more < 0 ? '-' : '+') + hours(Math.abs(more)) + ' on last week'));
  big.append(el('strong', '', hours(w.total)), by);

  const bars = el('div', 'bars'), sums = w.days.map(d => d.reduce((x, y) => x + y, 0)), top = Math.max(3600, ...sums);
  w.days.forEach((d, i) => {
    const one = el('div', i === w.at ? 'now' : ''), pile = el('div', 'pile');
    d.forEach((s, k) => {
      if (s <= 0) return;
      const part = el('i');
      part.style.height = s / top * 100 + '%';
      part.style.setProperty('--c', w.areas[k][1]);
      pile.append(part);
    });
    one.append(el('small', '', sums[i] >= 60 ? hours(sums[i]) : ''), pile, el('span', '', 'MTWTFSS'[i]));
    bars.append(one);
  });
  const key = el('div', 'key');
  for (const [name, color, s] of w.areas.filter(a => a[2] >= 60).slice(0, 6)) {
    const d = el('div'), dot = el('span', 'dot');
    dot.style.setProperty('--c', color);
    d.append(dot, el('span', '', name), el('b', '', hours(s)));
    key.append(d);
  }
  b.append(big, bars, key);
  return b;
}

// ---- shelf
async function fetchFile(f) {
  got = { id: f.id };
  draw(true);
  try {
    const r = await fetch('/api/file/' + f.id, { cache: 'no-store' });
    if (!r.ok) throw Object.assign(new Error((await r.json()).error), { told: true });
    const file = new File([await r.blob()], f.name, { type: f.kind });
    if (got && got.id === f.id) got.file = file;
  } catch (e) {
    if (got && got.id === f.id) got = null;
    say(e.told ? e.message : 'The file did not arrive, try again');
  }
  draw(true);
}

// The iPhone only opens its share sheet straight from a tap, so getting and sharing are two taps
async function share(file) {
  if (navigator.canShare && navigator.canShare({ files: [file] })) {
    try { await navigator.share({ files: [file] }); return; } catch (e) { if (e.name === 'AbortError') return; }
  }
  const a = el('a'), url = URL.createObjectURL(file);
  a.href = url;
  a.download = file.name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}

function shelf(list) {
  const b = box('Shelf', list.length || '');
  if (!list.length) b.append(el('p', 'none', 'Drop a file on the notch and get it here'));
  for (const f of list) {
    const mine = got && got.id === f.id, why = f.missing ? 'Moved or gone' : f.folder ? 'A folder, it stays on the {{PC}}' : f.big ? 'Over 200 MB, too big for the phone' : '';
    b.append(row('shelf ' + f.id, {
      title: f.name, sub: why || bytes(f.size), done: false,
      quick: why ? null : mine && got.file ? pill('Share or save', 'main', () => share(got.file))
        : mine ? pill('Getting it', 'wait', () => { }) : pill('Get', 'needs-pc', () => fetchFile(f)),
      more: () => [pills(pill('Take off the shelf', 'needs-pc', () => act('/api/do', { what: 'unshelf', id: f.id })))], dim: f.missing,
    }));
  }
  return b;
}

// ---- clipboard
async function copyClip(c) {
  try {
    if (c.text !== undefined) await navigator.clipboard.writeText(c.text);
    else {
      const kind = c.picture ? 'image/png' : 'text/plain';
      const load = fetch('/api/clip/' + c.id, { cache: 'no-store' }).then(async r => {
        if (!r.ok) throw new Error('gone');
        return c.picture ? r.blob() : new Blob([await r.text()], { type: kind });
      });
      load.catch(() => { });
      // The iPhone allows a copy only in the tap itself, so it gets the promise and waits for it
      await navigator.clipboard.write([new ClipboardItem({ [kind]: load })]);
    }
    say('Copied to the phone');
  } catch { say('The copy did not work, open it and select it'); }
}

function picture(c) {
  if (!shot || shot.id !== c.id) {        // kept, so a redraw does not load it again
    const img = el('img');
    img.src = '/api/clip/' + c.id;
    img.alt = c.line;
    shot = { id: c.id, img };
  }
  return shot.img;
}

function clips(list) {
  const b = box('Clipboard', (list && list.length) || '');
  if (!list) b.append(el('p', 'none', document.body.classList.contains('offline') ? 'Shows when the {{PC}} is reachable, never saved here' : 'Clipboard history is off on the notch'));
  else if (!list.length) b.append(el('p', 'none', 'What you copy on the {{PC}} shows here, never saved'));
  for (const c of list || []) {
    b.append(row('clip ' + c.id, {
      title: c.line, sub: ago(c.t) === 'now' ? 'Just now' : ago(c.t) + ' ago',
      quick: pill('Copy', 'needs-pc', () => copyClip(c)),
      more: () => [c.picture ? picture(c) : el('pre', '', c.text ?? c.start + ' …'),
        pills(pill('Take off the list', 'needs-pc', () => act('/api/do', { what: 'unclip', id: c.id })))],
    }));
  }
  return b;
}

// ---- pages, side by side. Each one scrolls and redraws by itself.
const PAGES = [
  { name: 'Today', uses: ['event', 'now', 'past', 'tasks', 'today', 'coming', 'handoffs'],
    make: s => {
      const all = [top(s.event), todo('Short term', s.now), todo('Past due', s.past), todo('Tasks due', s.tasks),
        todo('Today', s.today), todo('Coming up', s.coming), handoffs(s.handoffs)].filter(Boolean);
      if (!all.length) { const b = box(); b.append(el('p', '', 'All clear')); all.push(b); }
      return all;
    } },
  { name: 'Claude', uses: ['usage', 'chats', 'tokens', 'week'], make: s => [use(s.usage), chats(s.chats), tokens(s.tokens), week(s.week)] },
  { name: 'Clipboard', uses: ['shelf', 'clips'], make: s => [clips(s.clips), shelf(s.shelf || [])] },
];
let page = 0;

function show(n) {
  page = n;
  title.textContent = PAGES[n].name;
  PAGES.forEach((p, i) => p.tab.setAttribute('aria-current', i === n ? 'page' : 'false'));
}

for (const [i, p] of PAGES.entries()) {
  p.box = el('section', 'page');
  p.box.setAttribute('aria-label', p.name);
  p.tab = el('button', '', p.name);
  p.tab.type = 'button';
  p.tab.onclick = () => {
    if (i === page) p.box.scrollTo({ top: 0, behavior: 'smooth' });
    else cards.scrollTo({ left: i * cards.clientWidth });
  };
  cards.append(p.box);
  tabs.append(p.tab);
}
cards.addEventListener('scroll', () => {
  const n = Math.round(cards.scrollLeft / (cards.clientWidth || 1));
  if (n !== page && PAGES[n]) show(n);
}, { passive: true });
show(0);

function draw(force) {
  if (!data) return;
  PAGES[1].tab.className = data.chats.some(c => c.status === 'needs' || c.status === 'failed') ? 'calls' : '';
  busyPc(data.pc);
  for (const p of PAGES) {
    // Redraw only on a real change, so a scroll or a tap is never cut off. The minute keeps ages fresh.
    const sig = JSON.stringify(p.uses.map(k => data[k])) + open + Math.floor(Date.now() / 60000) + document.body.className;
    if (sig === p.drawn && !force) continue;
    const pre = p.box.querySelector('pre'), at = pre ? pre.scrollTop : 0;
    p.box.replaceChildren(...p.make(data).filter(Boolean));
    p.drawn = sig;
    const again = p.box.querySelector('pre');
    if (again) again.scrollTop = at;
  }
}

try {
  const last = JSON.parse(localStorage.getItem('last'));
  if (last) { data = last.data; seen = last.seen; draw(); }
} catch { data = null; }
document.addEventListener('visibilitychange', refresh);
window.addEventListener('pageshow', refresh);
if ('serviceWorker' in navigator) {
  // Asked again each time you come back to the app, the iPhone keeps it open for days without a fresh load.
  const look = () => { if (!document.hidden) navigator.serviceWorker.register('/sw.js').then(r => r.update()).catch(() => { }); };
  document.addEventListener('visibilitychange', look);
  look();
}
refresh();
