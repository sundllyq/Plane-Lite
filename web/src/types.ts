export type State = 'todo' | 'doing' | 'done';
export interface Project { id: number; name: string; color: string; keywords: string[] }
export interface Person { name: string; color: string }
export interface Row {
  id: number; title: string; state: State; project_id: number | null; due: string | null; due_words: string;
  late: boolean; due_today: boolean; who: string[]; waits_for: number | null; stuck_on: string | null; why: string;
  pinned: boolean; steps_total: number; steps_left: number; author: string;
}
export interface Step { id: number; text: string; done: boolean }
export interface LogEntry { author: string; when: string; body: string }
export interface Detail extends Row { note: string; raw_text: string; steps: Step[]; log: LogEntry[] }
export interface Snapshot {
  today: string; sorted: string; projects: Project[]; people: Person[]; open: Row[]; done: Row[];
  done_counts: { project_id: number | null; given: boolean; count: number }[];
  sync: SyncNote;
}
/** 几台 Mac 同步得怎么样；一切正常就都是空的 */
export interface SyncNote { words: string; act: boolean; missed: string[] }
export interface Chip { key: string; text: string; hint: string }
export interface Reply { message: string; undo: number | null; id: number | null; item: Row | null }
export type Op = { op: string; [k: string]: unknown };

export const given = (t: Row) => t.who.length > 0;
export const shownIn = (t: Row, view: string) =>
  !view || (view === 'people' ? given(t) : view === 'none' ? t.project_id === null : String(t.project_id) === view);
export const whoWords = (who: string[]) => (who.length > 2 ? `${who[0]}等 ${who.length} 人` : who.join('、'));
export const short = (s: string, n: number) => ([...s].length > n ? [...s].slice(0, n - 1).join('') + '…' : s);
export const plusDays = (day: string, n: number) => {
  const d = new Date(day + 'T00:00:00Z');
  d.setUTCDate(d.getUTCDate() + n);
  return d.toISOString().slice(0, 10);
};
/** 周一是 0 */
export const weekday = (day: string) => (new Date(day + 'T00:00:00Z').getUTCDay() + 6) % 7;
/** 正在用输入法选字时，回车和方向键都不能当成操作 */
export const composing = (e: KeyboardEvent) => e.isComposing || e.keyCode === 229;
