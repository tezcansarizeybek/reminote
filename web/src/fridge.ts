import './fridge-scan.css';
import { basicActions, bindRecordMenu, recordMenuButton } from './record-menu';
import { locale, t } from './i18n';
import { icons } from './icons';
// Fridge: what is at home, soonest expiry first, with quick consume and send-to-shopping.

import { daysLeft, FOOD, foodLabel, guessFoodCategory, options, parseFood, unitLabel, UNITS } from './food';
import { routes } from './routes';
import { addToShopping } from './shopping';
import { draft, remove, save, watch, type Doc } from './sync';
import { readSpaceField, spaceBadge, spaceField } from './sharing';
import { background, emptyState, esc, fmtDay, formDialog, num, qty, toast, toLocalInput, val } from './ui';

export type FridgeItem = Doc & { name: string; quantity: number; unit: string; category: string; expires_at: string | null };

const expiryPill = (iso: string | null) => {
  const d = daysLeft(iso);
  if (d === Infinity) return '';
  if (d < 0) return `<span class="pill bad">${t("fridge.tarihi_gecti")}</span>`;
  if (d === 0) return `<span class="pill bad">${t("fridge.bugun_son")}</span>`;
  if (d <= 3) return `<span class="pill bad">${t("fridge.gun_kaldi", { p0: (d) })}</span>`;
  return `<span class="pill" title="${fmtDay(iso!)}">${t("fridge.gun", { p1: (d) })}</span>`;
};

export function editFridgeItem(existing: FridgeItem | null, preset: Partial<FridgeItem> = {}, saved?: (item: FridgeItem) => void) {
  const item = existing ?? draft<FridgeItem>('fridge', { quantity: 1, unit: 'pcs', category: 'other', expires_at: null, ...preset } as Partial<FridgeItem>);
  formDialog({
    title: existing ? t("fridge.urunu_duzenle") : t("fridge.buzdolabina_ekle"),
    body: `<div class="form-grid">
      <label class="field full">${t("fridge.urun")} <input name="name" required value="${esc(item.name ?? '')}" placeholder="${esc(t("fridge.or_1_kg_domates"))}"></label>
      <label class="field">${t("fridge.miktar")} <input name="quantity" inputmode="decimal" value="${item.quantity ?? ''}"></label>
      <label class="field">${t("fridge.birim")} <select name="unit">${options(Object.fromEntries(UNITS.map((u) => [u, unitLabel(u)])), item.unit ?? 'pcs')}</select></label>
      <label class="field">${t("expense-import.kategori")} <select name="category">${options(FOOD, item.category)}</select></label>
      <label class="field">${t("fridge.son_kullanma")} <input type="date" name="expires_at" value="${toLocalInput(item.expires_at, true)}"></label>
      ${spaceField('fridge', item)}
    </div>`,
    onDelete: existing ? () => background(remove('fridge', existing.id, existing), t("expenses.silinemedi")) : undefined,
    onSubmit: (f) => {
      let name = val(f, 'name');
      let quantity = num(f, 'quantity');
      let unit = val(f, 'unit');
      if (!existing) {
        const parsed = parseFood(name);
        if (parsed.quantity != null && quantity === item.quantity) ({ name, quantity, unit } = { name: parsed.name, quantity: parsed.quantity, unit: parsed.unit ?? unit });
      }
      if (!name) return false;
      let category = val(f, 'category');
      if (!existing && category === 'other') category = guessFoodCategory(name);
      const date = val(f, 'expires_at');
      const record: FridgeItem = { ...item, _space: readSpaceField(f, item), name, quantity: quantity ?? 1, unit, category, expires_at: date ? new Date(`${date}T23:59:00`).toISOString() : null };
      background(save('fridge', record));
      saved?.(record);
    },
  });
}

/** Reads a barcode, then asks for the amount and the date; a name corrected there is remembered. */
export async function scanBarcode() {
  try {
    const { openBarcode, rememberProduct } = await import('./barcode-scan');
    openBarcode(({ code, name, category }) => {
      editFridgeItem(null, { name, category }, (item) => rememberProduct(code, item.name, item.category));
    });
  } catch {
    toast(t('scan.failed'));
  }
}

