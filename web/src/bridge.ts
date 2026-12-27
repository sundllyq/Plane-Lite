// 网页和本体之间只走这一个文件。在 App 里走 Tauri，在普通浏览器里走开发用的预览服务。
import type { Chip, Detail, Op, Reply, Snapshot } from './types';

interface Tauri {
  core: { invoke<T>(cmd: string, args?: unknown): Promise<T>; convertFileSrc(path: string, protocol: string): string };
  event: { listen(name: string, f: () => void): Promise<unknown> };
}
const tauri = (window as unknown as { __TAURI__?: Tauri }).__TAURI__;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (tauri) return tauri.core.invoke<T>(cmd, args);
  const r = await fetch('/' + cmd, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw await r.text();
  return r.json();
}

export const run = (op: Op) => call<{ reply: Reply; snap: Snapshot }>('run', { op });
export const snapshot = () => call<Snapshot>('snapshot');
export const detail = (id: number) => call<Detail>('detail', { id });
export const chips = (text: string, mute: string[]) => call<Chip[]>('chips', { text, mute });

/** 没合上的看过了，清掉 */
export const forgetMissed = () => call<Snapshot>('forget_missed');

export async function saveImage(file: Blob): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (tauri) return tauri.core.invoke<string>('save_image', bytes);
  const r = await fetch('/save_image', { method: 'POST', body: bytes });
  if (!r.ok) throw await r.text();
  return r.json();
}

/** 备注里的图片只显示自己存的，别处的地址不加载 */
export function imageUrl(src: string): string {
  const name = /^uploads\/([\w.-]+)$/.exec(src)?.[1];
  if (!name) return '';
  return tauri ? tauri.core.convertFileSrc(name, 'upload') : '/uploads/' + name;
}

export function openLink(url: string) {
  if (!/^https?:\/\//.test(url)) return;
  if (tauri) void call('open_link', { url });
  else window.open(url, '_blank', 'noopener');
}

/** 别的程序（pl、浮窗）改了数据，或者过了零点 */
export function onChange(f: () => void) {
  if (tauri) {
    void tauri.event.listen('changed', f);
    return;
  }
  let last = -1;
  const look = async () => {
    const n = await call<number>('changes').catch(() => last);
    if (last >= 0 && n !== last) f();
    last = n;
  };
  void look();
  setInterval(look, 1000);
}

/** 要关窗口了：先把没存的存好，再说可以关 */
export function onClosing(save: () => Promise<unknown>) {
  if (tauri) void tauri.event.listen('closing', () => void save().finally(() => call('goodbye')));
}
