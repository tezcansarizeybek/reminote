import { bindRecordMenu, recordMenuButton } from './record-menu';
import { t } from './i18n';
import { icons } from './icons';
// Recipes: a card grid, a detail page with servings scaling and "add what is missing to shopping",
// editing, and discovering recipes from publisher pages.

import { recipeWords } from './recipe-match';
import { foodKey, options, parseFood, RANGE, RECIPE, unitLabel } from './food';
import type { FridgeItem } from './fridge';
import { sameProduct } from './meal-plan';
import { routes } from './routes';
import { addIngredientsToShopping } from './recipe-shopping';
import { draft, remove, save, snapshot, watch, type Doc } from './sync';
import { background, emptyState, esc, formDialog, qty, toast, val } from './ui';

export type Ingredient = { raw: string; name: string; quantity: number | null; unit: string | null };
export type Recipe = Doc & {
  title: string;
  category?: string;
  ingredients: Ingredient[];
  instructions: string[];
  servings: string | null;
  total_time_minutes: number | null;
  notes: string;
  source_url: string | null;
  image_url: string | null;
  customized: boolean;
};

export const ingredient = (raw: string): Ingredient => {
  const p = parseFood(raw);
  return { raw: raw.trim(), name: p.name, quantity: p.quantity, unit: p.unit };
};

const CATEGORY_WORDS: [string, string[]][] = [
  ['soup', ['çorba', 'soup']],
  ['dessert', ['tatlı', 'kek', 'kurabiye', 'pasta', 'muhallebi', 'sütlaç', 'baklava', 'cake', 'cookie', 'dessert']],
  ['pastry', ['börek', 'poğaça', 'açma', 'pide', 'ekmek', 'çörek', 'gözleme']],
  ['salad', ['salata', 'salad']],
  ['breakfast', ['kahvaltı', 'menemen', 'omlet', 'breakfast']],
  ['chicken', ['tavuk', 'chicken']],
  ['seafood', ['balık', 'somon', 'karides', 'levrek', 'fish', 'salmon']],
  ['meat', ['köfte', 'kıyma', 'et ', 'kebap', 'kuzu', 'beef', 'lamb']],
  ['pastaRice', ['makarna', 'pilav', 'erişte', 'pasta', 'rice']],
  ['vegetable', ['zeytinyağlı', 'sebze', 'dolma', 'sarma', 'fasulye', 'ıspanak']],
  ['drinks', ['limonata', 'smoothie', 'şerbet', 'ayran', 'kokteyl']],
];
export function guessRecipeCategory(title: string) {
  const t = ` ${foodKey(title)} `;
  for (const [c, words] of CATEGORY_WORDS) if (words.some((w) => t.includes(w))) return c;
  return 'other';
}

function scaled(i: Ingredient, factor: number) {
  if (factor === 1) return i.raw;
  const times = (n: number) => Math.round(n * factor * 100) / 100;
  // Read again: recipes saved by older versions kept only the first number of "1 1/2" and "2-3".
  const now = i.raw ? parseFood(i.raw) : i;
  if (now.quantity == null) return i.raw || i.name;
  const low = i.raw?.trim().match(RANGE)?.[1];
  return `${low ? `${qty(times(Number(low.replace(',', '.'))), '')}-` : ''}${qty(times(now.quantity), unitLabel(now.unit))} ${now.name}`;
}

/** Is this ingredient already at home? Water, salt and the like count as always there. */
const STAPLES = ['su', 'tuz', 'karabiber', 'sıcak su', 'ılık su', 'soğuk su', 'water', 'salt'];
export const atHome = (i: Ingredient, fridge: FridgeItem[]) => {
  const key = foodKey(i.name);
  if (STAPLES.includes(key)) return true;
  return fridge.some((f) => sameProduct(f.name, i.name));
};

// Editing

