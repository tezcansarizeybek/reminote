// Draws the slides of a PPTX close to how they look: boxes, pictures, tables and text in place. Charts,
// SmartArt and effects are left out of the picture, never out of the file.
import { unzipSync } from 'fflate';

const nodes = (root: Document | Element, tag: string) => Array.from(root.getElementsByTagNameNS('*', tag));
const child = (root: Element | null | undefined, ...path: string[]): Element | undefined => {
  let el = root ?? undefined;
  for (const tag of path) el = el && Array.from(el.children).find((x) => x.localName === tag);
  return el;
};
const PX = 9525;
const PICTURES: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', bmp: 'image/bmp', svg: 'image/svg+xml' };
type Box = { x: number; y: number; w: number; h: number; turn: number };
type Part = { path: string; doc: Document; rels: Map<string, { type: string; path: string }> };

export async function drawSlides(host: HTMLElement, blob: Blob, onUrl: (url: string) => void) {
  const files = unzipSync(new Uint8Array(await blob.arrayBuffer()));
  const parts = new Map<string, Part>();
  const open = (path: string): Part => {
    let part = parts.get(path);
    if (part) return part;
    const read = (p: string) => new DOMParser().parseFromString(new TextDecoder().decode(files[p]), 'application/xml');
    const relsPath = path.replace(/([^/]+)$/, '_rels/$1.rels');
    const rels = new Map((files[relsPath] ? nodes(read(relsPath), 'Relationship') : []).filter((r) => r.getAttribute('TargetMode') !== 'External').map((r) => {
      const target = r.getAttribute('Target')!;
      return [r.getAttribute('Id')!, { type: r.getAttribute('Type')!.split('/').pop()!, path: target.startsWith('/') ? target.slice(1) : new URL(target, `http://x/${path}`).pathname.slice(1) }];
    }));
    parts.set(path, (part = { path, doc: read(path), rels }));
    return part;
  };
  const linked = (part: Part | null, type: string) => {
    const path = part && [...part.rels.values()].find((r) => r.type === type)?.path;
    return path && files[path] ? open(path) : null;
  };
  const deck = open('ppt/presentation.xml');
  const sz = nodes(deck.doc, 'sldSz')[0];
  const [width, height] = [Number(sz?.getAttribute('cx') ?? 9144000) / PX, Number(sz?.getAttribute('cy') ?? 6858000) / PX];
  const rid = (el: Element, name = 'id') => Array.from(el.attributes).find((a) => a.localName === name && a.prefix)?.value ?? '';

  for (const item of nodes(deck.doc, 'sldId')) {
    const path = deck.rels.get(rid(item))?.path;
    if (!path || !files[path]) continue;
    const slide = open(path);
    const layout = linked(slide, 'slideLayout');
    const master = linked(layout, 'slideMaster');
    const theme = linked(master, 'theme');
    const scheme = theme ? nodes(theme.doc, 'clrScheme')[0] : null;
    const mapping = master ? nodes(master.doc, 'clrMap')[0] : null;

    const colour = (fill: Element | undefined): string | null => {
      const c = fill?.children[0];
      if (!c) return null;
      let hex: string | null | undefined = c.getAttribute('val');
      if (c.localName === 'sysClr') hex = c.getAttribute('lastClr');
      if (c.localName === 'schemeClr') {
        const name = mapping?.getAttribute(hex ?? '') ?? hex ?? '';
        const el = child(scheme, name)?.children[0];
        hex = el?.getAttribute('lastClr') ?? el?.getAttribute('val');
      }
      if (!hex || !/^[0-9a-f]{6}$/i.test(hex)) return null;
      const by = (tag: string) => Number(child(c, tag)?.getAttribute('val') ?? NaN) / 100_000;
      let rgb = [0, 2, 4].map((i) => parseInt(hex!.slice(i, i + 2), 16));
      if (by('lumMod') >= 0) rgb = rgb.map((v) => v * by('lumMod'));
      if (by('lumOff') >= 0) rgb = rgb.map((v) => v + 255 * by('lumOff'));
      const alpha = by('alpha');
      return `rgb(${rgb.map((v) => Math.round(Math.min(255, Math.max(0, v)))).join(' ')}${alpha >= 0 ? ` / ${alpha}` : ''})`;
    };
    const solid = (el: Element | undefined) => colour(child(el, 'solidFill'));

    const page = document.createElement('section');
    page.className = 'slide';
    page.style.cssText = `width:${width}px;height:${height}px`;
    for (const p of [slide, layout, master]) {
      const bg = p && nodes(p.doc, 'bg')[0];
      const found = bg && (solid(child(bg, 'bgPr')) ?? colour(child(bg, 'bgRef')));
      if (found) { page.style.background = found; break; }
    }

    const place = (sp: Element) => child(sp, 'nvSpPr', 'nvPr', 'ph') ?? child(sp, 'nvPicPr', 'nvPr', 'ph');
    /** The boxes of the layout and the master that a placeholder takes what it does not say itself from. */
    const parents = (sp: Element): Element[] => {
      const ph = place(sp);
      if (!ph) return [];
      const type = ph.getAttribute('type') ?? 'body';
      const idx = ph.getAttribute('idx');
      const alike = (a: string, b: string) => a === b || (/title/i.test(a) && /title/i.test(b)) || (/^(body|obj|subTitle)$/.test(a) && /^(body|obj|subTitle)$/.test(b));
      return [layout, master].flatMap((p) => {
        const all = p ? nodes(p.doc, 'sp').filter(place) : [];
        const hit = (p === layout && idx ? all.find((x) => place(x)!.getAttribute('idx') === idx) : undefined)
          ?? all.find((x) => alike(place(x)!.getAttribute('type') ?? 'body', type));
        return hit ? [hit] : [];
      });
    };
    const boxOf = (xfrm: Element | undefined): Box | null => {
      const [off, ext] = [child(xfrm, 'off'), child(xfrm, 'ext')];
      if (!off || !ext) return null;
      return { x: Number(off.getAttribute('x')) / PX, y: Number(off.getAttribute('y')) / PX, w: Number(ext.getAttribute('cx')) / PX, h: Number(ext.getAttribute('cy')) / PX, turn: Number(xfrm!.getAttribute('rot') ?? 0) / 60_000 };
    };
    const put = (box: Box, into: HTMLElement) => {
      const div = document.createElement('div');
      div.style.cssText = `position:absolute;left:${box.x}px;top:${box.y}px;width:${box.w}px;height:${box.h}px;${box.turn ? `transform:rotate(${box.turn}deg)` : ''}`;
      into.append(div);
      return div;
    };
    const text = (body: Element, sp: Element | null, into: HTMLElement) => {
      const from = sp ? parents(sp) : [];
      const type = sp && place(sp) ? place(sp)!.getAttribute('type') ?? 'body' : null;
      const styles = master && type ? nodes(master.doc, /title/i.test(type) ? 'titleStyle' : 'bodyStyle')[0] : null;
      const props = [child(body, 'bodyPr'), ...from.map((p) => child(p, 'txBody', 'bodyPr'))];
      const anchor = props.map((p) => p?.getAttribute('anchor')).find(Boolean);
      const inset = (name: string, otherwise: number) => Number(props.map((p) => p?.getAttribute(name)).find(Boolean) ?? otherwise) / PX;
      into.style.cssText += `display:flex;flex-direction:column;justify-content:${anchor === 'ctr' ? 'center' : anchor === 'b' ? 'flex-end' : 'flex-start'};padding:${inset('tIns', 45720)}px ${inset('rIns', 91440)}px ${inset('bIns', 45720)}px ${inset('lIns', 91440)}px;box-sizing:border-box;`;
      const shrink = Number(child(props[0], 'normAutofit')?.getAttribute('fontScale') ?? 100_000) / 100_000;
      for (const p of Array.from(body.children).filter((x) => x.localName === 'p')) {
        const own = child(p, 'pPr');
        const level = `lvl${Number(own?.getAttribute('lvl') ?? 0) + 1}pPr`;
        const chain = [own, child(body, 'lstStyle', level), ...from.map((f) => child(f, 'txBody', 'lstStyle', level)), child(styles, level)].filter((x) => x !== undefined);
        const say = (name: string) => chain.map((c) => c.getAttribute(name)).find((v) => v !== null);
        const line = document.createElement('p');
        const align = { ctr: 'center', r: 'end', just: 'justify' }[say('algn') ?? ''] ?? 'start';
        line.style.cssText = `margin:0;text-align:${align};padding-inline-start:${Number(say('marL') ?? 0) / PX}px`;
        const runs = Array.from(p.children).filter((x) => ['r', 'fld', 'br'].includes(x.localName));
        const bullet = chain.map((c) => Array.from(c.children).find((x) => /^bu(None|Char|AutoNum)$/.test(x.localName))).find(Boolean);
        if (runs.length && bullet && bullet.localName !== 'buNone') {
          const mark = document.createElement('span');
          mark.className = 'bullet';
          mark.textContent = bullet.localName === 'buChar' ? '•' : '–';
          line.append(mark);
        }
        const looks = (rPr: Element | undefined) => {
          const list = [rPr, ...chain.map((c) => child(c, 'defRPr'))];
          const of = (name: string) => list.map((r) => r?.getAttribute(name)).find((v) => v != null);
          const ink = list.map(solid).find(Boolean);
          return `font-size:${Number(of('sz') ?? 1800) / 75 * shrink}px;${of('b') === '1' ? 'font-weight:700;' : ''}${of('i') === '1' ? 'font-style:italic;' : ''}${(of('u') ?? 'none') !== 'none' ? 'text-decoration:underline;' : ''}${ink ? `color:${ink}` : ''}`;
        };
        line.style.cssText += `;${looks(undefined)}`;
        for (const r of runs) {
          if (r.localName === 'br') { line.append(document.createElement('br')); continue; }
          const span = document.createElement('span');
          span.style.cssText = looks(child(r, 'rPr'));
          span.textContent = child(r, 't')?.textContent ?? '';
          line.append(span);
        }
        if (!runs.length) line.append(document.createElement('br'));
        into.append(line);
      }
    };
    const draw = (tree: Element, into: HTMLElement, source: Part, own: boolean) => {
      for (const el of Array.from(tree.children)) {
        if (el.localName === 'grpSp') {
          const xfrm = child(el, 'grpSpPr', 'xfrm');
          const box = boxOf(xfrm);
          const [off, ext] = [child(xfrm, 'chOff'), child(xfrm, 'chExt')];
          if (!box) { draw(el, into, source, own); continue; }
          const outer = put(box, into);
          const inner = document.createElement('div');
          const scale = [box.w / (Number(ext?.getAttribute('cx')) / PX || box.w || 1), box.h / (Number(ext?.getAttribute('cy')) / PX || box.h || 1)];
          inner.style.cssText = `position:absolute;transform-origin:0 0;transform:scale(${scale.join(',')}) translate(${-Number(off?.getAttribute('x') ?? 0) / PX}px,${-Number(off?.getAttribute('y') ?? 0) / PX}px)`;
          outer.append(inner);
          draw(el, inner, source, own);
        } else if (el.localName === 'sp') {
          // Placeholders of the layout and the master only lend their place.
          if (!own && place(el)) continue;
          const box = [el, ...parents(el)].map((x) => boxOf(child(x, 'spPr', 'xfrm'))).find(Boolean);
          if (!box) continue;
          const div = put(box, into);
          const props = child(el, 'spPr');
          const fill = solid(props) ?? (child(props, 'noFill') || child(props, 'gradFill') ? null : colour(child(el, 'style', 'fillRef')));
          if (fill && child(el, 'style', 'fillRef')?.getAttribute('idx') !== '0') div.style.background = fill;
          else if (solid(props)) div.style.background = solid(props)!;
          const border = solid(child(props, 'ln'));
          if (border) div.style.outline = `${Math.max(1, Number(child(props, 'ln')!.getAttribute('w') ?? 9525) / PX)}px solid ${border}`;
          const shape = child(props, 'prstGeom')?.getAttribute('prst');
          if (shape === 'ellipse') div.style.borderRadius = '50%';
          if (shape === 'roundRect') div.style.borderRadius = `${Math.min(box.w, box.h) / 6}px`;
          const ink = colour(child(el, 'style', 'fontRef'));
          if (ink) div.style.color = ink;
          const body = child(el, 'txBody');
          if (body) text(body, el, div);
        } else if (el.localName === 'pic') {
          const box = [el, ...parents(el)].map((x) => boxOf(child(x, 'spPr', 'xfrm'))).find(Boolean);
          const file = source.rels.get(rid(child(el, 'blipFill', 'blip') ?? el, 'embed'))?.path;
          const mime = PICTURES[file?.split('.').pop()?.toLowerCase() ?? ''];
          if (!box || !file || !files[file] || !mime) continue;
          const img = document.createElement('img');
          img.alt = child(el, 'nvPicPr', 'cNvPr')?.getAttribute('descr') ?? '';
          img.src = URL.createObjectURL(new Blob([new Uint8Array(files[file])], { type: mime }));
          onUrl(img.src);
          img.style.cssText = 'width:100%;height:100%';
          put(box, into).append(img);
        } else if (el.localName === 'graphicFrame') {
          const box = boxOf(child(el, 'xfrm'));
          const tbl = child(el, 'graphic', 'graphicData', 'tbl');
          if (!box || !tbl) continue;
          const table = document.createElement('table');
          const cols = nodes(tbl, 'gridCol').map((c) => Number(c.getAttribute('w')) / PX);
          table.innerHTML = `<colgroup>${cols.map((w) => `<col style="width:${w}px">`).join('')}</colgroup>`;
          for (const tr of nodes(tbl, 'tr')) {
            const row = table.insertRow();
            row.style.height = `${Number(tr.getAttribute('h')) / PX}px`;
            for (const tc of nodes(tr, 'tc')) {
              if (tc.getAttribute('hMerge') === '1' || tc.getAttribute('vMerge') === '1') continue;
              const td = row.insertCell();
              td.colSpan = Number(tc.getAttribute('gridSpan') ?? 1);
              td.rowSpan = Number(tc.getAttribute('rowSpan') ?? 1);
              const fill = solid(child(tc, 'tcPr'));
              if (fill) td.style.background = fill;
              const inner = document.createElement('div');
              td.append(inner);
              const body = child(tc, 'txBody');
              if (body) text(body, null, inner);
            }
          }
          put({ ...box, h: box.h }, into).append(table);
        }
      }
    };
    const showMaster = nodes(slide.doc, 'sld')[0]?.getAttribute('showMasterSp') !== '0';
    for (const p of [master, layout, slide]) {
      const tree = p && nodes(p.doc, 'spTree')[0];
      if (tree && (p === slide || showMaster)) draw(tree, page, p, p === slide);
    }
    host.append(page);
  }
}
