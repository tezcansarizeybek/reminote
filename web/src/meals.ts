import './meals.css';
import { basicActions, bindRecordMenu, recordMenuButton, type MenuAction } from './record-menu';
import { locale, t } from './i18n';
import { icons } from './icons';
// Weekly meal plan: Monday–Sunday × breakfast, lunch, dinner, snack. A slot holds a recipe or free text;
// the week's recipes feed "add what is missing to shopping".

import { unitLabel } from './food';
import type { FridgeItem } from './fridge';
import { addDays, copiedWeek, dateKey, fromKey, missingIngredients, neededIngredients, servingsOf, weekDays, weekStart, type Needed } from './meal-plan';
import type { Recipe } from './recipes';
import { routes } from './routes';
import { addIngredientsToShopping } from './recipe-shopping';
import type { ShoppingItem } from './shopping';
import { draft, remove, save, snapshot, watch, type Doc } from './sync';
import { readSpaceField, spaceBadge, spaceField } from './sharing';
import { background, esc, formDialog, num, qty, toast, val } from './ui';

export const SLOTS = ['breakfast', 'lunch', 'dinner', 'snack'] as const;
export type Slot = typeof SLOTS[number];
export type Meal = Doc & { date: string; slot: Slot; recipe_id: string | null; title: string; servings: number | null; note: string };

export const slotLabel = (s: string) =>
  ({ breakfast: t('meals.kahvalti'), lunch: t('meals.ogle'), dinner: t('meals.aksam'), snack: t('meals.ara_ogun') })[s] ?? s;

const asSlot = (s: unknown): Slot => (SLOTS.includes(s as Slot) ? (s as Slot) : 'dinner');

/** The week on screen; kept while the user visits other modules. */
let shownWeek = weekStart(new Date());

const amount = (n: Needed) => qty(n.quantity, unitLabel(n.unit));