export function editRecipe(existing: Recipe | null, preset: Partial<Recipe> = {}) {
  const r = existing ?? draft<Recipe>('recipes', { title: '', ingredients: [], ...preset } as Partial<Recipe>);
  const lines = (a: string[] | undefined) => esc((a ?? []).join('\n'));
  formDialog({
    title: existing ? t("recipes.tarifi_duzenle") : t("recipes.yeni_tarif"),
    body: `<div class="form-grid">
      <label class="field full">${t("recipes.ad")} <input name="title" required value="${esc(r.title)}"></label>
      <label class="field">${t("expense-import.kategori")} <select name="category">${options(RECIPE, r.category ?? guessRecipeCategory(r.title))}</select></label>
      <label class="field">${t("recipes.porsiyon")} <input name="servings" value="${esc(r.servings ?? '')}" placeholder="${esc(t("recipes.or_4_kisilik"))}"></label>
      <label class="field">${t("recipes.sure_dk")} <input name="time" inputmode="numeric" value="${r.total_time_minutes ?? ''}"></label>
      <label class="field">${t("recipes.gorsel_baglantisi")} <input name="image" value="${esc(r.image_url ?? '')}"></label>
      <label class="field full">${t("recipes.malzemeler_her_satira_bir_tane")} <textarea name="ingredients" rows="7">${lines(r.ingredients.map((i) => i.raw))}</textarea></label>
      <label class="field full">${t("recipes.yapilisi_her_satira_bir_adim")} <textarea name="steps" rows="7">${lines(r.instructions)}</textarea></label>
      <label class="field full">${t("recipes.notlar")} <textarea name="notes" rows="2">${esc(r.notes ?? '')}</textarea></label>
    </div>`,
    onDelete: existing
      ? () => {
          background(remove('recipes', existing.id), t("expenses.silinemedi"));
          location.hash = '#/recipes';
        }
      : undefined,
    onSubmit: (f) => {
      const title = val(f, 'title');
      if (!title) return false;
      const ingredients = val(f, 'ingredients').split('\n').map((s) => s.trim()).filter(Boolean).map(ingredient);
      const time = Number(val(f, 'time'));
      const next: Recipe = {
        ...r,
        title,
        category: val(f, 'category'),
        servings: val(f, 'servings') || null,
        total_time_minutes: Number.isFinite(time) && time > 0 ? Math.round(time) : null,
        image_url: val(f, 'image') || null,
        ingredients,
        ingredient_count: ingredients.length,
        instructions: val(f, 'steps').split('\n').map((s) => s.trim()).filter(Boolean),
        notes: val(f, 'notes'),
        customized: true,
      };
      background(save('recipes', next));
      if (!existing) location.hash = `#/recipes/${next.id}`;
    },
  });
}

async function importDialog() {
  const { publisherUrl, readRecipePages } = await import('./recipe-discovery');
  const dlg = formDialog({
    title: t("recipes.baglantidan_tarif_ekle"),
    submitLabel: t("recipes.tarifi_oku"),
    body: `<label class="field">${t("recipes.tarif_baglantisi")} <input name="url" type="url" required placeholder="https://…"></label>
      <p class="hint" role="status"></p>`,
    onSubmit: (form) => {
      const url = publisherUrl(val(form, 'url'));
      const status = form.querySelector<HTMLElement>('[role=status]')!;
      const button = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
      if (button.disabled) return false;
      if (!url) {
        status.textContent = t("recipes.gecerli_bir_https_baglantisi_girin");
        return false;
      }
      button.disabled = true;
      status.textContent = t("recipes.tarif_sayfasi_okunuyor");
      void readRecipePages([url], document.documentElement.lang)
        .then(([recipe]) => {
          if (!dlg.open) return;
          if (!recipe) {
            status.textContent = t("recipes.bu_sayfadan_malzemeleri_ve_yapilisi_olan");
            return;
          }
          dlg.close();
          editRecipe(null, recipe);
        })
        .catch(() => { status.textContent = t("recipes.tarif_sayfasi_su_anda_okunamadi"); })
        .finally(() => { button.disabled = false; });
      return false;
    },
  });
}

