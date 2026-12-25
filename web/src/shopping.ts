import { basicActions, bindRecordMenu, recordMenuButton } from './record-menu';
import { locale, t } from './i18n';
import { icons } from './icons';
// Shopping list: grouped by aisle, tick off, move what was bought into the fridge.

import { combineAmounts, FOOD, foodKey, foodLabel, guessFoodCategory, options, parseFood, unitLabel, UNITS } from './food';
import { routes } from './routes';
import { currentUid, defaultSpace, draft, remove, save, snapshot, watch, type Doc } from './sync';
import { readSpaceField, spaceBadge, spaceField } from './sharing';
import { background, esc, formDialog, num, qty, toast, val } from './ui';

export type ShoppingItem = Doc & {
  name: string;
  quantity: number | null;
  unit: string | null;
  category: string;
  checked: boolean;
  source_recipe_id?: string | null;
};

/** Adds an item, merging it into an open item of the same product as the phone does. */
export async function addToShopping(input: { name: string; quantity: number | null; unit: string | null; category?: string; source_recipe_id?: string | null; space?: string | null }) {
  let { name, quantity, unit } = input;
  if (quantity == null && unit == null) ({ name, quantity, unit } = parseFood(name));
  name = name.trim();
  if (!name) return;
  const space = input.space === undefined ? defaultSpace('shopping') : input.space;
  for (const same of snapshot<ShoppingItem>('shopping')) {
    if (same.checked || foodKey(same.name) !== foodKey(name) || (same._space ?? null) !== space) continue;
    const combined = combineAmounts(same.quantity, same.unit, quantity, unit)
      // An amount on one side only is the one to keep.
      ?? (quantity == null ? { quantity: same.quantity, unit: same.unit } : same.quantity == null ? { quantity, unit } : null);
    if (combined) return save('shopping', { ...same, ...combined });
    // "2 kg" and "3 pcs" cannot be added up: they stay two items.
  }
  return save('shopping', draft<ShoppingItem>('shopping', {
      name,
      quantity,
      unit,
      category: input.category && input.category !== 'other' ? input.category : guessFoodCategory(name),
      source_recipe_id: input.source_recipe_id ?? null,
      _space: space,
  }));
}

export function openShoppingEditor() {
  const uid = currentUid();
  const dlg = formDialog({
    title: t("create.alisverise_urun_ekle"),
    body: `<label class="field">${t("shopping.urunler")}<textarea name="products" rows="4" required placeholder="${esc(t("shopping.orn_sut_1_kg_domates"))}"></textarea></label>
      ${spaceField('shopping', draft('shopping'))}
      <div class="hint" role="status"></div>`,
    onSubmit: (form) => {
      const textarea = form.elements.namedItem('products') as HTMLTextAreaElement;
      const submit = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
      const status = form.querySelector<HTMLElement>('[role=status]')!;
      const products = val(form, 'products').split(/[\n;]|(?<!\d),|,(?!\d)/).map((product) => product.trim()).filter(Boolean);
      if (submit.disabled || !products.length) return false;
      submit.disabled = true;
      textarea.readOnly = true;
      status.textContent = t("ai.kaydediliyor");
      void (async () => {
        try {
          for (const [index, name] of products.entries()) {
            if (!dlg.open || uid !== currentUid()) return;
            await addToShopping({ name, quantity: null, unit: null, space: readSpaceField(form, draft('shopping')) });
            textarea.value = products.slice(index + 1).join('\n');
          }
          dlg.close();
        } catch {
          status.textContent = t("shopping.urunler_kaydedilemedi_kalanlari_tekrar_deneyebilirsi");
        } finally {
          submit.disabled = false;
          textarea.readOnly = false;
        }
      })();
      return false;
    },
  });
}

function editItem(item: ShoppingItem) {
  formDialog({
    title: t("fridge.urunu_duzenle"),
    body: `<div class="form-grid">
      <label class="field full">${t("fridge.urun")} <input name="name" required value="${esc(item.name)}"></label>
      <label class="field">${t("fridge.miktar")} <input name="quantity" inputmode="decimal" value="${item.quantity ?? ''}"></label>
      <label class="field">${t("fridge.birim")} <select name="unit"><option value="">—</option>${options(Object.fromEntries(UNITS.map((u) => [u, unitLabel(u)])), item.unit ?? '')}</select></label>
      <label class="field full">${t("expense-import.kategori")} <select name="category">${options(FOOD, item.category)}</select></label>
      ${spaceField('shopping', item)}
    </div>`,
    onDelete: () => background(remove('shopping', item.id, item), t("expenses.silinemedi")),
    onSubmit: (f) => {
      const name = val(f, 'name');
      if (!name) return false;
      background(save('shopping', { ...item, _space: readSpaceField(f, item), name, quantity: num(f, 'quantity'), unit: val(f, 'unit') || null, category: val(f, 'category') }));
    },
  });
}