/** Adds a meal to a slot (or edits one): pick a recipe from a searchable list or type a name. */
export function editMeal(existing: Meal | null, preset: { date?: string; slot?: Slot } = {}) {
  const today = dateKey(new Date());
  const meal = existing ?? draft<Meal>('meals', {
    date: preset.date ?? (weekDays(shownWeek).includes(today) ? today : shownWeek), slot: preset.slot ?? 'dinner', recipe_id: null, title: '', servings: null, note: '',
  } as Partial<Meal>);
  const recipes = snapshot<Recipe>('recipes')
    .filter((r) => typeof r.title === 'string' && r.title.trim())
    .sort((a, b) => a.title.localeCompare(b.title, locale()));
  let picked = recipes.find((r) => r.id === meal.recipe_id) ?? null;

  const dlg = formDialog({
    title: existing ? t('meals.ogunu_duzenle') : t('meals.ogun_ekle'),
    body: `<div class="form-grid">
        <label class="field">${t('meals.gun')} <input type="date" name="date" required value="${esc(meal.date)}"></label>
        <label class="field">${t('meals.ogun')} <select name="slot">${SLOTS.map((s) => `<option value="${s}"${s === meal.slot ? ' selected' : ''}>${esc(slotLabel(s))}</option>`).join('')}</select></label>
      </div>
      <div class="field meal-pick">
        <label for="mealSearch">${t('meals.tariflerden_sec')}</label>
        <input type="search" id="mealSearch" name="q" autocomplete="off" placeholder="${esc(t('meals.tariflerde_ara'))}"${recipes.length ? '' : ' disabled'}>
        <div class="meal-recipes" role="listbox" aria-label="${esc(t('meals.tariflerden_sec'))}"></div>
      </div>
      <label class="field">${t('meals.ya_da_yaz')} <input name="title" maxlength="120" value="${esc(meal.title)}" placeholder="${esc(t('meals.orn_disarida_yemek'))}"></label>
      <div class="form-grid">
        <label class="field">${t('meals.kisi_sayisi')} <input name="servings" inputmode="numeric" value="${meal.servings ?? ''}"></label>
        <label class="field">${t('meals.not')} <input name="note" maxlength="200" value="${esc(meal.note ?? '')}"></label>
        ${spaceField('meals', meal)}
      </div>
      <p class="hint" role="status"></p>`,
    onDelete: existing ? () => background(remove('meals', existing.id, existing), t('expenses.silinemedi')) : undefined,
    onSubmit: (form) => {
      const typed = val(form, 'title');
      const recipe = picked && (!typed || typed === picked.title) ? picked : null;
      const title = typed || recipe?.title || '';
      const date = val(form, 'date');
      if (!title || !/^\d{4}-\d{2}-\d{2}$/.test(date)) {
        form.querySelector<HTMLElement>('[role=status]')!.textContent = t('meals.tarif_secin_ya_da_yazin');
        return false;
      }
      const servings = num(form, 'servings');
      background(save('meals', {
        ...meal,
        _space: readSpaceField(form, meal),
        date,
        slot: asSlot(val(form, 'slot')),
        recipe_id: recipe?.id ?? null,
        title,
        servings: servings && servings > 0 ? Math.round(servings * 10) / 10 : null,
        note: val(form, 'note'),
      }));
    },
  });

  const search = dlg.querySelector<HTMLInputElement>('#mealSearch')!;
  const list = dlg.querySelector<HTMLElement>('.meal-recipes')!;
  const titleInput = dlg.querySelector<HTMLInputElement>('input[name=title]')!;
  const servingsInput = dlg.querySelector<HTMLInputElement>('input[name=servings]')!;
  const matches = () => {
    const q = search.value.trim().toLocaleLowerCase(locale());
    return recipes.filter((r) => !q || r.title.toLocaleLowerCase(locale()).includes(q)).slice(0, 40);
  };
  const draw = () => {
    if (!recipes.length) {
      list.innerHTML = `<p class="hint">${t('meals.tarif_yok')}</p>`;
      return;
    }
    const shown = matches();
    if (picked && !shown.includes(picked)) shown.unshift(picked);
    list.innerHTML = shown.length
      ? shown.map((r) => `<button type="button" role="option" class="meal-recipe${r === picked ? ' on' : ''}" aria-selected="${r === picked}" data-recipe="${esc(r.id)}">
          ${icons.book}<span class="grow">${esc(r.title)}</span>${r.servings ? `<small>${esc(r.servings)}</small>` : ''}</button>`).join('')
      : `<p class="hint">${t('recipes.eslesen_tarif_yok')}</p>`;
  };
  const pick = (r: Recipe | null) => {
    picked = r;
    if (r) titleInput.value = r.title;
    servingsInput.placeholder = r ? String(servingsOf(r.servings) ?? '') : '';
    draw();
  };
  list.addEventListener('click', (e) => {
    const id = (e.target as HTMLElement).closest<HTMLElement>('[data-recipe]')?.dataset.recipe;
    const r = recipes.find((x) => x.id === id) ?? null;
    pick(r === picked ? null : r);
  });
  search.addEventListener('input', draw);
  search.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter') return;
    // Enter in the search box picks the first match rather than submitting half-filled.
    e.preventDefault();
    const first = matches()[0];
    if (first) pick(first);
  });
  titleInput.addEventListener('input', () => {
    if (picked && titleInput.value.trim() !== picked.title) {
      picked = null;
      draw();
    }
  });
  pick(picked);
  (recipes.length && !existing ? search : titleInput).focus();
}

/** The week's missing ingredients in a checklist; the ticked ones go to the shopping list. */
function confirmMissing(missing: Needed[]) {
  formDialog({
    title: t('meals.alisverise_eklenecekler'),
    submitLabel: t('recipes.alisverise_ekle'),
    body: `<p class="hint">${t('meals.eksik_aciklama')}</p>
      <div class="meal-missing">${missing.map((n, i) => `<label class="meal-missing-row">
          <input type="checkbox" name="pick" value="${i}" checked>
          <span class="grow"><b>${esc(n.name)}</b>${n.quantity != null || n.unit ? ` <span class="amount">${esc(amount(n))}</span>` : ''}
            <small>${esc(n.recipes.join(', '))}</small></span></label>`).join('')}</div>`,
    onSubmit: (form) => {
      const chosen = [...form.querySelectorAll<HTMLInputElement>('input[name=pick]:checked')].map((c) => missing[Number(c.value)]);
      if (!chosen.length) return;
      void background(addIngredientsToShopping(chosen, chosen.length === 1 ? chosen[0].recipe_id : null)
        .then((n) => toast(t('recipes.malzeme_alisveris_listesine_eklendi', { p0: n }))));
    },
  });
}

