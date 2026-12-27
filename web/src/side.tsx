import type { App } from './main';
import { Plus, tint } from './parts';
import { composing, given, type Row, type Snapshot } from './types';

export function Side({ app, snap }: { app: App; snap: Snapshot }) {
  const s = app.state, count = (f: (t: Row) => boolean) => snap.open.filter(f).length;
  const late = count((t) => given(t) && t.late);
  const item = (id: string, name: string, dot: preact.ComponentChildren, n: number, more: { menu?: (e: MouseEvent) => void; rename?: () => void; hint?: string } = {}) => (
    <button type="button" key={'v' + id} data-side={id || 'all'} aria-current={s.view === id} class={'side' + (id && s.over?.side === id ? ' over' : '')}
      onClick={() => app.look(id)} onDblClick={more.rename} onContextMenu={more.menu}>
      {dot}<span class="cut">{name}</span><span class={'n' + (more.hint ? ' bad' : '')} title={more.hint}>{n}</span>
    </button>
  );
  return (
    <nav aria-label="项目">
      <div class="brand" data-tauri-drag-region><span aria-hidden="true" /><span>Plane Lite</span></div>
      <div class="sides">
        {item('', '全部', <span class="dot" style={{ background: 'var(--ink-2)' }} />, snap.open.length)}
        {item('people', '交给别人', <span class="at" aria-hidden="true">@</span>, count(given), late ? { hint: `${late} 件该问了` } : {})}
        <div class="label"><span>项目</span><button type="button" class="icon" aria-label="新项目" title="新项目" onClick={() => app.setState({ naming: 0 })}><Plus size={11} w={2.2} /></button></div>
        {snap.projects.map((p) => {
          if (s.naming === p.id) return <Naming key={p.id} was={p.name} done={(name) => app.named(p.id, name)} />;
          const rename = () => app.setState({ naming: p.id, menu: null });
          return item(String(p.id), p.name, <span class="dot" style={{ background: tint(p.color) }} />, count((t) => t.project_id === p.id), {
            rename,
            menu: (e) => {
              e.preventDefault();
              app.under(e.currentTarget as Element, [
                { label: '改名', act: rename },
                { label: '删除项目', act: () => app.run({ op: 'drop_project', id: p.id }) },
              ], 160);
            },
          });
        })}
        {s.naming === 0 && <Naming was="" done={(name) => app.named(0, name)} />}
        {item('none', '没归项目', <span class="dot ring" />, count((t) => t.project_id === null))}
      </div>
      {!snap.sync.act && snap.sync.words && <p class="syncing">{snap.sync.words}</p>}
    </nav>
  );
}

function Naming({ was, done }: { was: string; done: (name: string) => void }) {
  return <input class="naming" aria-label="项目名称" placeholder="项目名称" defaultValue={was} ref={(el) => { if (el && document.activeElement !== el) { el.focus(); el.select(); } }}
    onBlur={(e) => done(e.currentTarget.value.trim())}
    onKeyDown={(e) => {
      if (composing(e) || !['Enter', 'Escape'].includes(e.key)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') e.currentTarget.value = was;
      e.currentTarget.blur();
    }} />;
}
