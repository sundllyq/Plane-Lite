import { useEffect, useRef, useState } from 'preact/hooks';
import type { App } from './main';
import { saveImage } from './bridge';
import { Note } from './note';
import { Ball, Cross, Dot, Face, personOf, useDraft } from './parts';
import { composing, given, short, whoWords, type Detail as Item, type Snapshot } from './types';

export function Detail({ app, d, snap }: { app: App; d: Item; snap: Snapshot }) {
  const id = d.id, on = d.state === 'done';
  const run = (op: string, more: object = {}) => app.run({ op, id, ...more });
  const project = snap.projects.find((p) => p.id === d.project_id);

  const [title, setTitle] = useState(d.title);
  useEffect(() => setTitle(d.title), [d.title]);
  const saveTitle = () => {
    const t = title.trim();
    if (!t) setTitle(d.title);
    else if (t !== d.title) void run('title', { text: t });
  };

  return (
    <div class="card">
      <div class="top">
        <button type="button" class="check" aria-pressed={on} aria-label={(on ? '重新打开：' : '做完了：') + d.title} onClick={() => app.check(id)}><Ball state={d.state} /></button>
        <textarea aria-label="这件事" rows={1} value={title} onInput={(e) => setTitle(e.currentTarget.value.replace(/\n/g, ''))} onBlur={saveTitle}
          onKeyDown={(e) => { if (!composing(e) && e.key === 'Enter') { e.preventDefault(); e.currentTarget.blur(); } }} />
        <button type="button" class="icon" aria-label="收起" title="收起（Esc）" onClick={() => app.close()}>
          <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 7.5L6 4l3.5 3.5" /></svg>
        </button>
      </div>
      <div class="body">
        <div class="metas">
          {!on && <div class="seg" role="group" aria-label="进展">
            {(['todo', 'doing'] as const).map((s) => <button type="button" aria-pressed={d.state === s} onClick={() => run('state', { state: s })}>{s === 'todo' ? '要做' : '在做'}</button>)}
          </div>}
          <button type="button" class={'meta' + (d.late ? ' bad' : d.due ? '' : ' dim')} onClick={(e) => app.dueMenu(e.currentTarget, d)}>{d.due ? d.due_words : '定个时间'}</button>
          <button type="button" class={'meta' + (project ? '' : ' dim')} onClick={(e) => app.projectMenu(e.currentTarget, d)}>{project && <Dot color={project.color} />}<span>{project ? project.name : '归到项目'}</span></button>
          <button type="button" class={'meta' + (given(d) ? '' : ' dim')} onClick={(e) => app.whoMenu(e.currentTarget, d)}>{d.who.slice(0, 3).map((w) => <Face small person={personOf(snap, w)} />)}<span>{given(d) ? whoWords(d.who) : '交给别人'}</span></button>
          <button type="button" class={'meta' + (d.stuck_on ? ' stuck' : ' dim')} onClick={(e) => app.waitMenu(e.currentTarget, d)}><span>{d.stuck_on ? `等“${short(d.stuck_on, 12)}”` : '在等别的事'}</span></button>
        </div>
        <NoteBox key={id} app={app} d={d} />
        <section aria-label="步骤" class="steps">
          {d.steps.map((s) => (
            <div key={s.id}>
              <button type="button" class="flip" aria-pressed={s.done} onClick={() => run('step_flip', { step: s.id })}><Ball small state={s.done ? 'done' : 'todo'} /><span>{s.text}</span></button>
              <button type="button" class="icon" aria-label={'删掉这一步：' + s.text} onClick={() => run('step_remove', { step: s.id })}><Cross size={9} /></button>
            </div>
          ))}
          <Line key={'step-' + id} name={'step-' + id} label="加一步" hint={d.steps.length ? '加一步' : '拆成几步？写一步按回车'} send={(text) => run('step_add', { text })} />
        </section>
        <section aria-label="过程" class="log">
          {d.log.map((l) => <div><span class="when">{l.author || '我'}　{l.when}</span><Note text={l.body} /></div>)}
          <Line key={'say-' + id} name={'say-' + id} label="记下进展或结论" hint="记下进展或结论" boxed send={(text) => run('log', { text })} />
        </section>
        <div class="foot">
          <span>跟 Agent 说 #{id} 就是这件</span>
          <span>
            {d.pinned && !on && <button type="button" class="link" onClick={() => run('unpin')}>位置交回给 Agent 排</button>}
            <button type="button" class="remove" onClick={() => app.remove(id)}>删除</button>
          </span>
        </div>
      </div>
    </div>
  );
}

function Line({ name, label, hint, boxed, send }: { name: string; label: string; hint: string; boxed?: boolean; send: (text: string) => Promise<unknown> }) {
  const [text, setText] = useDraft(name);
  return <input class={'write' + (boxed ? ' boxed' : '')} aria-label={label} placeholder={hint} value={text} onInput={(e) => setText(e.currentTarget.value)}
    onKeyDown={async (e) => {
      if (composing(e) || e.key !== 'Enter' || !text.trim()) return;
      e.preventDefault();
      setText('');
      if (!(await send(text.trim()))) setText(text);
    }} />;
}

function NoteBox({ app, d }: { app: App; d: Item }) {
  // 没存完就被关掉的话，下次点开接着写
  const [draft, setDraft] = useDraft('note-' + d.id);
  const [text, set] = useState(draft || d.note);
  const [writing, setWriting] = useState(!!draft);
  const setText = (v: string) => { set(v); setDraft(v === d.note ? '' : v); };
  const area = useRef<HTMLTextAreaElement>(null);
  useEffect(() => { if (!writing) set(d.note); }, [d.note]);
  useEffect(() => { if (writing) { const el = area.current!; el.focus(); el.setSelectionRange(el.value.length, el.value.length); } }, [writing]);

  const save = async () => {
    setWriting(false);
    if (text.trimEnd() === d.note || (await app.run({ op: 'note', id: d.id, text }))) setDraft('');
  };
  const paste = async (e: ClipboardEvent) => {
    const files = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith('image/'));
    if (!files.length) return;
    e.preventDefault();
    const el = area.current!;
    for (const f of files) {
      try {
        const src = await saveImage(f);
        const own = /(^|\n)$/.test(el.value.slice(0, el.selectionStart)) ? '' : '\n';
        el.setRangeText(`${own}![](${src})\n`, el.selectionStart, el.selectionEnd, 'end');
        setText(el.value);
      } catch (err) {
        app.say(String(err));
      }
    }
  };
  if (!writing) {
    return <div class="reading">{text && <Note text={text} />}<button type="button" class="link" onClick={() => setWriting(true)}>{text ? '改备注' : '写备注'}</button></div>;
  }
  return <textarea ref={area} class="writing" aria-label="备注" rows={6} placeholder="支持 Markdown，可以直接粘贴截图" value={text} onInput={(e) => setText(e.currentTarget.value)} onPaste={paste} onBlur={save}
    onKeyDown={(e) => { if (composing(e)) return; if (e.key === 'Escape' || (e.key === 'Enter' && (e.metaKey || e.ctrlKey))) { e.preventDefault(); e.stopPropagation(); e.currentTarget.blur(); } }} />;
}
