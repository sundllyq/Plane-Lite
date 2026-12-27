(function () {
  const $ = (id) => document.getElementById(id);
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const now = new Date(), TODAY = PL.num(now.getFullYear(), now.getMonth() + 1, now.getDate());
  /** 造一个元素；文字一律当文字放，不拼 HTML */
  function el(tag, props, ...kids) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(props || {})) {
      if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
      else if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v);
    }
    e.append(...kids.filter((k) => k !== null && k !== undefined && k !== false));
    return e;
  }

  // —— 冰箱门 ——
  const PROJECTS = [
    { id: 1, name: '官网改版', keys: ['官网', '首页', '落地页'], color: 'var(--indigo)' },
    { id: 2, name: '数据看板', keys: ['报表', '看板'], color: 'var(--teal)' },
  ];
  const known = ['周工', '小林'];
  const project = (id) => PROJECTS.find((p) => p.id === id);
  let notes = [
    { title: '官网首页的标题换成一句话说清楚', due: TODAY, project: 1, who: [] },
    { title: '报表导出时少了最后一行', due: TODAY + 1, project: 2, who: [] },
    { title: '约体检', due: null, project: null, who: [] },
    { title: '给首页配三张图', due: TODAY + 2, project: 1, who: ['小林'] },
  ];
  const tilt = [-2.2, 1.6, -1, 2.4, -1.7, 1.1];
  notes.forEach((n, i) => { n.r = tilt[i]; });
  let mute = [], made = 0;
  const say = $('say');

  function drawNotes(fresh) {
    $('notes').replaceChildren(...notes.map((n) => el('li', {
      class: 'note' + (n.who.length ? ' theirs' : '') + (n === fresh ? ' new' : ''),
      style: `--r:${n.r}deg;--mag:${n.project ? project(n.project).color : 'var(--gray)'}`,
    }, el('p', null, n.title), el('small', null, el('span', null, n.who.join('、') || (n.project ? project(n.project).name : '')), el('span', null, n.due === null ? '没定时间' : PL.dueWords(n.due, TODAY))))));
  }

  function drawChips() {
    const f = say.value.trim() ? PL.read(say.value, TODAY, PROJECTS, known, mute) : { who: [], due: null, project: null };
    const list = f.who.map((w) => ['@' + w, '@' + w]);
    if (f.due !== null) list.push(['due', PL.dueWords(f.due, TODAY)]);
    if (f.project) list.push(['project', project(f.project).name]);
    $('chips').replaceChildren(...list.map(([key, text]) => el('button', { type: 'button', title: '认错了，去掉', 'aria-label': `${text}，认错了就点一下去掉`, onclick: () => { mute.push(key); drawChips(); say.focus(); } }, text)));
  }

  say.addEventListener('input', () => { if (!say.value) mute = []; drawChips(); });
  // 中文输入法选字时按回车，不能当成“记下”
  say.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.isComposing || e.keyCode === 229)) e.preventDefault(); });
  $('capture').addEventListener('submit', (e) => {
    e.preventDefault();
    if (!say.value.trim()) { say.focus(); return; }
    const f = PL.read(say.value, TODAY, PROJECTS, known, mute);
    const n = { ...f, r: tilt[(4 + made++) % tilt.length] };
    const given = f.who.length > 0;
    f.who.forEach((w) => { if (!known.includes(w)) known.push(w); });
    // 有时间的插到更晚的前面，没时间的放到自己那一段最后
    let at = f.due === null ? -1 : notes.findIndex((x, i) => i > (given ? -1 : 0) && (x.who.length > 0) === given && (x.due === null || x.due > f.due));
    if (at < 0) at = given ? notes.length : notes.filter((x) => !x.who.length).length;
    notes.splice(at, 0, n);
    const place = notes.filter((x) => (x.who.length > 0) === given).indexOf(n) + 1;
    say.value = ''; mute = [];
    drawChips(); drawNotes(n);
    $('told').replaceChildren(el('b', null, '记下了'), given ? `，在${f.who.join('、')}手里，“交给别人”里排第 ${place}。` : `，排在第 ${place}。`, '这是演示，只留在这个网页里，刷新就没了。');
  });
  let typing = 0;
  document.querySelectorAll('[data-say]').forEach((b) => b.addEventListener('click', () => {
    const text = b.dataset.say;
    clearInterval(typing); mute = []; say.value = ''; say.focus({ preventScroll: true });
    if (still) { say.value = text; drawChips(); return; }
    let i = 0;
    typing = setInterval(() => { say.value = text.slice(0, ++i); drawChips(); if (i >= text.length) clearInterval(typing); }, 55);
  }));
  say.addEventListener('beforeinput', () => clearInterval(typing));
  drawNotes();

  // —— 拆一句话。拆法和真的 pl 对过 ——
  const SAY = [
    { cut: [['who', '@周工'], ['', ' '], ['due', '周五前'], ['', '给'], ['project', '报表'], ['', '的样例']], title: '给报表的样例', who: '周工', due: '周五', project: '数据看板', why: '一句话里有四样东西，它全挑出来了。提到“报表”，就知道是数据看板的事。' },
    { cut: [['', '约体检']], title: '约体检', why: '什么都没认出来，也照样记下。它不会追问你“哪天？什么项目？”' },
    { cut: [['', '把'], ['fake', '周五'], ['', '的会改到'], ['due', '下周一']], title: '把周五的会改到下周一', due: '下周一', why: '两个日子，只有一个是期限。“周五的会”说的是哪场会，“下周一”才是时间。' },
    { cut: [['', '看看说'], ['fake', '明天'], ['', '气的那个接口']], title: '看看说明天气的那个接口', why: '“说明天气”里藏着一个“明天”，它没上当。' },
    { cut: [['', '两'], ['fake', '周一'], ['', '次的复盘']], title: '两周一次的复盘', why: '“两周一次”里藏着一个“周一”，它也没上当。' },
  ];
  function split(i) {
    const s = SAY[i], swap = still ? '' : 'swap';
    [...$('picks').children].forEach((b, k) => b.setAttribute('aria-pressed', k === i));
    $('sentence').replaceChildren(...s.cut.map(([c, t]) => el('span', { class: c || null }, t)));
    $('slots').replaceChildren(...[['title', '这件事', s.title, ''], ['who', '交给谁', s.who, '我自己来'], ['due', '什么时候', s.due, '没定时间'], ['project', '哪个项目', s.project, '没归项目']]
      .map(([c, k, v, none]) => el('div', { class: `${c} ${swap}` }, el('dt', null, k), el('dd', { class: v ? null : 'no' }, v || none))));
    $('because').textContent = s.why;
  }
  $('picks').replaceChildren(...SAY.map((s, i) => el('button', { type: 'button', onclick: () => split(i) }, s.cut.map((c) => c[1]).join(''))));
  split(0);

  // —— 排先后 ——
  const START = [
    { id: 6, title: '约体检' },
    { id: 3, title: '把报表样例发给小林', due: 2, day: '周一', waits: 4 },
    { id: 1, title: '官网首页的标题换成一句话说清楚', due: 0, day: '今天', doing: true },
    { id: 5, title: '周报换个写法，先写结论' },
    { id: 4, title: '做一份报表样例', due: 4, day: '周三' },
    { id: 2, title: '报表导出时少了最后一行', due: 1, day: '明天' },
  ];
  let strips = START.map((s) => ({ ...s })), tidy = false;
  const tell = (t) => { $('sorted').textContent = t; };
  const pinIcon = '<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true"><path d="M7 2.5h6l-.8 5.2 2.8 3.1H5l2.8-3.1zM10 11v6.5"/></svg>';

  function drawStrips() {
    const box = $('strips'), was = new Map([...box.children].map((e) => [e.dataset.id, e.getBoundingClientRect().top]));
    const held = document.activeElement && document.activeElement.dataset.key;
    box.replaceChildren(...strips.map((t) => {
      const block = strips.find((x) => x.id === t.waits), next = strips.find((x) => x.waits === t.id);
      const why = t.pinned ? '你放在这里的' : tidy && next ? `做完它，“${next.title}”才能开始` : t.doing ? '正在做' : '';
      const pin = el('button', { type: 'button', class: 'pin', 'data-key': 'p' + t.id, 'aria-pressed': !!t.pinned, 'aria-label': `别动“${t.title}”`, title: '钉住，重新排时不动', onclick: () => { t.pinned = !t.pinned; drawStrips(); tell(t.pinned ? '钉住了。再按“排一下”，别的会动，它不动。' : '图钉拔了，下次一起排。'); } });
      pin.innerHTML = pinIcon;
      return el('li', { class: 'strip', 'data-id': t.id },
        el('button', { type: 'button', class: 'ball' + (t.doing ? ' doing' : ''), 'aria-label': `做完“${t.title}”`, title: '做完', onclick: () => done(t) }),
        el('div', null, el('b', null, t.title), block ? el('small', null, el('span', { class: 'wait' }, `在等“${block.title}”`)) : why ? el('small', null, why) : null),
        t.day ? el('time', null, t.day) : null, pin);
    }));
    if (held) { const e = box.querySelector(`[data-key="${held}"]`); if (e) e.focus({ preventScroll: true }); }
    if (!still) [...box.children].forEach((e) => {
      const from = was.get(e.dataset.id), by = from === undefined ? 0 : from - e.getBoundingClientRect().top;
      if (by) e.animate([{ transform: `translateY(${by}px)` }, { transform: 'none' }], { duration: 480, easing: 'cubic-bezier(.3,.9,.3,1)' });
    });
  }
  function done(t) {
    const next = strips.find((x) => x.waits === t.id);
    strips = strips.filter((x) => x !== t);
    drawStrips();
    tell(!strips.length ? '全做完了。按“打乱”再来一次。' : next ? `做完了。“${next.title}”可以开始了。` : '做完了。');
  }
  $('sort').addEventListener('click', () => {
    const before = strips.map((t) => t.id).join(), pins = strips.filter((t) => t.pinned).length;
    tidy = true; strips = PL.arrange(strips); drawStrips();
    tell(!strips.length ? '没有要排的了。按“打乱”再来一次。' : before === strips.map((t) => t.id).join() ? '现在的顺序就合适。' : `排好了${pins ? `，有 ${pins} 件你钉住的没动` : ''}。`);
  });
  $('mess').addEventListener('click', () => {
    if (!strips.length || strips.length < START.length) strips = START.map((s) => ({ ...s }));
    else { strips.forEach((t) => { t.pinned = false; }); strips = [2, 5, 0, 4, 1, 3].map((i) => strips[i]); }
    tidy = false; drawStrips(); tell('又乱了，按“排一下”。');
  });
  drawStrips();

  // —— 信箱：每台有自己领好的号码，断网时先攒着 ——
  const IDEAS = [['给打印机买墨盒', '核对上个月的报表', '订周四的会议室'], ['回小林的邮件', '把合同扫描一份', '给显示器换根线']];
  const macs = [{ name: '办公室的 Mac', on: true, next: 31, notes: [], out: [], got: 0 }, { name: '随身的 Mac', on: true, next: 81, notes: [], out: [], got: 0 }];
  const seed = [{ id: 12, text: '约体检' }];
  macs.forEach((m) => { m.notes = [...seed]; });
  let letters = [];
  function deliver() {
    for (const m of macs) if (m.on) { letters.push(...m.out.map((n) => ({ ...n, from: m.name }))); m.out = []; }
    for (const m of macs) if (m.on) {
      for (const l of letters.slice(m.got)) if (!m.notes.some((n) => n.id === l.id)) m.notes.push({ id: l.id, text: l.text });
      m.got = letters.length;
      // 两边都按信箱里的先后放，最后才会一样
      const rank = (n) => { const i = letters.findIndex((l) => l.id === n.id); return i < 0 ? -1 : i; };
      m.notes.sort((a, b) => rank(a) - rank(b));
    }
    drawMail();
  }
  function drawMail() {
    const same = macs.every((m) => !m.out.length && m.got === letters.length);
    const held = document.activeElement && document.activeElement.dataset.key;
    const mac = (m, i) => {
      const left = IDEAS[i][m.next - (i ? 81 : 31)];
      return el('div', { class: 'mac' + (m.on ? '' : ' off') },
        el('h3', null, m.name, el('button', { type: 'button', class: 'net', 'data-key': 'net' + i, 'aria-label': `${m.name}：${m.on ? '断网' : '连上网'}`, onclick: () => { m.on = !m.on; drawMail(); if (m.on) setTimeout(deliver, still ? 0 : 700); } }, m.on ? '拔网线' : '断网了，连上')),
        el('ul', null, ...m.notes.map((n) => el('li', { class: m.out.includes(n) ? 'waiting' : null }, el('small', null, '#' + n.id), n.text))),
        el('button', { type: 'button', class: 'add', 'data-key': 'add' + i, onclick: () => {
          if (!left) { macs.forEach((x, k) => Object.assign(x, { on: true, next: k ? 81 : 31, notes: [...seed], out: [], got: 0 })); letters = []; drawMail(); return; }
          const n = { id: m.next++, text: left }; m.notes.push(n); m.out.push(n); drawMail(); if (m.on) setTimeout(deliver, still ? 0 : 900);
        } }, left ? '在这台记一件' : '从头再来'),
        el('p', { class: 'state', role: 'status' }, m.out.length ? (m.on ? '正在寄……' : `${m.out.length} 封信等着寄`) : !m.on ? '照常能记，能看' : same ? '两边一样' : m.got < letters.length ? '正在取信……' : '这台没有要寄的'));
    };
    $('mail').replaceChildren(mac(macs[0], 0),
      el('div', { class: 'box' }, el('h3', null, '信箱'), letters.length ? el('ol', null, ...letters.map((l, i) => el('li', null, el('small', null, `第 ${i + 1} 封`), `记下 #${l.id}`))) : el('p', { class: 'state' }, '还没有信。先拔掉一台的网线，再两边各记一件，看看会怎样。')),
      mac(macs[1], 1));
    if (held) { const e = $('mail').querySelector(`[data-key="${held}"]`); if (e) e.focus({ preventScroll: true }); }
  }
  drawMail();

  // —— 复制安装命令；浏览器不让复制时，选中它，让人自己按 ⌘C ——
  $('copy').addEventListener('click', async () => {
    try { await navigator.clipboard.writeText($('cmd').textContent); $('copy').textContent = '复制好了'; }
    catch { getSelection().selectAllChildren($('cmd')); $('copy').textContent = '按 ⌘C'; }
    setTimeout(() => { $('copy').textContent = '复制'; }, 2000);
  });
})();