routes.shopping = (host, ctx) => {
  let items: ShoppingItem[] = [];
  host.innerHTML = `
    <div class="page-head"><h2 class="module-heading">${t("shopping.alisveris_listesi", { p0: (icons.cart) })}</h2>
      <button class="btn" id="clear">${t("shopping.alinanlari_sil")}</button>
      <button class="btn primary" id="checkout">${t("shopping.alinanlari_buzdolabina_tasi")}</button></div>
    <div class="shopping-tools"><button type="button" class="btn small" id="barcode">${icons.barcode}${esc(t('barcode.okut'))}</button></div>
    <div id="lists"></div>`;
  host.querySelector('#barcode')!.addEventListener('click', async () => {
    try {
      const { openBarcode } = await import('./barcode-scan');
      openBarcode(({ name, category }) => {
        void background(addToShopping({ name, quantity: 1, unit: 'pcs', category }));
        return t('fridge.alisveris_listesine_eklendi', { p0: name });
      });
    } catch {
      toast(t('scan.failed'));
    }
  });
  const lists = host.querySelector<HTMLElement>('#lists')!;
  const order = Object.keys(FOOD);
  const actions = host.querySelector<HTMLElement>('.page-head')!;

  const render = () => {
    actions.classList.toggle('hidden', !items.some((i) => i.checked));
    const q = ctx.query().toLocaleLowerCase(locale());
    const shown = items.filter((i) => !q || i.name.toLocaleLowerCase(locale()).includes(q));
    if (!shown.length) {
      lists.innerHTML = `<div class="empty">${items.length ? t("fridge.eslesen_urun_yok") : t("shopping.liste_bos_ekle_ile_urun_ekleyin")}</div>`;
      return;
    }
    const open = shown.filter((i) => !i.checked), done = shown.filter((i) => i.checked);
    const groups = new Map<string, ShoppingItem[]>();
    for (const i of open) groups.set(i.category, [...(groups.get(i.category) ?? []), i]);
    const row = (i: ShoppingItem) => `<div class="item${i.checked ? ' checked' : ''}" data-id="${i.id}" tabindex="0">
        <input type="checkbox" ${i.checked ? 'checked' : ''} aria-label="${esc(t("shopping.alindi"))}">
        <div class="grow"><div class="name">${esc(i.name)}</div>${i.quantity != null || i.unit ? `<div class="sub">${esc(qty(i.quantity, unitLabel(i.unit)))}</div>` : ''}${spaceBadge(i)}</div>
        ${recordMenuButton()}
      </div>`;
    lists.innerHTML =
      [...groups.entries()]
        .sort(([a], [b]) => (order.indexOf(a) + 1 || 99) - (order.indexOf(b) + 1 || 99))
        .map(([cat, rows]) => `<div class="list"><div class="list-title">${esc(foodLabel(cat))} <span>${rows.length}</span></div>${rows.sort((a, b) => a.name.localeCompare(b.name, 'tr')).map(row).join('')}</div>`)
        .join('') +
      (done.length ? `<div class="list"><div class="list-title">${t("shopping.alindi")} <span>${done.length}</span></div>${done.map(row).join('')}</div>` : '');
  };

  bindRecordMenu(lists, 'shopping', (id) => items.find((item) => item.id === id), editItem, (item) => {
    const [edit, del] = basicActions('shopping', item, editItem);
    return [edit, {
      label: item.checked ? t("shopping.alinmadi_olarak_isaretle") : t("shopping.alindi_olarak_isaretle"),
      icon: item.checked ? icons.undo : icons.check,
      hint: 'X',
      run: () => background(save('shopping', { ...item, checked: !item.checked })),
    }, del];
  });
  lists.addEventListener('click', (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('.item');
    const item = items.find((i) => i.id === el?.dataset.id);
    if (!item) return;
    if ((e.target as HTMLElement).matches('input[type=checkbox]')) {
      background(save('shopping', { ...item, checked: (e.target as HTMLInputElement).checked }));
    } else editItem(item);
  });
  host.querySelector('#clear')!.addEventListener('click', () => {
    const done = items.filter((i) => i.checked);
    if (!done.length || !confirm(t("shopping.alinmis_urun_listeden_silinsin_mi", { p0: (done.length) }))) return;
    done.forEach((i) => background(remove('shopping', i.id, i)));
  });
  host.querySelector('#checkout')!.addEventListener('click', () => {
    const done = items.filter((i) => i.checked);
    if (!done.length) return toast(t("shopping.once_alinan_urunleri_isaretleyin"));
    for (const i of done) {
      background(
        save('fridge', draft('fridge', { name: i.name, quantity: i.quantity ?? 1, unit: i.unit ?? 'pcs', category: i.category, expires_at: null })).then(() =>
          remove('shopping', i.id, i),
        ),
      );
    }
    toast(t("shopping.urun_buzdolabina_tasindi", { p0: (done.length) }));
  });
  const stop = watch<ShoppingItem>('shopping', (docs) => {
    items = docs;
    render();
  });
  return { stop, refresh: render, searchPlaceholder: t("shopping.listede_ara") };
};
