import { Component, createRef, render } from 'preact';
import * as bridge from './bridge';
import { Capture } from './capture';
import { Board, List } from './list';
import { Menu, placeMenu, type Item, type MenuState } from './menu';
import { tint } from './parts';
import { Side } from './side';
import { Notice } from './sync';
import { composing, given, plusDays, shownIn, weekday, type Detail, type Op, type Reply, type Row, type Snapshot, type State } from './types';

interface Over { side?: string; col?: string; before?: number; hand?: boolean }
interface Linger { row: Row; ahead: number[]; stage: 1 | 2 }
interface S {
  snap: Snapshot; view: string; board: boolean; open: number; d: Detail | null; menu: MenuState | null; drag: number; over: Over | null;
  /** 刚做完的先留一会儿再收起，免得点错了找不到 */
  linger: Map<number, Linger>;
  fresh: number; doneOpen: boolean; hud: { text: string; undo: number | null } | null;
  /** 正在起名的项目；0 是新项目 */
  naming: number | null;
}
interface Marks { sides: { id: string; r: DOMRect }[]; cols: { id: string; r: DOMRect }[]; rows: { id: number; col: string; given: boolean; mid: number }[]; nav: number; top: number }

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export class App extends Component<{ snap: Snapshot }, S> {
  state: S = {
    snap: this.props.snap, view: localStorage.getItem('view') ?? '', board: localStorage.getItem('board') === '1', open: 0, d: null, menu: null, drag: 0, over: null,
    linger: new Map(), fresh: 0, doneOpen: false, hud: null, naming: null,
  };
  press: { id: number; x: number; y: number; on: boolean } | null = null;
  root = createRef<HTMLDivElement>();
  scroll = createRef<HTMLDivElement>();
  ghost = createRef<HTMLDivElement>();
  opener: Element | null = null;
  marks: Marks | null = null;
  at = { x: 0, y: 0 };
  timers: Record<string, number> = {};
  /** 改动一件一件来，先点的先生效 */
  queue: Promise<unknown> = Promise.resolve();

  componentDidMount() {
    this.take(this.state.snap);
    addEventListener('keydown', this.keys);
    addEventListener('focus', () => { if (document.activeElement === document.body) this.toCapture(); });
    bridge.onChange(this.refresh);
    bridge.onClosing(async () => { this.blur(); await this.queue; });
    setInterval(() => { if (new Date().toLocaleDateString('sv') !== this.state.snap.today) this.refresh(); }, 30_000);
    this.toCapture();
  }

  // ------------------------------------------------------------ 数据

  item(id: number): Row | undefined { return this.state.snap.open.find((t) => t.id === id) ?? this.state.snap.done.find((t) => t.id === id); }
  doneCount(view: string) {
    return this.state.snap.done_counts.filter((c) => !view || (view === 'people' ? c.given : view === 'none' ? c.project_id === null : String(c.project_id) === view)).reduce((n, c) => n + c.count, 0);
  }
  /** 正在看的、还没做完的，加上刚做完还没收起的 */
  live(): Row[] {
    const { snap, view, linger } = this.state, out = snap.open.filter((t) => shownIn(t, view));
    for (const [id, l] of linger) {
      if (!shownIn(l.row, view) || out.some((t) => t.id === id)) continue;
      const near = l.ahead.find((a) => out.some((t) => t.id === a));
      out.splice(near ? out.findIndex((t) => t.id === near) + 1 : 0, 0, l.row);
    }
    return out;
  }

  take(snap: Snapshot, more: Partial<S> = {}) {
    this.setState((s) => {
      const view = more.view ?? s.view;
      const known = ['', 'people', 'none'].includes(view) || snap.projects.some((p) => String(p.id) === view);
      const linger = new Map([...s.linger].filter(([id]) => !snap.open.some((t) => t.id === id)));
      return { snap, linger, ...more, view: known ? view : '' };
    });
  }
  /** 点开的那件事跟着更新；它要是被删了就收起来 */
  async reload(snap: Snapshot, more: Partial<S> = {}) {
    const id = more.open ?? this.state.open;
    const d = id ? await bridge.detail(id).catch(() => null) : null;
    this.take(snap, { ...more, d, open: d ? id : 0 });
  }
  refresh = () => { this.queue = this.queue.then(async () => this.reload(await bridge.snapshot())).catch(() => {}); };

  /** 所有改动都走这里。没成功就把原因说出来，返回 null */
  run = (op: Op, more: Partial<S> | ((r: Reply) => Partial<S>) = {}): Promise<Reply | null> => {
    const job = this.queue.then(async () => {
      try {
        const { reply, snap } = await bridge.run(op);
        await this.reload(snap, typeof more === 'function' ? more(reply) : more);
        if (reply.message) this.say(reply.message, reply.undo);
        return reply;
      } catch (e) {
        this.say(String(e));
        this.refresh();
        return null;
      }
    });
    this.queue = job;
    return job;
  };
  forget = () => { this.queue = this.queue.then(async () => this.reload(await bridge.forgetMissed())).catch((e) => this.say(String(e))); };
  undo = (id: number | null) => { void this.run({ op: 'undo', id }, { linger: new Map() }); };
  say(text: string, undo: number | null = null) {
    this.setState({ hud: { text, undo } });
    this.later('hud', 5000, () => this.setState({ hud: null }));
  }
  later(name: string, ms: number, f: () => void) {
    clearTimeout(this.timers[name]);
    this.timers[name] = window.setTimeout(f, ms);
  }

  add = async (text: string, mute: string[]): Promise<boolean> => {
    const r = await this.run({ op: 'add', text, mute, view: this.state.view }, (r) => ({ fresh: r.id ?? 0 }));
    if (!r) return false;
    this.later('fresh', 1600, () => this.setState({ fresh: 0 }));
    requestAnimationFrame(() => this.find(`[data-drop="${r.id}"]`)?.scrollIntoView({ block: 'nearest' }));
    return true;
  };
  check = async (id: number) => {
    const t = this.item(id);
    if (!t) return;
    if (t.state === 'done') {
      const linger = new Map(this.state.linger);
      linger.delete(id);
      return void this.run({ op: 'check', id }, { linger });
    }
    const live = this.live(), ahead = live.slice(0, live.findIndex((x) => x.id === id)).reverse().map((x) => x.id);
    const stay = (stage: 1 | 2) => new Map(this.state.linger).set(id, { row: { ...t, state: 'done', why: '', stuck_on: null }, ahead, stage });
    const open = this.state.open === id ? 0 : this.state.open;
    if (!(await this.run({ op: 'check', id }, () => ({ linger: stay(1), open })))) return;
    this.later('go' + id, 800, () => {
      if (!this.state.linger.has(id)) return;
      this.setState({ linger: stay(2) });
      this.later('go' + id, 300, () => { const linger = new Map(this.state.linger); linger.delete(id); this.setState({ linger }); });
    });
  };
  remove = (id: number) => this.run({ op: 'remove', id }, { open: 0 });

  place(id: number, before: number, state?: State) {
    const t = this.item(id)!, live = state ? this.state.snap.open.filter((x) => x.state === state && shownIn(x, this.state.view)) : this.live().filter((x) => x.state !== 'done');
    const after = live.filter((x) => x.id !== id && given(x) === given(t)).at(-1)?.id ?? null;
    return this.run({ op: 'place', id, before: before || null, after, state: state ?? null });
  }

  // ------------------------------------------------------------ 看哪里

  find<T extends HTMLElement = HTMLElement>(sel: string): T | null { return this.root.current?.querySelector<T>(sel) ?? null; }
  all(sel: string): HTMLElement[] { return [...(this.root.current?.querySelectorAll<HTMLElement>(sel) ?? [])]; }
  blur() { if (document.activeElement instanceof HTMLElement) document.activeElement.blur(); }
  toCapture() { this.find('[data-capture]')?.focus({ preventScroll: true }); }
  toRow(id: number) { requestAnimationFrame(() => (this.find(`[data-row="${id}"]`) ?? this.root.current)?.focus({ preventScroll: true })); }

  look(view: string) { localStorage.setItem('view', view); this.setState({ view, open: 0, d: null }); }
  layout(board: boolean) { localStorage.setItem('board', board ? '1' : ''); this.setState({ board, open: 0, d: null }); }
  open = async (id: number) => {
    try {
      const d = await bridge.detail(id);
      this.setState({ open: id, d, menu: null }, () => this.root.current?.focus({ preventScroll: true }));
    } catch (e) {
      this.say(String(e));
      this.refresh();
    }
  };
  close = () => { const id = this.state.open; this.setState({ open: 0, d: null, menu: null }); this.toRow(id); };

  named = (id: number, name: string) => {
    if (this.state.naming !== id) return;
    this.setState({ naming: null });
    const { projects } = this.state.snap;
    if (!name || projects.some((p) => p.id === id && p.name === name)) return;
    const twin = projects.find((p) => p.name === name);
    if (id) void this.run({ op: 'rename_project', id, name });
    else if (twin) this.look(String(twin.id));
    else void this.run({ op: 'add_project', name }, (r) => ({ view: String(r.id), open: 0 }));
  };

  // ------------------------------------------------------------ 菜单

  under(el: Element, items: Item[], w: number) {
    this.opener = el;
    this.setState({ menu: placeMenu(el, items, w) }, () => this.find('[data-menu] button, [data-menu] input')?.focus({ preventScroll: true }));
  }
  menuOff = () => {
    this.setState({ menu: null });
    if (this.opener?.isConnected) (this.opener as HTMLElement).focus({ preventScroll: true });
  };
  dueMenu(el: Element, d: Row) {
    const { today } = this.state.snap, w = weekday(today);
    const set = (due: string | null) => this.run({ op: 'due', id: d.id, due });
    const opt = (label: string, due: string): Item => ({ label, on: d.due === due, act: () => set(due) });
    this.under(el, [opt('今天', today), opt('明天', plusDays(today, 1)), opt('周五', plusDays(today, (4 - w + 7) % 7)), opt('下周一', plusDays(today, 7 - w)),
      { sep: true }, { field: 'date', label: '其他日期', value: d.due ?? '', send: set }, { sep: true }, { label: '不定时间', on: !d.due, act: () => set(null) }], 190);
  }
  projectMenu(el: Element, d: Row) {
    const set = (project: number | null) => this.run({ op: 'project', id: d.id, project });
    this.under(el, [{ label: '不归项目', on: d.project_id === null, act: () => set(null) }, ...this.state.snap.projects.map((p): Item => ({ label: p.name, dot: tint(p.color), on: p.id === d.project_id, act: () => set(p.id) })),
      { sep: true }, { field: 'text', label: '新项目，回车添加', send: (name) => this.run({ op: 'project_new', id: d.id, name }) }], 200);
  }
  whoItems(d: Row): Item[] {
    const give = (who: string[]) => this.run({ op: 'give', id: d.id, who });
    return [...this.state.snap.people.map((p): Item => ({ label: p.name, dot: p.color, on: d.who.includes(p.name), act: () => give(d.who.includes(p.name) ? d.who.filter((w) => w !== p.name) : [...d.who, p.name]) })),
      ...(this.state.snap.people.length ? [{ sep: true }] : []), { field: 'text', label: '新的名字，回车添加', send: (v) => give([...d.who, v]) }];
  }
  whoMenu(el: Element, d: Row) {
    this.under(el, [{ label: '自己做', on: !given(d), act: () => this.run({ op: 'give', id: d.id, who: [] }) }, { sep: true }, ...this.whoItems(d)], 200);
  }
  waitMenu(el: Element, d: Row) {
    const wait = (on: number | null) => this.run({ op: 'wait', id: d.id, on });
    this.under(el, [{ label: '不用等', on: !d.stuck_on, act: () => wait(null) }, { sep: true },
      ...this.state.snap.open.filter((t) => t.id !== d.id && t.waits_for !== d.id).map((t): Item => ({ label: t.title, on: d.waits_for === t.id, act: () => wait(t.id) }))], 280);
  }

  // ------------------------------------------------------------ 拖动

  /** 开始拖的时候量一次各行的位置，之后不再反复量 */
  measure(id: number): Marks {
    const box = (el: Element) => el.getBoundingClientRect(), open = new Set(this.state.snap.open.map((t) => t.id));
    return {
      sides: this.all('[data-side]').map((el) => ({ id: el.dataset.side!, r: box(el) })),
      cols: this.all('[data-col]').map((el) => ({ id: el.dataset.col!, r: box(el) })),
      rows: this.all('[data-drop]').map((el) => ({ el, id: Number(el.dataset.drop) })).filter((x) => x.id !== id && open.has(x.id))
        .map(({ el, id }) => { const r = box(el); return { id, col: el.closest<HTMLElement>('[data-col]')!.dataset.col!, given: given(this.item(id)!), mid: r.top + r.height / 2 }; }),
      nav: this.find('nav')!.getBoundingClientRect().right, top: this.scroll.current!.scrollTop,
    };
  }
  move = (e: PointerEvent) => {
    const p = this.press;
    if (!p) return;
    if (!p.on) {
      if (Math.hypot(e.clientX - p.x, e.clientY - p.y) < 6) return;
      p.on = true;
      this.root.current!.setPointerCapture(e.pointerId);
      this.marks = this.measure(p.id);
      this.setState({ drag: p.id, menu: null });
      requestAnimationFrame(this.edge);
    }
    this.at = { x: e.clientX, y: e.clientY };
    this.follow();
  };
  follow() {
    if (this.ghost.current) this.ghost.current.style.transform = `translate(${this.at.x + 12}px, ${this.at.y + 8}px)`;
    const over = this.where(this.at.x, this.at.y);
    if (!same(over, this.state.over)) this.setState({ over });
  }
  /** 拖到上下边缘时，清单自己滚动 */
  edge = () => {
    if (!this.press?.on) return;
    const box = this.scroll.current!, r = box.getBoundingClientRect(), { x, y } = this.at, was = box.scrollTop;
    if (x > this.marks!.nav) box.scrollTop += y > r.bottom - 48 ? Math.min(14, (y - r.bottom + 48) / 3) : y < r.top + 32 ? -Math.min(14, (r.top + 32 - y) / 3) : 0;
    if (box.scrollTop !== was || !this.state.over) this.follow();
    requestAnimationFrame(this.edge);
  };
  where(x: number, y: number): Over | null {
    const m = this.marks!, id = this.press!.id, t = this.item(id);
    if (!t) return null;
    const side = m.sides.find(({ r }) => x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)?.id;
    if (side) return side === 'all' || (side === 'people' && given(t)) ? null : { side };
    if (x < m.nav) return null;
    const down = y + this.scroll.current!.scrollTop - m.top, { board } = this.state;
    const col = board ? m.cols.find(({ r }) => x >= r.left && x <= r.right) : m.cols.find(({ r }) => down <= r.bottom) ?? m.cols.at(-1);
    if (!col) return null;
    if (!board && (col.id === 'given') !== given(t)) return { col: col.id, hand: true };
    return { col: col.id, before: m.rows.find((r) => r.col === col.id && r.given === given(t) && down < r.mid)?.id ?? 0 };
  }
  up = () => {
    const p = this.press, { over } = this.state;
    this.press = null;
    if (!p?.on) return;
    this.setState({ drag: 0, over: null });
    const t = this.item(p.id);
    if (!t || !over) return;
    if (over.hand || over.side === 'people') {
      // 拖回来就是自己做；拖给别人时问一句给谁
      const el = this.find(`[data-row="${p.id}"]`);
      if (given(t)) void this.run({ op: 'give', id: p.id, who: [] });
      else if (el) this.under(el, this.whoItems(t), 200);
    } else if (over.side) {
      const project = over.side === 'none' ? null : Number(over.side);
      if (project !== t.project_id) void this.run({ op: 'project', id: p.id, project });
    } else void this.place(p.id, over.before ?? 0, this.state.board ? (over.col as State) : undefined);
  };
  cancel = () => { this.press = null; this.setState({ drag: 0, over: null }); };

  // ------------------------------------------------------------ 键盘：没有要记的快捷键，直接打字就是在记

  keys = (e: KeyboardEvent) => {
    if (composing(e)) return;
    const s = this.state, el = e.target instanceof HTMLElement ? e.target : document.body, typing = el.matches('input, textarea'), cmd = e.metaKey || e.ctrlKey;
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (s.menu) {
      if (e.key === 'Escape') { e.preventDefault(); this.menuOff(); }
      if (step && (el as HTMLInputElement).type !== 'date') { e.preventDefault(); const all = this.all('[data-menu] button, [data-menu] input'), i = all.indexOf(el); all[(i + step + all.length) % all.length]?.focus(); }
      return;
    }
    const rows = this.all('[data-row]');
    if (typing && el.dataset.capture && step === 1 && rows[0]) { e.preventDefault(); rows[0].focus(); return; }
    if (e.key === 'Escape') {
      if (s.drag) this.cancel();
      else if (s.open) { this.blur(); this.close(); } else if (typing) this.blur();
      return;
    }
    if (typing) return;
    if (cmd && !e.shiftKey && e.key.toLowerCase() === 'z') { e.preventDefault(); this.undo(null); return; }
    const sides = this.all('[data-side]'), at = sides.indexOf(el);
    if (step && at >= 0) { e.preventDefault(); sides[Math.max(0, Math.min(sides.length - 1, at + step))]!.focus(); return; }
    const id = Number(el.dataset.row) || 0;
    if (cmd && e.key === 'Enter' && (id || s.open)) { e.preventDefault(); void this.check(id || s.open); return; }
    if (step) {
      e.preventDefault();
      if (e.altKey && id && !s.board) {
        const own = given(this.item(id)!), list = this.live().filter((t) => t.state !== 'done' && given(t) === own), i = list.findIndex((t) => t.id === id), to = i + step;
        if (i >= 0 && list[to]) void this.place(id, step < 0 ? list[to].id : list[to + 1]?.id ?? 0).then(() => this.toRow(id));
        return;
      }
      const i = rows.indexOf(el);
      if (i === 0 && step < 0) this.toCapture();
      else rows[Math.max(0, Math.min(rows.length - 1, i + step))]?.focus();
      return;
    }
    if (!cmd && !e.altKey && e.key.length === 1 && e.key !== ' ') this.toCapture();
  };

  render() {
    const s = this.state, { snap, view, board, hud } = s;
    const name = view === 'none' ? '没归项目' : view === 'people' ? '交给别人' : snap.projects.find((p) => String(p.id) === view)?.name ?? '全部';
    const left = snap.open.filter((t) => shownIn(t, view)).length;
    return (
      <div ref={this.root} class={'app' + (s.drag ? ' dragging' : '')} tabIndex={-1} onPointerMove={this.move} onPointerUp={this.up} onPointerCancel={this.cancel}>
        <Side app={this} snap={snap} />
        <main>
          <header data-tauri-drag-region>
            <h1 data-tauri-drag-region>{name}</h1>
            <div class="seg" role="group" aria-label="怎么看">
              {[false, true].map((b) => <button type="button" aria-pressed={board === b} onClick={() => this.layout(b)}>{b ? '看板' : '清单'}</button>)}
            </div>
          </header>
          <div class="capture-wrap"><Capture app={this} snap={snap} /></div>
          <div class="scroll" ref={this.scroll}>
            <div class={'page' + (board ? ' wide' : '')}>
              <Notice app={this} sync={snap.sync} />
              <div class="count"><span>{left} 件事{snap.sorted && '，' + snap.sorted}</span><button type="button" class="link" onClick={() => this.run({ op: 'resort' })}>重新排</button></div>
              {board ? <Board app={this} snap={snap} /> : <List app={this} snap={snap} />}
            </div>
          </div>
        </main>
        {s.menu && <Menu app={this} menu={s.menu} today={snap.today} />}
        {s.drag > 0 && <div ref={this.ghost} class="ghost" aria-hidden="true"><div>{this.item(s.drag)?.title}</div></div>}
        <div class="hud" aria-live="polite">
          {hud && <div key={hud.text + hud.undo}><span class="cut">{hud.text}</span>{hud.undo !== null && <button type="button" class="link" title="撤销（⌘Z）" onClick={() => this.undo(hud.undo)}>撤销</button>}</div>}
        </div>
      </div>
    );
  }
}

if ('__TAURI__' in window) document.documentElement.classList.add('in-app');
bridge.snapshot().then((snap) => render(<App snap={snap} />, document.body), (e) => { document.body.innerHTML = '<p class="none"></p>'; document.body.firstElementChild!.textContent = String(e); });
