// Search through every kind of record, for the command palette. Everything is read on this device.
import { editExpense, type Expense } from './expenses';
import { EXPENSE } from './food';
import { editFridgeItem, type FridgeItem } from './fridge';
import { t } from './i18n';
import { icons } from './icons';
import { editMeal, type Meal } from './meals';
import { openNoteEditor } from './notes';
import type { PickItem } from './palette';
import { editCard, type Plan } from './planning';
import { editRecurring, isRecurring, recurringName } from './recurring';
import { excerpt, foldText, matches, plainText, wordsOf } from './search-text';
import { snapshot, type Collection, type Doc, type NoteDoc } from './sync';
import { isSpecial } from './folders';
import { fmtDay, money } from './ui';

type Entry = { item: PickItem; title: string; text: string; foldedTitle: string; folded: string; at: string };
/** Long documents are searched up to here. */
const MOST = 200_000;

const str = (v: unknown) => (typeof v === 'string' ? v : '');
const go = (path: string) => () => { location.hash = `#/${path}`; };

/** What can be found right now. Made when the palette is first typed in, and used until it closes. */
function entries(): Entry[] {
  const out: Entry[] = [];
  const add = (name: Collection, d: Doc, icon: string, group: string, title: string, text: string, run: () => void, detail?: string) => {
    title = title.trim() || t('notes.basliksiz');
    text = plainText(text.slice(0, MOST));
    out.push({ item: { id: `${name}:${d.id}`, label: title, icon, group, run, detail }, title, text, foldedTitle: foldText(title), folded: foldText(text), at: d.updated_at });
  };
  const notes = snapshot<NoteDoc>('notes'), plans = snapshot<Plan>('plans');
  const openNote = (n: NoteDoc) => () => void openNoteEditor(n);
  for (const n of notes) {
    const special = isSpecial(n);
    add('notes', n, special ? icons.gift : n.kind === 'todo' ? icons.todo : icons.note, special ? t('folders.ozel_gunler') : n.kind === 'todo' ? t('notes.gorev') : t('notes.not'),
      n.title || plainText((n.content || str(n._firstLine)).slice(0, 300)).slice(0, 60), `${n.content}\n${n.tags.join(' ')} ${str(n.transcript)}`, openNote(n));
  }
  const boards = new Map(plans.filter((p) => p.type === 'board').map((b) => [b.id, b.title]));
  for (const p of plans) {
    if (p.type === 'board') add('plans', p, icons.kanban, t('planning.pano'), p.title, str(p.description), go(`planning/${p.id}`));
    else add('plans', p, icons.kanban, boards.get(p.board_id ?? '') ?? t('planning.pano'), p.title, str(p.content) || str(p.description),
      p.type === 'card' ? () => void editCard(p) : go(`planning/${p.board_id}`));
  }
  for (const c of snapshot('comments')) {
    const note = c.on === 'notes' ? notes.find((n) => n.id === c.record_id) : undefined;
    const plan = c.on === 'plans' ? plans.find((p) => p.id === c.record_id) : undefined;
    if (note || plan) add('comments', c, icons.comment, t('comments.yorumlar'), (note ?? plan)!.title, str(c.text), note ? openNote(note) : () => void editCard(plan!));
  }
  for (const r of snapshot('recipes')) {
    const ingredients = Array.isArray(r.ingredients) ? r.ingredients.map((i) => str((i as { name?: unknown })?.name)).join(', ') : '';
    add('recipes', r, icons.book, t('home.tarifler'), str(r.title), `${ingredients} ${str(r.notes)}`, go(`recipes/${r.id}`));
  }
  for (const s of snapshot('shopping')) add('shopping', s, icons.cart, t('food.alisveris'), str(s.name), '', go('shopping'));
  for (const f of snapshot<FridgeItem>('fridge')) add('fridge', f, icons.refrigerator, t('ai.buzdolabi'), f.name, '', () => editFridgeItem(f), f.expires_at ? fmtDay(f.expires_at) : undefined);
  for (const e of snapshot('expenses')) {
    if (isRecurring(e)) add('expenses', e, icons.repeat, t('recurring.tekrarlayanlar'), recurringName(e), EXPENSE[e.category] ?? '', () => editRecurring(e), money(Number(e.price), e.currency));
    else if (Number.isFinite(Number(e.amount)) && Date.parse(str(e.spent_at))) {
      const x = e as Expense;
      add('expenses', e, icons.wallet, t('home.harcamalar'), x.note || EXPENSE[x.category] || t('expenses.harcama'), EXPENSE[x.category] ?? '',
        () => editExpense(x), `${money(Number(x.amount), x.currency)} · ${fmtDay(x.spent_at)}`);
    }
  }
  for (const m of snapshot<Meal>('meals')) add('meals', m, icons.utensils, t('nav.yemek_plani'), m.title, str(m.note), () => editMeal(m), fmtDay(`${m.date}T12:00`));
  for (const h of snapshot('habits')) add('habits', h, icons.habit, t('nav.aliskanliklar'), str(h.name), '', go('habits'));
  for (const c of snapshot('counters')) add('counters', c, icons.hourglass, t('nav.gun_sayaclari'), str(c.title), '', go('counters'));
  for (const d of snapshot('docs')) {
    const path = str(d.path);
    if (path && !path.endsWith('/')) add('docs', d, icons.file, t('nav.dosyalar'), path, str(d.content), () => { location.hash = '#/files'; void import('./files').then((m) => m.openCloud(d.id)); });
  }
  return out;
}

/** A search that keeps its index while the palette is open. */
export function recordSearch(): (query: string) => PickItem[] {
  let index: Entry[] | null = null;
  return (query) => {
    const words = wordsOf(query);
    if (words.join('').length < 2) return [];
    index ??= entries();
    const found: { e: Entry; score: number; inText: boolean }[] = [];
    for (const e of index) {
      const title = matches(e.foldedTitle, words);
      // Words may be spread over the title and the text.
      const score = title ? title + 20 : e.folded ? matches(`${e.foldedTitle} ${e.folded}`, words) : 0;
      if (score) found.push({ e, score, inText: !title });
    }
    return found.sort((a, b) => b.score - a.score || b.e.at.localeCompare(a.e.at)).slice(0, 40)
      .map(({ e, inText }) => (inText && words.some((w) => e.folded.includes(w)) ? { ...e.item, excerpt: excerpt(e.text, e.folded, words) } : e.item));
  };
}