async function searchDialog() {
  const { findRecipePages, readRecipePages } = await import('./recipe-discovery');
  const dlg = formDialog({
    title: t("recipes.web_de_tarif_ara"),
    submitLabel: t("main.ara"),
    body: `<label class="field">${t("recipes.yemek_veya_malzeme")} <input name="q" required maxlength="120" placeholder="${esc(t("recipes.orn_mercimek_corbasi_firinda_kabak"))}"></label>
      <p class="hint" role="status"></p><div class="recipe-search-results"></div>`,
    onSubmit: (form) => {
      const query = val(form, 'q');
      const status = form.querySelector<HTMLElement>('[role=status]')!;
      const button = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
      const results = form.querySelector<HTMLElement>('.recipe-search-results')!;
      if (!query || button.disabled) return false;
      button.disabled = true;
      results.replaceChildren();
      status.textContent = t("recipes.web_de_tarif_araniyor");
      const language = document.documentElement.lang;
      void (async () => {
        try {
          const urls = await findRecipePages(query, language);
          if (!dlg.open) return;
          status.textContent = t("recipes.tariflerin_malzemeleri_ve_yapilisi_dogrulaniyor");
          const controller = new AbortController();
          dlg.addEventListener('close', () => controller.abort(), { once: true });
          const recipes = await readRecipePages(urls, language, recipe => {
            if (!dlg.open) return;
            status.textContent = '';
            const row = document.createElement('button');
            row.type = 'button';
            row.className = 'search-recipe';
            row.innerHTML = `<span class="grow"><b>${esc(recipe.title)}</b><small>${esc(new URL(recipe.source_url!).hostname)}</small></span>${icons.chevron}`;
            row.addEventListener('click', () => {
              dlg.close();
              editRecipe(null, recipe);
            });
            results.append(row);
          }, controller.signal);
          if (dlg.open && !recipes.length) status.textContent = t("recipes.okunup_dogrulanabilen_bir_tarif_bulunamadi");
        } catch {
          if (dlg.open) status.textContent = t("recipes.web_aramasi_su_anda_kullanilamiyor_biraz");
        } finally {
          button.disabled = false;
        }
      })();
      return false;
    },
  });
}

// Screens

function detail(host: HTMLElement, id: string) {
  let factor = 1;
  let recipe: Recipe | undefined;
  let fridge: FridgeItem[] = snapshot<FridgeItem>('fridge');
  const render = () => {
    if (!recipe) {
      host.innerHTML = `<div class="empty">${t("recipes.tarif_bulunamadi")} <a href="#/recipes">${t("recipes.tariflere_don")}</a></div>`;
      return;
    }
    const r = recipe;
    const missing = r.ingredients.filter((i) => !atHome(i, fridge));
    host.innerHTML = `
      <div class="page-head"><a class="btn" href="#/recipes">${t("recipes.tarifler")}</a><h2>${esc(r.title)}</h2>
        <button class="btn" id="edit">${t("expense-import.duzenle")}</button></div>
      <div class="recipe-detail">
        ${r.image_url ? `<img class="hero" src="${esc(r.image_url)}" alt="" referrerpolicy="no-referrer">` : ''}
        <div class="meta">
          <span class="pill">${esc(RECIPE[r.category ?? 'other'] ?? t("food.diger"))}</span>
          ${r.total_time_minutes ? `<span class="pill">${icons.timer}${t("recipes.time", { p0: r.total_time_minutes })}</span>` : ''}
          ${r.servings ? `<span class="pill">${icons.utensils}${esc(r.servings)}</span>` : ''}
          ${r.source_url ? `<a class="pill" href="${esc(r.source_url)}" target="_blank" rel="noopener">${t("recipes.kaynak")}</a>` : ''}
        </div>
        <div class="list"><div class="list-title" style="align-items:center">${t("recipes.malzemeler")}
          <span style="flex:1"></span>
          <span>${t("recipes.olcek")}</span>${[0.5, 1, 2, 3].map((f) => `<button class="chip${f === factor ? ' on' : ''}" data-x="${f}">${f === 0.5 ? '½' : f}×</button>`).join('')}
        </div>${r.ingredients
          .map((i, n) => {
            const home = atHome(i, fridge);
            return `<div class="item" style="cursor:default"><span class="at-home${home ? ' yes' : ''}" role="img" aria-label="${esc(home ? t("recipes.evde_var") : t("recipes.evde_yok"))}" title="${esc(home ? t("recipes.evde_var") : t("recipes.evde_yok"))}">${home ? icons.check : ''}</span>
              <div class="grow name">${esc(scaled(i, factor))}</div>${home ? '' : `<button class="icon-btn" data-add="${n}" aria-label="${esc(t("recipes.alisverise_ekle"))}" title="${esc(t("recipes.alisverise_ekle"))}">${icons.cart}</button>`}</div>`;
          })
          .join('')}
        ${missing.length ? `<div class="item" style="cursor:default"><span class="grow sub">${t("recipes.malzeme_evde_yok", { p0: (missing.length) })}</span><button class="btn primary" id="addMissing">${t("recipes.eksikleri_alisverise_ekle")}</button></div>` : ''}
        </div>
        ${r.instructions.length ? `<h3>${t("recipes.yapilisi")}</h3><ol class="steps">${r.instructions.map((s) => `<li>${esc(s)}</li>`).join('')}</ol>` : ''}
        ${r.notes ? `<h3>${t("recipes.notlar")}</h3><p>${esc(r.notes)}</p>` : ''}
      </div>`;
    host.querySelector('#edit')!.addEventListener('click', () => editRecipe(r));
    host.querySelectorAll<HTMLElement>('[data-x]').forEach((b) =>
      b.addEventListener('click', () => {
        factor = Number(b.dataset.x);
        render();
      }),
    );
    const add = (list: Ingredient[]) =>
      void background(addIngredientsToShopping(list, r.id).then((n) => toast(t("recipes.malzeme_alisveris_listesine_eklendi", { p0: n }))));
    host.querySelectorAll<HTMLElement>('[data-add]').forEach((b) => b.addEventListener('click', () => add([r.ingredients[Number(b.dataset.add)]])));
    host.querySelector('#addMissing')?.addEventListener('click', () => add(missing));
  };
  const stops = [
    watch<Recipe>('recipes', (docs) => {
      recipe = docs.find((d) => d.id === id);
      if (recipe) recipe = { ...recipe, ingredients: recipe.ingredients ?? [], instructions: recipe.instructions ?? [] };
      render();
    }),
    watch<FridgeItem>('fridge', (docs) => {
      fridge = docs;
      if (recipe) render();
    }),
  ];
  return { stop: () => stops.forEach((s) => s()) };
}

