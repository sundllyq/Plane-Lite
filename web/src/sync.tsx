import type { App } from './main';
import type { SyncNote } from './types';

/** 同步出了要本人处理的事才出现；断网这类过一会儿自己会好的，只在侧边栏底下轻轻说一句 */
export function Notice({ app, sync }: { app: App; sync: SyncNote }) {
  const { words, act, missed } = sync;
  if (!act && !missed.length) return null;
  return (
    <section class="notice" aria-label="同步">
      {act && <p>{words}</p>}
      {missed.length > 0 && <>
        <h2>几台 Mac 同时改，有 {missed.length} 条没合上</h2>
        <ul>{missed.map((m) => <li>{m}</li>)}</ul>
        <button type="button" class="link" onClick={app.forget}>看过了，清掉</button>
      </>}
    </section>
  );
}
