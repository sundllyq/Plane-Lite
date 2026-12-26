import type { App } from './main';
import { Detail } from './detail';
import { Ball, Dot, Face, personOf } from './parts';
import { given, short, shownIn, whoWords, type Row, type Snapshot, type State } from './types';

interface Look { card?: boolean; first?: boolean; tail?: boolean; fixed?: boolean }

function Thing({ app, t, snap, card, first, tail, fixed }: { app: App; t: Row; snap: Snapshot } & Look) {
  const s = app.state, on = t.state === 'done', stage = s.linger.get(t.id)?.stage;
  const who = given(t) && !on, project = snap.projects.find((p) => p.id === t.project_id), tag = project && s.view !== String(project.id) ? project : null;
  const due = !!t.due && !on, meta = !!t.stuck_on || !!tag || given(t) || due;
  const stuck = t.stuck_on && <span class="stuck">等“{short(t.stuck_on, 10)}”</span>;
  const facts = <>
    {given(t) && <span class="who" title={`在${t.who.join('、')}手里`}>{whoWords(t.who)}</span>}
    {tag && <span class="proj"><Dot color={tag.color} />{tag.name}</span>}
    {(due || (!card && meta)) && <span class={'due' + (t.late ? ' late' : t.due_today ? ' today' : '') + (t.stuck_on ? ' calm' : '')}>{due && t.due_words}</span>}
  </>;
  return (
    <div class={'thing' + (card ? ' as-card' : '') + (s.drag === t.id ? ' held' : '') + (stage === 2 ? ' going' : '') + (s.fresh === t.id ? ' fresh' : '')} data-drop={fixed ? undefined : t.id}
      onPointerDown={(e) => { if (!fixed && s.open !== t.id && e.button === 0) app.press = { id: t.id, x: e.clientX, y: e.clientY, on: false }; }}>
      {s.over?.before === t.id && <i class="line" />}
      {s.open === t.id && s.d ? <div class="opened"><Detail key={t.id} app={app} d={s.d} snap={snap} /></div> : (
        <div class="face-row">
          <button type="button" class="check" aria-pressed={on} title={who ? whoWords(t.who) + '给了' : undefined}
            aria-label={(on ? '重新打开：' : who ? whoWords(t.who) + '给了：' : '做完了：') + t.title} onClick={() => app.check(t.id)}>
            {who ? <Face person={personOf(snap, t.who[0]!)} /> : <Ball state={t.state} pop={!!stage} />}
          </button>
          <button type="button" class="main" data-row={t.id} aria-expanded={false} onClick={() => app.open(t.id)}>
            <span class="words"><span class={'title' + (on ? ' off' : first ? ' first' : '')}>{t.title}</span>{!card && t.why && <span class="why">{t.why}</span>}</span>
            {card && stuck}
            {meta && <span class="meta-row">{!card && stuck}{facts}</span>}
          </button>
        </div>
      )}
      {tail && <i class="line tail" />}
    </div>
  );
}

/** 一段里的各行；拖到这一段最后时，在末尾画线 */
function rows(app: App, snap: Snapshot, list: Row[], theirs: boolean, col: string, look: Look = {}) {
  const { over, drag } = app.state, dragged = drag ? app.item(drag) : undefined;
  const end = dragged && given(dragged) === theirs && over?.col === col && !over.before && !over.hand;
  const first = look.first ? list.findIndex((t) => t.state !== 'done') : -1;
  return list.map((t, i) => <Thing key={t.id} app={app} t={t} snap={snap} card={look.card} first={i === first} tail={!!end && i === list.length - 1} />);
}

export function List({ app, snap }: { app: App; snap: Snapshot }) {
  const { view, over, doneOpen, linger } = app.state;
  const live = app.live(), theirs = live.filter(given), mine = live.filter((t) => !given(t));
  const total = app.doneCount(view), done = snap.done.filter((t) => shownIn(t, view) && !linger.has(t.id)), gone = total - done.length;
  const group = (id: string, name: string, list: Row[], others: boolean) => {
    const open = list.filter((t) => t.state !== 'done'), ask = others ? open.filter((t) => t.late).length : 0;
    return (
      <section data-col={id} aria-label={name} class={'group' + (over?.hand && over.col === id ? ' over' : '')}>
        {view !== 'people' && theirs.length > 0 && <div class="head"><h2>{name}</h2><span class="n">{open.length}</span>{ask > 0 && <span class="ask">{ask} 件该问了</span>}</div>}
        {!list.length && <p class="empty">你手上的都做完了。</p>}
        {rows(app, snap, list, others, id, { first: !others })}
      </section>
    );
  };
  return <>
    {live.length > 0 && view !== 'people' && group('mine', '我来做', mine, false)}
    {theirs.length > 0 && group('given', '交给别人', theirs, true)}
    {!live.length && <p class="none">{total || snap.open.length ? '都做完了。想到什么再写。' : '还没有事。想到什么，写在上面。'}</p>}
    {done.length > 0 && <>
      <button type="button" class="fold" aria-expanded={doneOpen} onClick={() => app.setState({ doneOpen: !doneOpen })}><span>做完的 {total - [...linger.values()].filter((l) => shownIn(l.row, view)).length} 件</span>
        <svg aria-hidden="true" width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 2L6.5 5 3.5 8" /></svg>
      </button>
      {doneOpen && done.map((t) => <Thing key={t.id} app={app} t={t} snap={snap} fixed />)}
      {doneOpen && gone > linger.size && <p class="empty">更早的 {gone} 件没有列出来。</p>}
    </>}
  </>;
}

const COLS: [State, string][] = [['todo', '要做'], ['doing', '在做'], ['done', '做完']];

export function Board({ app, snap }: { app: App; snap: Snapshot }) {
  const { view, over } = app.state;
  return (
    <div class="board">
      {COLS.map(([id, name]) => {
        const list = (id === 'done' ? snap.done : snap.open.filter((t) => t.state === id)).filter((t) => shownIn(t, view));
        const mine = list.filter((t) => !given(t)), theirs = list.filter(given);
        return (
          <section key={id} aria-label={name} data-col={id} class={'col ' + id + (over?.col === id ? ' over' : '')}>
            <div class="head"><span class="dot" aria-hidden="true" /><h2>{name}</h2><span class="n">{id === 'done' ? app.doneCount(view) : list.length}</span></div>
            {rows(app, snap, mine, false, id, { card: true })}
            {theirs.length > 0 && view !== 'people' && <div class="sub">交给别人</div>}
            {rows(app, snap, theirs, true, id, { card: true })}
          </section>
        );
      })}
    </div>
  );
}
