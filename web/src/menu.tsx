import type { App } from './main';
import { composing } from './types';

export interface Item {
  label?: string; on?: boolean; dot?: string; act?: () => void; sep?: boolean;
  /** 可以打字的一项 */
  field?: 'text' | 'date'; value?: string; send?: (v: string) => void;
}
export interface MenuState { x: number; y: number; w: number; items: Item[] }

/** 菜单贴着点的地方，下面放不下就放上面 */
export function placeMenu(el: Element, items: Item[], w: number): MenuState {
  const a = el.getBoundingClientRect();
  const h = Math.min(innerHeight - 16, items.reduce((n, i) => n + (i.sep ? 11 : i.field ? 36 : 28), 12));
  let y = a.bottom + 4;
  if (y + h > innerHeight - 8) y = Math.max(8, a.top - h - 4);
  if (y + h > innerHeight - 8) y = innerHeight - 8 - h;
  return { x: Math.max(8, Math.min(a.left, innerWidth - w - 8)), y, w, items };
}

export function Menu({ app, menu, today }: { app: App; menu: MenuState; today: string }) {
  const send = (i: Item, v: string) => { app.menuOff(); i.send!(v); };
  return (
    <div class="menu-layer">
      <button type="button" tabIndex={-1} aria-label="关闭菜单" onClick={app.menuOff} />
      <div class="menu" data-menu="1" style={{ left: menu.x + 'px', top: menu.y + 'px', width: menu.w + 'px' }}>
        {menu.items.map((i) => i.sep ? <div role="separator" />
          : i.field ? <div class="field"><input type={i.field} aria-label={i.label} placeholder={i.label} defaultValue={i.value}
            onKeyDown={(e) => { const v = e.currentTarget.value.trim(); if (composing(e) || e.key !== 'Enter' || !v) return; e.preventDefault(); e.stopPropagation(); send(i, v); }}
            onChange={(e) => { const v = e.currentTarget.value; if (i.field === 'date' && v >= today) send(i, v); }} /></div>
          : <button type="button" onClick={() => { app.menuOff(); i.act!(); }}>
              <span class="mark" aria-hidden="true">{i.on ? '✓' : ''}</span>
              {i.dot && <span class="dot" aria-hidden="true" style={{ background: i.dot }} />}
              <span class="cut">{i.label}</span>
            </button>)}
      </div>
    </div>
  );
}
