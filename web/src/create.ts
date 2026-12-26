import { t } from './i18n';
import { esc } from './ui';
import { review, suggest } from './ai';
import { wireDictation } from './dictation';
import { editExpense } from './expenses';
import { editFridgeItem } from './fridge';
import { icons } from './icons';
import { openNoteEditor } from './notes';
import { editMeal } from './meals';
import { editRecipe } from './recipes';
import { openShoppingEditor } from './shopping';
import { createOnPlanning } from './planning';
import { dialog } from './ui';

/** `text` is what to start from; `onSaved` runs once the records are added. */
export function capture(text = '', onSaved?: () => void) {
  const dlg = dialog(`<form method="dialog">
    <div class="dlg-body capture-body">
      <h2>${t("create.yapay_zekayla_ekle")}</h2>
      <label class="field">${t("create.ne_eklemek_istiyorsun")}
        <textarea name="text" rows="5" maxlength="4000" required
          placeholder="${esc(t("create.orn_yarin_10_da_disci_alisverise"))}"></textarea>
      </label>
      <div><button class="btn" type="button" id="dictate">${t("create.konusarak_yaz")}</button></div>
      <p class="hint">${t("create.metin_yapay_zeka_saglayicisina_gonderilir_bulunan")}</p>
      <div class="hint" id="speech-status" role="status"></div>
      <div class="error" role="alert"></div>
    </div>
    <div class="dlg-foot"><span class="spacer"></span><button type="button" class="btn" data-close>${t("ai.vazgec")}</button>
      <button class="btn primary" type="submit">${t("create.onerileri_hazirla")}</button></div>
  </form>`);
  const form = dlg.querySelector('form')!;
  const area = dlg.querySelector('textarea')!;
  const dictate = dlg.querySelector<HTMLButtonElement>('#dictate')!;
  const error = dlg.querySelector<HTMLElement>('.error')!;
  const submit = dlg.querySelector<HTMLButtonElement>('button[type=submit]')!;
  area.value = text.slice(0, area.maxLength);
  wireDictation(dlg, area, dictate, dlg.querySelector('#speech-status')!);
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const text = area.value.trim();
    if (!text || area.readOnly || submit.disabled) return;
    error.textContent = '';
    submit.disabled = true;
    const couldDictate = !dictate.disabled;
    dictate.disabled = true;
    submit.textContent = t("create.hazirlaniyor");
    try {
      const items = await suggest(text);
      if (!dlg.open) return;
      if (items.length) review(items, () => { dlg.close(); onSaved?.(); });
      else error.textContent = t("create.kaydedilecek_kayit_bulunamadi");
    } catch (err) {
      error.textContent = (err as Error).message || t("ai.yapay_zeka_istegi_islenemedi");
    } finally {
      submit.disabled = false;
      dictate.disabled = !couldDictate;
      submit.textContent = t("create.onerileri_hazirla");
    }
  });
}

type Action = { label: string; icon: string; run: () => void };
const noteAction: Action = { get label() { return t("create.not_ekle"); }, icon: icons.note, run: () => void openNoteEditor(null) };
const taskAction: Action = { get label() { return t('shortcuts.yeni_gorev'); }, icon: icons.todo, run: () => void openNoteEditor(null, 'todo') };
const manualActions: Partial<Record<string, Action>> = {
  tasks: taskAction,
  agenda: taskAction,
  calendar: taskAction,
  fridge: { get label() { return t("create.buzdolabina_urun_ekle"); }, icon: icons.refrigerator, run: () => editFridgeItem(null) },
  shopping: { get label() { return t("create.alisverise_urun_ekle"); }, icon: icons.cart, run: openShoppingEditor },
  recipes: { get label() { return t("create.tarif_ekle"); }, icon: icons.book, run: () => editRecipe(null) },
  meals: { get label() { return t('meals.ogun_ekle'); }, icon: icons.utensils, run: () => editMeal(null) },
  expenses: { get label() { return t("create.harcama_ekle"); }, icon: icons.wallet, run: () => editExpense(null) },
  planning: { get label() { return t("planning.planlamaya_ekle"); }, icon: icons.kanban, run: createOnPlanning },
};
const aiAction: Action = { get label() { return t("create.yapay_zekayla_ekle"); }, icon: icons.ai, run: () => capture() };

/** The module's own "new record" form, or a new note outside the modules. */
export function openManual(path: string) {
  (Object.hasOwn(manualActions, path) ? manualActions[path]! : noteAction).run();
}

/** The add button. A note or task opens right away: its editor has dictation and AI in it. */
export function openCreate(path: string) {
  const manual = Object.hasOwn(manualActions, path) ? manualActions[path]! : noteAction;
  if (manual === noteAction || manual === taskAction) return manual.run();
  const dlg = dialog(`<div class="create-sheet">
    <header><h2 id="create-title">${t("admin.ekle")}</h2><button class="icon-btn" type="button" aria-label="${esc(t("create.kapat"))}" data-close>${icons.close}</button></header>
    <div class="creation-grid">
      <button class="create-action" type="button" data-manual></button>
      <button class="create-action featured" type="button" data-ai></button>
    </div>
  </div>`, 'create-dialog');
  dlg.setAttribute('aria-labelledby', 'create-title');
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  for (const [selector, action] of [['[data-manual]', manual], ['[data-ai]', aiAction]] as const) {
    const button = dlg.querySelector<HTMLButtonElement>(selector)!;
    button.innerHTML = `<span class="create-icon">${action.icon}</span><span>${action.label}</span>${icons.chevron}`;
    button.addEventListener('click', () => {
      dlg.close();
      action.run();
    });
  }
}

/** The desktop app's quick-add window: every kind of record in one list. */
export function openQuickAdd() {
  const actions: Action[] = [
    noteAction,
    taskAction,
    manualActions.shopping!, manualActions.fridge!, manualActions.expenses!, aiAction,
  ];
  const dlg = dialog(`<div class="create-sheet">
    <header><h2 id="create-title">${t("admin.ekle")}</h2><button class="icon-btn" type="button" aria-label="${esc(t("create.kapat"))}" data-close>${icons.close}</button></header>
    <div class="creation-grid">${actions.map((a, i) => `<button class="create-action ${a === aiAction ? 'featured' : ''}" type="button" data-i="${i}">
      <span class="create-icon">${a.icon}</span><span>${a.label}</span>${icons.chevron}</button>`).join('')}</div>
  </div>`, 'create-dialog');
  dlg.setAttribute('aria-labelledby', 'create-title');
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  dlg.querySelectorAll<HTMLButtonElement>('[data-i]').forEach((b) => b.addEventListener('click', () => {
    dlg.close();
    actions[Number(b.dataset.i)].run();
  }));
  dlg.querySelector<HTMLButtonElement>('[data-i]')?.focus();
}
