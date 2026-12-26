import { useEffect, useRef, useState } from 'preact/hooks';
import type { App } from './main';
import { chips as readChips } from './bridge';
import { Cross, Face, Plus, useDraft } from './parts';
import { composing, type Chip, type Snapshot } from './types';

/** 光标前正在打的 @…，没有就是 null */
const atOf = (text: string, caret: number) => /(?:^|[^A-Za-z0-9._])[@＠]([^\s@＠，,。；;、]*)$/.exec(text.slice(0, caret))?.[1] ?? null;

export function Capture({ app, snap }: { app: App; snap: Snapshot }) {
  const [text, setText] = useDraft('capture');
  const [mute, setMute] = useState<string[]>([]);
  const [chips, setChips] = useState<Chip[]>([]);
  const [at, setAt] = useState<string | null>(null);
  const [hi, setHi] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const seq = useRef(0);
  const now = useRef('');
  now.current = text;

  // 认时间、人和项目都由本体来做，这里只显示。标签慢了也不要紧，回车时会重新认一遍
  useEffect(() => {
    const n = ++seq.current;
    if (!text.trim()) return setChips([]);
    readChips(text, mute).then((c) => n === seq.current && setChips(c), () => {});
  }, [text, mute, snap]);

  const matches = at === null ? [] : snap.people.filter((p) => p.name.startsWith(at));
  const picks = matches.length === 1 && matches[0]!.name === at ? [] : matches.slice(0, 6);
  const pick = Math.min(hi, picks.length - 1);

  const take = (name: string) => {
    const el = input.current!, caret = el.selectionStart ?? text.length;
    const head = text.slice(0, caret).replace(/[@＠][^\s@＠，,。；;、]*$/, '@' + name + ' ');
    setText(head + text.slice(caret).replace(/^\s+/, ''));
    setAt(null);
    setHi(0);
    requestAnimationFrame(() => { el.focus({ preventScroll: true }); el.setSelectionRange(head.length, head.length); });
  };
  const send = async () => {
    if (!text.trim()) return;
    const was = text;
    setText('');
    setMute([]);
    setAt(null);
    // 没记上就把原话放回来
    if (!(await app.add(was, mute)) && !now.current) setText(was);
  };
  const keys = (e: KeyboardEvent) => {
    if (composing(e)) return;
    if (picks.length) {
      const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
      if (step || ['Enter', 'Tab', 'Escape'].includes(e.key)) {
        e.preventDefault();
        e.stopPropagation();
        if (step) setHi((pick + step + picks.length) % picks.length);
        else if (e.key === 'Escape') setAt(null);
        else take(picks[pick]!.name);
        return;
      }
    }
    if (e.key === 'Enter') { e.preventDefault(); void send(); }
  };

  return (
    <div class="capture">
      <span class="plus"><Plus /></span>
      <input ref={input} data-capture="1" aria-label="记一件事" placeholder="想到什么，写下来" autocomplete="off" spellcheck={false} value={text}
        onInput={(e) => { const el = e.currentTarget; if (!el.value) setMute([]); setText(el.value); setAt(atOf(el.value, el.selectionStart ?? el.value.length)); setHi(0); }}
        onKeyDown={keys} onBlur={() => setAt(null)} />
      {chips.length > 0 && <span class="chips">{chips.map((c) => (
        <button type="button" key={c.key} aria-label={c.hint} title={c.hint} onClick={() => { setMute(mute.concat(c.key)); input.current?.focus(); }}>{c.text}<Cross /></button>
      ))}</span>}
      {picks.length > 0 && <div class="picks">
        <div class="cap">交给谁</div>
        {picks.map((p, i) => (
          <button type="button" tabIndex={-1} key={p.name} class={i === pick ? 'on' : ''} onPointerDown={(e) => e.preventDefault()} onMouseEnter={() => setHi(i)} onClick={() => take(p.name)}><Face person={p} />{p.name}</button>
        ))}
      </div>}
    </div>
  );
}
