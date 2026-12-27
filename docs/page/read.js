// 演示用：照 crates/core/src/parse.rs 写的一份简化版，只在这个网页里用。
// 真正的规则在 core 里，那边改了 parse.rs 或 order.rs，这里要跟着改。
(function (root) {
  const DAY = 864e5;
  const num = (y, m, d) => { const t = new Date(Date.UTC(y, m - 1, d)); return t.getUTCMonth() === m - 1 && t.getUTCDate() === d ? t / DAY : null; };
  const ymd = (n) => { const t = new Date(n * DAY); return [t.getUTCFullYear(), t.getUTCMonth() + 1, t.getUTCDate()]; };
  const week = (n) => (new Date(n * DAY).getUTCDay() + 6) % 7; // 周一是 0
  const monthEnd = (n, add) => { const [y, m] = ymd(n); return Date.UTC(y, m + add, 0) / DAY; };
  const starts = (t, at, w) => t.startsWith(w, at);
  const has = (set, c) => c !== undefined && c !== '' && set.includes(c);
  const isGap = (c) => c !== undefined && (/\s/.test(c) || c === '，' || c === ',');
  const cjk = (c) => c !== undefined && c >= '\u4e00' && c <= '\u9fff';
  const trim = (s) => s.replace(/^[\s，,、：:]+|[\s，,、：:]+$/g, '');

  function dateAt(t, i, today) {
    for (const [w, n] of [['大后天', 3], ['后天', 2], ['明天', 1], ['明早', 1], ['明晚', 1], ['今天', 0], ['今晚', 0]]) {
      if (starts(t, i, w)) {
        const end = i + w.length;
        if ((w === '明天' && t[end] === '气') || (w === '后天' && t[end] === '天')) return null;
        return [end, today + n];
      }
    }
    for (const [w, m] of [['下个月底', 1], ['下月底', 1], ['月底', 0]]) if (starts(t, i, w)) return [i + w.length, monthEnd(today, m)];

    const mon = week(today);
    let k = i, weeks = 0;
    const here = has('这本', t[k]);
    if (here) k++;
    while (!here && t[k] === '下' && weeks < 2) { weeks++; k++; }
    const word = ['星期', '礼拜', '周'].find((w) => starts(t, k, w));
    if (word) {
      const end = k + word.length;
      const counted = k === i && i > 0 && (/\d/.test(t[i - 1]) || has('一二两三四五六七八九十几每半', t[i - 1]));
      let d = t[end] === undefined ? -1 : '一二三四五六日天末'.indexOf(t[end]);
      if (d === 7) d = 6; else if (d === 8) d = 5;
      if (d >= 0) {
        if (counted) return null;
        if (weeks > 0) return [end + 1, today + 7 * weeks - mon + d];
        return [end + 1, today + (here && d >= mon ? d - mon : (d - mon + 7) % 7)];
      }
      return weeks > 0 ? [end, today + 7 * weeks - mon] : null;
    }

    const digits = (at) => /^\d{0,3}/.exec(t.slice(at))[0].length;
    if (i > 0 && /[A-Za-z0-9.\-]/.test(t[i - 1])) return null;
    const n = digits(i);
    if (n < 1 || n > 2) return null;
    const first = +t.slice(i, i + n), [y, m] = ymd(today);
    if (t[i + n] === '月') {
      const at = i + n + 1, len = digits(at);
      if (len < 1 || len > 2) return null;
      const end = at + len + (has('日号', t[at + len]) ? 1 : 0), d = +t.slice(at, at + len);
      const a = num(y, first, d);
      return [end, a !== null && a >= today ? a : num(y + 1, first, d)];
    }
    if (t[i + n] === '号') {
      const end = i + n + 1;
      if (!(end === t.length || isGap(t[end]) || starts(t, end, '前') || starts(t, end, '之前') || starts(t, end, '以前'))) return null;
      const a = num(y, m, first);
      return [end, a !== null && a >= today ? a : m === 12 ? num(y + 1, 1, first) : num(y, m + 1, first)];
    }
    return null;
  }

  function dates(t, today) {
    const out = [];
    for (let i = 0; i < t.length;) {
      const hit = dateAt(t, i, today);
      if (!hit) { i++; continue; }
      let [end, due] = hit;
      if (starts(t, end, '之前') || starts(t, end, '以前')) end += 2;
      else if (t[end] === '前' && !has('台面端后提', t[end + 1])) end++;
      out.push({ at: i, end, due });
      i = end;
    }
    return out;
  }

  function nameOf(run, today, known) {
    const k = known.filter((p) => run.startsWith(p)).sort((a, b) => b.length - a.length)[0];
    if (k) return k;
    const hit = dates(run, today)[0];
    const name = run.slice(0, hit && hit.at > 0 ? hit.at : run.length);
    return name && name.length <= (/[^\x00-\x7f]/.test(name) ? 4 : 16) ? name : null;
  }

  function people(raw, today, known, mute) {
    const who = [];
    let out = '', last = 0;
    for (let i = 0; i < raw.length;) {
      if (!has('@＠', raw[i]) || (i > 0 && /[A-Za-z0-9._]/.test(raw[i - 1]))) { i++; continue; }
      const from = i;
      let end = i + 1;
      while (end < raw.length && !/[\s@＠，,。；;、：:！!？?]/.test(raw[end])) end++;
      i = end;
      const name = nameOf(raw.slice(from + 1, end), today, known);
      if (!name || mute.includes('@' + name)) continue;
      const to = from + 1 + name.length, before = raw.slice(last, from), rest = raw.slice(to);
      const edge = (!out.trim() && !before.trim()) || /^(\s*[@＠][^\s@＠]+)*\s*$/.test(rest);
      if (edge) out += before;
      else { const cut = before.trimEnd(); out += (cjk(cut[cut.length - 1]) ? cut : before) + name; }
      last = to;
      if (!edge) { const gap = /^\s*/.exec(rest)[0].length; if (gap && cjk(rest[gap])) last += gap; }
      i = Math.max(i, last);
      if (!who.includes(name)) who.push(name);
    }
    return [who, trim(out + raw.slice(last))];
  }

  function mentions(text, word) {
    const t = text.toLowerCase(), w = word.toLowerCase(), an = (c) => c !== undefined && /[a-z0-9]/.test(c);
    for (let i = t.indexOf(w); i >= 0; i = t.indexOf(w, i + 1)) if (!((an(t[i - 1]) && an(w[0])) || (an(t[i + w.length]) && an(w[w.length - 1])))) return true;
    return false;
  }

  /** today 是从 1970-01-01 数起的第几天；projects 是 [{ id, name, keys }] */
  function read(raw, today, projects = [], known = [], mute = []) {
    raw = raw.trim();
    const [who, text] = people(raw, today, known, mute);
    let title = text, due = null, project = null;
    if (!mute.includes('due')) {
      const hits = dates(text, today).filter((h) => h.due !== null && text[h.end] !== '的' && !(h.at > 0 && has('上每', text[h.at - 1])));
      const loose = (h) => h.at === 0 || (h.end === text.length && isGap(text[h.at - 1]));
      const h = hits.find(loose) || hits[0];
      if (h) { due = h.due; if (loose(h)) title = trim(text.slice(0, h.at) + text.slice(h.end)); }
    }
    if (!mute.includes('project')) {
      const ws = title.split(/\s+/).filter(Boolean), z = ws.length - 1;
      const named = ws.length > 1 && projects.find((p) => p.name === ws[0] || p.name === ws[z]);
      if (named) { project = named.id; title = ws.filter((w, i) => !(w === named.name && (i === 0 || i === z))).join(' '); }
      else { const p = projects.find((q) => [q.name, ...(q.keys || [])].some((k) => mentions(text, k))); if (p) project = p.id; }
    }
    return { title: title || text || raw, who, due, project };
  }

  function dueWords(due, today) {
    const n = due - today, [y, m, d] = ymd(due);
    if (n === -1) return '昨天';
    if (n === 0) return '今天';
    if (n === 1) return '明天';
    if (n >= 2 && n <= 6) return '周' + '一二三四五六日'[week(due)];
    return (y === ymd(today)[0] ? '' : y + '年') + m + '月' + d + '日';
  }

  /** 照 crates/core/src/order.rs 的内置规则：在做的在前，时间近的在前，要等的排在后面，钉住的不动 */
  function arrange(list) {
    const free = list.filter((t) => !t.pinned), far = 1e9;
    const out = free.map((t, i) => [t, i]).sort(([a, i], [b, j]) => (b.doing ? 1 : 0) - (a.doing ? 1 : 0) || (a.due ?? far) - (b.due ?? far) || i - j).map(([t]) => t);
    for (const t of [...out]) {
      const at = out.indexOf(t), b = out.findIndex((x) => x.id === t.waits);
      if (b > at) { out.splice(at, 1); out.splice(b, 0, t); }
    }
    list.forEach((t, i) => { if (t.pinned) out.splice(Math.min(i, out.length), 0, t); });
    return out;
  }

  const api = { read, dueWords, arrange, num, ymd };
  if (typeof module !== 'undefined') module.exports = api; else root.PL = api;
})(typeof window === 'undefined' ? globalThis : window);
