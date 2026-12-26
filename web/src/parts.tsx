import { useState } from 'preact/hooks';
import type { Person, Snapshot, State } from './types';

export const Tick = ({ size = 10 }: { size?: number }) => (
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2 5.3L4.2 7.5 8 3" /></svg>
);
export const Cross = ({ size = 8 }: { size?: number }) => (
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 8 8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><path d="M1 1l6 6M7 1L1 7" /></svg>
);
export const Plus = ({ size = 16, w = 2 }: { size?: number; w?: number }) => (
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width={w} stroke-linecap="round"><path d="M8 2.5v11M2.5 8h11" /></svg>
);

export const Ball = ({ state, small, pop }: { state: State; small?: boolean; pop?: boolean }) => (
  <span class={`ball ${state}${small ? ' small' : ''}${pop ? ' pop' : ''}`}>{state === 'done' && <Tick size={small ? 9 : 10} />}</span>
);

export const tint = (color: string) => `var(--p-${color})`;
export const Dot = ({ color }: { color: string }) => <span aria-hidden="true" class="dot" style={{ background: tint(color) }} />;

export const personOf = (s: Snapshot, name: string): Person => s.people.find((p) => p.name === name) ?? { name, color: '#6e6200' };
export const Face = ({ person, small }: { person: Person; small?: boolean }) => (
  <span aria-hidden="true" class={'face' + (small ? ' small' : '')} style={{ background: person.color }}><span>{[...person.name][0]}</span>{!small && <Tick size={11} />}</span>
);

/** 还没发出去的话，关掉窗口再打开也还在 */
export function useDraft(key: string): [string, (v: string) => void] {
  const [text, set] = useState(() => localStorage.getItem('draft-' + key) ?? '');
  return [text, (v) => {
    set(v);
    if (v) localStorage.setItem('draft-' + key, v);
    else localStorage.removeItem('draft-' + key);
  }];
}