routes.recipes = (host, ctx) => {
  if (ctx.args[0]) return detail(host, ctx.args[0]);
  let recipes: Recipe[] = [];
  let category = '';
  host.innerHTML = `
    <div class="page-head"><h2 class="module-heading">${t("recipes.tarifler_2", { p0: (icons.book) })}</h2>
      <button class="btn" id="search">${icons.search}${t("recipes.web_de_tarif_ara")}</button><button class="btn" id="import">${icons.external}${t("recipes.baglantidan_ekle")}</button></div>
    <div class="chips" id="cats"></div>
    <div class="recipe-grid" id="grid"></div>`;
  const grid = host.querySelector<HTMLElement>('#grid')!;
  const cats = host.querySelector<HTMLElement>('#cats')!;
  const render = () => {
    const terms = recipeWords(ctx.query());
    const present = new Set(recipes.map((r) => r.category ?? 'other'));
    cats.innerHTML = `<button class="chip${category ? '' : ' on'}" data-c="">${t("fridge.tumu")}</button>${Object.keys(RECIPE)
      .filter((c) => present.has(c))
      .map((c) => `<button class="chip${c === category ? ' on' : ''}" data-c="${c}">${RECIPE[c]}</button>`)
      .join('')}`;
    const shown = recipes
      .filter((r) => !category || (r.category ?? 'other') === category)
      .filter(r => {
        if (!terms.length) return true;
        const words = recipeWords([r.title, ...(r.ingredients ?? []).map(i => i.raw || i.name)].join(' '));
        return terms.every(term => words.some(word => word.includes(term)));
      })
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    grid.innerHTML = shown.length
      ? shown
          .map(
            (r) => `<article class="recipe-card" data-id="${r.id}"><a class="recipe-link" href="#/recipes/${r.id}">
              <div class="img"${r.image_url ? ` style="background-image:url('${esc(r.image_url).replace(/'/g, '%27')}')"` : ''}>${r.image_url ? '' : icons.utensils}</div>
              <div class="body"><b>${esc(r.title)}</b><span class="sub">${t("recipes.malzeme", { p4: ((r.ingredients ?? []).length), p5: (r.total_time_minutes ? ` · ${t("recipes.time", { p0: r.total_time_minutes })}` : '') })}</span></div></a>${recordMenuButton(true)}</article>`,
          )
          .join('')
      : emptyState(recipes.length ? icons.search : icons.book, recipes.length ? t("recipes.eslesen_tarif_yok") : t("recipes.henuz_tarif_yok_baglantidan_ekleyin_ya"));
  };
  bindRecordMenu<Recipe>(grid, 'recipes', (id) => recipes.find((recipe) => recipe.id === id), editRecipe);
  cats.addEventListener('click', (e) => {
    const c = (e.target as HTMLElement).closest<HTMLElement>('[data-c]');
    if (!c) return;
    category = c.dataset.c ?? '';
    render();
  });
  host.querySelector('#import')!.addEventListener('click', importDialog);
  host.querySelector('#search')!.addEventListener('click', searchDialog);
  const stop = watch<Recipe>('recipes', (docs) => {
    recipes = docs.filter((d) => typeof d.title === 'string');
    render();
  });
  return { stop, refresh: render, searchPlaceholder: t("recipes.tariflerde_veya_malzemelerde_ara") };
};
