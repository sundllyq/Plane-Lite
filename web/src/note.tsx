// 备注的排版：直接生成界面元素，不拼 HTML，所以备注里写什么都不会被当成代码执行
import type { ComponentChildren } from 'preact';
import { imageUrl, openLink } from './bridge';

const INLINE = /(`[^`]+`)|!\[([^\]]*)\]\(([^)\s]+)\)|\[([^\]]+)\]\(([^)\s]+)\)|\*\*([^*]+)\*\*|(https?:\/\/[^\s<>()（），。；、]+)/g;

function link(url: string, text: string) {
  return <a href={url} onClick={(e) => { e.preventDefault(); openLink(url); }}>{text}</a>;
}

function inline(s: string): ComponentChildren[] {
  const out: ComponentChildren[] = [];
  let last = 0;
  for (const m of s.matchAll(INLINE)) {
    if (m.index > last) out.push(s.slice(last, m.index));
    if (m[1]) out.push(<code>{m[1].slice(1, -1)}</code>);
    else if (m[3]) out.push(imageUrl(m[3]) ? <img src={imageUrl(m[3])} alt={m[2] || '截图'} /> : link(m[3], m[2] || m[3]));
    else if (m[5]) out.push(link(m[5], m[4]!));
    else if (m[6]) out.push(<strong>{m[6]}</strong>);
    else out.push(link(m[7]!, m[7]!));
    last = m.index + m[0].length;
  }
  if (last < s.length) out.push(s.slice(last));
  return out;
}

const cells = (l: string) => l.trim().replace(/^\||\|$/g, '').split('|').map((c) => c.trim());

export function Note({ text }: { text: string }) {
  const lines = text.split('\n');
  const out: ComponentChildren[] = [];
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i]!;
    if (/^\s*```/.test(l)) {
      const body: string[] = [];
      for (i++; i < lines.length && !/^\s*```/.test(lines[i]!); i++) body.push(lines[i]!);
      out.push(<pre>{body.join('\n')}</pre>);
      continue;
    }
    if (l.includes('|') && /^\s*\|?[\s:|-]*-[\s:|-]*$/.test(lines[i + 1] ?? '')) {
      const head = cells(l), rows: string[][] = [];
      for (i += 2; i < lines.length && lines[i]!.includes('|'); i++) rows.push(cells(lines[i]!));
      i--;
      out.push(
        <div class="table"><table>
          <thead><tr>{head.map((c) => <th>{inline(c)}</th>)}</tr></thead>
          <tbody>{rows.map((r) => <tr>{head.map((_, k) => <td>{inline(r[k] ?? '')}</td>)}</tr>)}</tbody>
        </table></div>,
      );
      continue;
    }
    const h = /^#{1,6}\s+(.*)/.exec(l), li = /^(\s*)([-*]|\d+[.)])\s+(?:\[([ xX])\]\s+)?(.*)/.exec(l), q = /^>\s?(.*)/.exec(l);
    if (h) out.push(<h3>{inline(h[1]!)}</h3>);
    else if (/^\s*(-{3,}|\*{3,})\s*$/.test(l)) out.push(<hr />);
    else if (li) {
      const mark = li[3] ? (li[3] === ' ' ? '☐' : '☑') : /\d/.test(li[2]!) ? li[2] : '•';
      out.push(<div class="li" style={{ marginLeft: Math.min(li[1]!.length, 8) * 8 + 'px' }}><span>{mark}</span><span>{inline(li[4]!)}</span></div>);
    } else if (q) out.push(<blockquote>{inline(q[1]!)}</blockquote>);
    else if (l.trim()) out.push(<p>{inline(l)}</p>);
  }
  return <div class="note">{out}</div>;
}