routes.fridge = (host, ctx) => {
  let items: FridgeItem[] = [];
  let filter: 'all' | 'soon' = 'all';
  host.innerHTML = `
    <form class="line-add"><input name="name" autocomplete="off" enterkeyhint="done" aria-label="${esc(t("fridge.buzdolabina_ekle"))}" placeholder="${esc(t("fridge.or_1_kg_domates"))}">
      <button class="btn primary">${icons.plus}<span class="hide-narrow">${esc(t('admin.ekle'))}</span></button></form>
    <div class="page-head"><h2 class="module-heading">${t("fridge.buzdolabi", { p0: (icons.refrigerator) })}</h2>
      <div class="seg"><button type="button" class="on" data-f="all" aria-pressed="true">${t("fridge.tumu")}</button><button type="button" data-f="soon" aria-pressed="false">${t("fridge.tarihi_yakin")}</button></div>
      <button type="button" class="btn small fridge-camera" data-scan>${icons.camera}${esc(t('scan.title'))}</button>
      <button type="button" class="btn small fridge-camera" data-barcode>${icons.barcode}${esc(t('barcode.okut'))}</button></div>
    <div id="lists"></div>`;
  // A product in one line; its date is set by opening it.
  host.querySelector<HTMLFormElement>('.line-add')!.addEventListener('submit', (e) => {
    e.preventDefault();
    const line = (e.currentTarget as HTMLFormElement).querySelector('input')!, text = line.value.trim();
    if (!text) return;
    const { name, quantity, unit } = parseFood(text);
    line.value = '';
    background(save('fridge', draft<FridgeItem>('fridge', { name, quantity: quantity ?? 1, unit: unit ?? 'pcs', category: guessFoodCategory(name), expires_at: null })));
  });
  let scanner: HTMLDialogElement | undefined;
  host.querySelector('[data-scan]')!.addEventListener('click', async () => {
    try {
      const { openScanner } = await import('./fridge-scan');
      if (host.isConnected && !scanner?.open) scanner = openScanner();
    } catch {
      toast(t('scan.failed'));
    }
  });
  host.querySelector('[data-barcode]')!.addEventListener('click', () => void scanBarcode());
  const lists = host.querySelector<HTMLElement>('#lists')!;

  const render = () => {
    const q = ctx.query().toLocaleLowerCase(locale());
    const shown = items
      .filter((i) => (filter === 'soon' ? daysLeft(i.expires_at) <= 3 : true))
      .filter((i) => !q || `${i.name} ${foodLabel(i.category)}`.toLocaleLowerCase(locale()).includes(q))
      .sort((a, b) => daysLeft(a.expires_at) - daysLeft(b.expires_at) || a.name.localeCompare(b.name, 'tr'));
    if (!shown.length) {
      lists.innerHTML = emptyState(items.length ? icons.search : icons.refrigerator, items.length ? t("fridge.eslesen_urun_yok") : t("fridge.buzdolabi_bos_ekle_ile_urun_ekleyin"));
      return;
    }
    const groups = new Map<string, FridgeItem[]>();
    for (const i of shown) groups.set(i.category, [...(groups.get(i.category) ?? []), i]);
    const order = Object.keys(FOOD);
    lists.innerHTML = `<div class="list-columns">${[...groups.entries()]
      .sort(([a], [b]) => (order.indexOf(a) + 1 || 99) - (order.indexOf(b) + 1 || 99))
      .map(
        ([cat, rows]) => `<div class="list"><div class="list-title">${esc(foodLabel(cat))} <span>${rows.length}</span></div>${rows
          .map(
            (i) => `<div class="item" data-id="${i.id}" tabindex="0">
              <div class="grow"><div class="name">${esc(i.name)}</div><div class="sub">${esc(qty(i.quantity, unitLabel(i.unit)))}${spaceBadge(i)}</div></div>
              ${expiryPill(i.expires_at)}
              <button class="icon-btn" data-act="use" aria-label="${esc(t("fridge.1_kullan", { p4: unitLabel(i.unit) }))}" title="${esc(t("fridge.1_kullan", { p4: unitLabel(i.unit) }))}">−</button>
              <button class="icon-btn" data-act="shop" aria-label="${esc(t("fridge.alisveris_listesine_ekle"))}" title="${esc(t("fridge.alisveris_listesine_ekle"))}">${icons.cart}</button>
              ${recordMenuButton()}
            </div>`,
          )
          .join('')}</div>`,
      )
      .join('')}</div>`;
  };

  const toShopping = (item: FridgeItem) => {
    void background(addToShopping({ name: item.name, quantity: null, unit: null, category: item.category }));
    toast(t("fridge.alisveris_listesine_eklendi", { p0: (item.name) }));
  };
  bindRecordMenu<FridgeItem>(lists, 'fridge', (id) => items.find((item) => item.id === id), editFridgeItem, (item) => {
    const [edit, del] = basicActions('fridge', item, editFridgeItem);
    return [edit, { label: t("fridge.alisveris_listesine_ekle"), icon: icons.cart, hint: 'S', run: () => toShopping(item) }, del];
  });
  lists.addEventListener('click', (e) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>('.item');
    const item = items.find((i) => i.id === row?.dataset.id);
    if (!item) return;
    const act = (e.target as HTMLElement).closest<HTMLElement>('[data-act]')?.dataset.act;
    if (act === 'use') {
      const step = ['g', 'ml'].includes(item.unit) ? Math.min(100, item.quantity) : 1;
      const left = Math.round((item.quantity - step) * 1000) / 1000;
      background(left <= 0 ? remove('fridge', item.id, item) : save('fridge', { ...item, quantity: left }));
      if (left <= 0) toast(t("fridge.bitti", { p0: (item.name) }));
    } else if (act === 'shop') toShopping(item);
    else editFridgeItem(item);
  });
  host.querySelectorAll<HTMLButtonElement>('[data-f]').forEach((b) =>
    b.addEventListener('click', () => {
      filter = b.dataset.f as typeof filter;
      host.querySelectorAll('[data-f]').forEach((x) => {
        x.classList.toggle('on', x === b);
        x.setAttribute('aria-pressed', String(x === b));
      });
      render();
    }),
  );
  const stop = watch<FridgeItem>('fridge', (docs) => {
    items = docs;
    render();
  });
  return { stop: () => { scanner?.close(); stop(); }, refresh: render, searchPlaceholder: t("fridge.buzdolabinda_ara") };
};