routes.meals = (host, ctx) => {
  let meals: Meal[] = [];
  let recipes: Recipe[] = snapshot<Recipe>('recipes');
  let fridge: FridgeItem[] = snapshot<FridgeItem>('fridge');
  let shopping: ShoppingItem[] = snapshot<ShoppingItem>('shopping');

  host.innerHTML = `
    <div class="page-head"><h2 class="module-heading">${icons.utensils}${esc(t('nav.yemek_plani'))}</h2></div>
    <div class="meal-toolbar">
      <div class="meal-nav">
        <button type="button" class="icon-btn prev" data-week="-7" aria-label="${esc(t('meals.onceki_hafta'))}" title="${esc(t('meals.onceki_hafta'))}">${icons.chevron}</button>
        <button type="button" class="btn small" data-week="0">${t('meals.bu_hafta')}</button>
        <button type="button" class="icon-btn" data-week="7" aria-label="${esc(t('meals.sonraki_hafta'))}" title="${esc(t('meals.sonraki_hafta'))}">${icons.chevron}</button>
        <b class="meal-range" aria-live="polite"></b>
      </div>
      <span class="spacer"></span>
      <button type="button" class="btn" id="copyWeek">${icons.copy}<span>${t('meals.gecen_haftayi_kopyala')}</span></button>
      <button type="button" class="btn primary" id="toShopping">${icons.cart}<span>${t('meals.eksikleri_alisverise_ekle')}</span></button>
    </div>
    <p class="meal-summary"></p>
    <div class="meal-week"></div>`;
  const week = host.querySelector<HTMLElement>('.meal-week')!;
  const summary = host.querySelector<HTMLElement>('.meal-summary')!;
  const range = host.querySelector<HTMLElement>('.meal-range')!;

  const days = () => weekDays(shownWeek);
  const inWeek = (start: string) => {
    const keys = new Set(weekDays(start));
    return meals.filter((m) => keys.has(m.date));
  };
  const copyWeek = host.querySelector<HTMLButtonElement>('#copyWeek')!;
  const toShopping = host.querySelector<HTMLButtonElement>('#toShopping')!;
  const copiesForWeek = () => copiedWeek(inWeek(addDays(shownWeek, -7)), inWeek(shownWeek));
  const missing = () => {
    const needed = neededIngredients(inWeek(shownWeek), recipes.map((r) => ({ ...r, ingredients: r.ingredients ?? [] })));
    return { needed, missing: missingIngredients(needed, fridge, shopping.filter((s) => !s.checked)) };
  };

  const mealChip = (m: Meal) => {
    const recipe = m.recipe_id ? recipes.find((r) => r.id === m.recipe_id) : undefined;
    return `<div class="meal${recipe ? ' has-recipe' : ''}" data-id="${esc(m.id)}" tabindex="0" title="${esc(m.note || m.title)}">
      ${recipe ? icons.book : ''}<span class="meal-title">${esc(m.title)}</span>
      ${m.servings ? `<small class="meal-servings">${esc(t('meals.kisilik', { p0: m.servings }))}</small>` : ''}${spaceBadge(m)}
      ${recordMenuButton()}</div>`;
  };

  const render = () => {
    const keys = days();
    const today = dateKey(new Date());
    range.textContent = new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'short', year: 'numeric' }).formatRange(fromKey(keys[0]), fromKey(keys[6]));
    const query = ctx.query().trim().toLocaleLowerCase(locale());
    const planned = inWeek(shownWeek).filter((m) =>
      !query || [m.title, m.note, slotLabel(m.slot)].join(' ').toLocaleLowerCase(locale()).includes(query));
    const { needed, missing: lacking } = missing();
    // A search narrows the visible meals. Actions that affect the entire week stay out of search results.
    copyWeek.classList.toggle('hidden', !!query || !copiesForWeek().length);
    toShopping.classList.toggle('hidden', !!query || !lacking.length);
    summary.innerHTML = `<span>${esc(t('meals.ogun_planlandi', { p0: planned.length }))}</span>${!query && needed.length
      ? `<span class="${lacking.length ? 'lacking' : 'ok'}">${esc(lacking.length ? t('meals.eksik_malzeme', { p0: lacking.length }) : t('meals.malzemeler_tamam'))}</span>`
      : ''}`;
    if (query && !planned.length) {
      week.innerHTML = `<div class="empty">${esc(t('palette.sonuc_yok'))}</div>`;
      return;
    }
    week.innerHTML = keys.map((key) => {
      const d = fromKey(key);
      const dayMeals = planned.filter((m) => m.date === key);
      if (query && !dayMeals.length) return '';
      return `<section class="meal-day${key === today ? ' today' : ''}" aria-label="${esc(d.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' }))}">
        <header><b>${esc(d.toLocaleDateString(locale(), { weekday: 'short' }))}</b><span>${esc(d.toLocaleDateString(locale(), { day: 'numeric', month: 'short' }))}</span>
          ${key === today ? `<span class="pill">${t('meals.bugun')}</span>` : ''}</header>
        ${SLOTS.map((slot) => `<div class="meal-slot" data-date="${key}" data-slot="${slot}">
            <span class="slot-label">${esc(slotLabel(slot))}</span>
            <div class="slot-meals">${dayMeals.filter((m) => asSlot(m.slot) === slot).sort((a, b) => a.created_at.localeCompare(b.created_at)).map(mealChip).join('')}</div>
            <button type="button" class="slot-add" data-add aria-label="${esc(`${slotLabel(slot)} · ${t('meals.ogun_ekle')}`)}" title="${esc(t('meals.ogun_ekle'))}">${icons.plus}</button>
          </div>`).join('')}
      </section>`;
    }).join('');
  };

  const openMeal = (m: Meal) => {
    if (m.recipe_id && recipes.some((r) => r.id === m.recipe_id)) location.hash = `#/recipes/${m.recipe_id}`;
    else editMeal(m);
  };

  bindRecordMenu<Meal>(week, 'meals', (id) => meals.find((m) => m.id === id), (m) => editMeal(m), (m) => {
    const actions: MenuAction[] = basicActions('meals', m, (x) => editMeal(x));
    if (m.recipe_id && recipes.some((r) => r.id === m.recipe_id))
      actions.unshift({ label: t('meals.tarifi_ac'), icon: icons.book, hint: 'O', run: () => openMeal(m) });
    return actions;
  });
  week.addEventListener('click', (e) => {
    const target = e.target as HTMLElement;
    const slot = target.closest<HTMLElement>('.meal-slot');
    if (target.closest('[data-add]') && slot) {
      editMeal(null, { date: slot.dataset.date, slot: asSlot(slot.dataset.slot) });
      return;
    }
    const m = meals.find((x) => x.id === target.closest<HTMLElement>('.meal')?.dataset.id);
    if (m) openMeal(m);
  });
  host.querySelectorAll<HTMLButtonElement>('[data-week]').forEach((b) =>
    b.addEventListener('click', () => {
      const step = Number(b.dataset.week);
      shownWeek = step ? addDays(shownWeek, step) : weekStart(new Date());
      render();
    }),
  );
  copyWeek.addEventListener('click', () => {
    const copies = copiesForWeek();
    if (!copies.length) return toast(t('meals.kopyalanacak_ogun_yok'));
    const made = copies.map((m) => draft<Meal>('meals', {
      date: m.date, slot: asSlot(m.slot), recipe_id: m.recipe_id ?? null, title: m.title, servings: m.servings ?? null, note: m.note ?? '', _space: m._space ?? null,
    } as Partial<Meal>));
    made.forEach((m) => background(save('meals', m)));
    toast(t('meals.ogun_kopyalandi', { p0: made.length }), {
      label: t('bulk.geri_al'),
      run: () => made.forEach((m) => background(remove('meals', m.id, m))),
    });
  });
  toShopping.addEventListener('click', () => {
    const { needed, missing: lacking } = missing();
    if (!needed.length) return toast(t('meals.tarifli_ogun_yok'));
    if (!lacking.length) return toast(t('meals.eksik_malzeme_yok'));
    confirmMissing(lacking);
  });

  const stops = [
    watch<Meal>('meals', (docs) => {
      meals = docs.filter((d) => typeof d.date === 'string' && typeof d.title === 'string');
      render();
    }),
    watch<Recipe>('recipes', (docs) => { recipes = docs.filter((d) => typeof d.title === 'string'); render(); }),
    watch<FridgeItem>('fridge', (docs) => { fridge = docs; render(); }),
    watch<ShoppingItem>('shopping', (docs) => { shopping = docs; render(); }),
  ];
  render();
  return { stop: () => stops.forEach((s) => s()), refresh: render, searchPlaceholder: t('meals.search') };
};
