// Planning boards: a board holds milestones (columns), a milestone holds cards,
// a card can hold a checklist in its Markdown. All three live in the `plans`
// collection, told apart by `type`, and are linked by `board_id` / `milestone_id`.

import { t } from './i18n';
import { checklistItems } from './checklist';
import { commentChip, mountComments } from './comments';
import { isNoon, overdue } from './due';
import { icons } from './icons';
import { hydrate, markdownHtml, plainText, toggleTask } from './preview';
import { bindRecordMenu, recordMenuButton, type MenuAction } from './record-menu';
import { byPosition, enableReorder, positionsFor } from './reorder';
import { focusAction } from './focus';
import { haptic } from './native';
import { notifyAssigned } from './push';
import { routes } from './routes';
import { currentUid as myUid, draft, remove, save, snapshot, watch, type Doc } from './sync';
import { readSpaceField, spaceActions, spaceBadge, spaceField } from './sharing';
import { ask, background, dialog, emptyState, esc, field, fmtDate, formDialog, toLocalInput, toast, val } from './ui';
import {
  asDifficulty, asPriority, asRemind, assigneesOf, avatar, avatars, difficultyChip, difficultyLabel, duration, membersOf, PRIORITIES,
  priorityChip, priorityLabel, priorityRank, REMINDS, remindLabel, selectOptions, spentMinutes, timeChip, isAssigned, withAssignees,
  type Difficulty, type Member, type Priority, type Remind,
} from './tasks';

export type Plan = Doc & {
  type: 'board' | 'milestone' | 'card';
  title: string;
  board_id?: string;
  milestone_id?: string;
  description?: string;
  color?: string;
  content?: string;
  due_at?: string | null;
  done?: boolean;
  position?: number;
  /** Board: who made it; only they hand out cards on a shared board. */
  owner?: string;
  /** Card: who does it (older cards: `assignee`, one person). */
  assignees?: Member[] | null;
  assignee?: string | null;
  assignee_email?: string | null;
  assigned_by?: string | null;
  priority?: Priority;
  difficulty?: Difficulty | null;
  estimate_min?: number | null;
  spent_min?: number;
  timer_started?: string | null;
  remind?: Remind;
  done_at?: string | null;
};

/** Whether I may hand out cards on this board: always on a private one, else only its maker. */
export const canAssign = (board: Plan | undefined) => !board || !board._space || !board.owner || board.owner === myUid();

// Cards and milestones without a time are stored at noon: late only once the day is over.
const isLate = (c: Plan) => !c.done && !!c.due_at && overdue(c.due_at, isNoon(c.due_at));
const isMine = (c: Plan) => isAssigned(c, myUid());

/** Sets done and keeps the time it happened (and stops a running timer). */
export function withDone(c: Plan, done: boolean): Plan {
  const stopTimer = done && c.timer_started ? { spent_min: Math.round(spentMinutes(c.spent_min, c.timer_started)), timer_started: null } : {};
  return { ...c, ...stopTimer, done, done_at: done ? new Date().toISOString() : null };
}

export function toggleTimer(c: Plan): Plan {
  if (c.timer_started) return { ...c, spent_min: Math.round(spentMinutes(c.spent_min, c.timer_started)), timer_started: null };
  return { ...c, timer_started: new Date().toISOString() };
}

const COLORS = ['#2f6b4f', '#2563eb', '#7c3aed', '#db2777', '#ea580c', '#ca8a04', '#0891b2', '#475569'];
const VIEW_KEY = 'reminote.plan-view';

const boards = (all: Plan[]) => all.filter((p) => p.type === 'board').sort(byPosition);
const milestonesOf = (all: Plan[], boardId: string) =>
  all.filter((p) => p.type === 'milestone' && p.board_id === boardId).sort(byPosition);
const cardsOf = (all: Plan[], milestoneId: string) =>
  all.filter((p) => p.type === 'card' && p.milestone_id === milestoneId).sort(byPosition);
const boardCards = (all: Plan[], boardId: string) => all.filter((p) => p.type === 'card' && p.board_id === boardId);

/** `- [ ]` / `- [x]` lines of a card's Markdown, in order (same count as toggleTask). */
export function checklist(content = ''): { text: string; done: boolean }[] {
  return checklistItems(content).map((i) => ({ done: i.done, text: plainText(i.text).trim() }));
}

const percent = (done: number, total: number) => (total ? Math.round((done / total) * 100) : 0);

function progressOf(cards: Plan[]) {
  const done = cards.filter((c) => c.done).length;
  return { done, total: cards.length, pct: percent(done, cards.length) };
}

const bar = (pct: number, color = 'var(--brand)') =>
  `<span class="progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${pct}"><span style="width:${pct}%;background:${color}"></span></span>`;

const dueChip = (iso: string | null | undefined, done = false) => {
  if (!iso) return '';
  const timed = !isNoon(iso);
  const late = !done && overdue(iso, !timed);
  return `<span class="due ${late ? 'late' : ''}">${icons.bell}${fmtDate(iso, timed)}</span>`;
};

// Editors

export function editBoard(existing: Plan | null) {
  const color = existing?.color ?? COLORS[0];
  const base = existing ?? draft<Plan>('plans', { type: 'board' } as Partial<Plan>);
  formDialog({
    title: existing ? t('planning.panoyu_duzenle') : t('planning.yeni_pano'),
    body: `<label class="field">${t('planning.baslik')}<input name="title" required maxlength="120" value="${esc(existing?.title ?? '')}"></label>
      <label class="field">${t('planning.aciklama')}<textarea name="description" rows="3" maxlength="2000">${esc(existing?.description ?? '')}</textarea></label>
      <fieldset class="swatches"><legend>${t('planning.renk')}</legend>${COLORS.map((c) =>
        `<label style="--c:${c}"><input type="radio" name="color" value="${c}" ${c === color ? 'checked' : ''} aria-label="${c}"><span></span></label>`).join('')}</fieldset>
      ${spaceField('plans', base)}`,
    onSubmit: (form) => {
      const title = val(form, 'title');
      if (!title) return false;
      const space = readSpaceField(form, base);
      const board = { ...base, title, description: val(form, 'description'), color: val(form, 'color') || color, owner: base.owner ?? myUid() ?? undefined };
      if (existing && space !== (existing._space ?? null)) {
        background(save('plans', board).then(() => moveBoard(board, space)));
      } else background(save('plans', { ...board, _space: space }));
      if (!existing) location.hash = `#/planning/${board.id}`;
    },
    onDelete: existing ? () => deleteBoard(existing) : undefined,
  });
}

let all: Plan[] = [];

/** Moves a board with its milestones and cards to another space (or to private). */
async function moveBoard(board: Plan, to: string | null) {
  const tree = [board, ...all.filter((p) => p.board_id === board.id)];
  await Promise.all(tree.map((p) => save('plans', { ...p, _space: to })));
}

function deleteBoard(board: Plan) {
  const children = all.filter((p) => p.board_id === board.id);
  [...children, board].forEach((p) => background(remove('plans', p.id, p)));
  if (location.hash.includes(board.id)) location.hash = '#/planning';
}

async function deleteMilestone(m: Plan) {
  const cards = cardsOf(all, m.id);
  if (!(await ask(cards.length ? t('planning.kilometre_tasi_ve_kart_silinsin_mi', { p0: cards.length }) : t('ui.silinsin_mi'), { danger: true }))) return;
  [...cards, m].forEach((p) => background(remove('plans', p.id, p)));
}

export function editMilestone(existing: Plan | null, board: Plan) {
  formDialog({
    title: existing ? t('planning.kilometre_tasini_duzenle') : t('planning.yeni_kilometre_tasi'),
    body: `<label class="field">${t('planning.baslik')}<input name="title" required maxlength="120" value="${esc(existing?.title ?? '')}"
        placeholder="${esc(t('planning.orn_tasarim'))}"></label>
      <label class="field">${t('planning.hedef_tarih')}<input name="due" type="date" value="${toLocalInput(existing?.due_at, true)}"></label>
      ${existing ? `<label class="check-row"><input type="checkbox" name="done" ${existing.done ? 'checked' : ''}> ${t('planning.tamamlandi')}</label>` : ''}`,
    onSubmit: (form) => {
      const title = val(form, 'title');
      if (!title) return false;
      const due = val(form, 'due');
      const last = milestonesOf(all, board.id).at(-1)?.position;
      const base = existing ?? draft<Plan>('plans', {
        type: 'milestone', board_id: board.id, _space: board._space,
        position: typeof last === 'number' ? last + 1024 : undefined,
      } as Partial<Plan>);
      background(save('plans', {
        ...base,
        title,
        due_at: due ? new Date(`${due}T12:00:00`).toISOString() : null,
        done: !!(form.elements.namedItem('done') as HTMLInputElement | null)?.checked,
      }));
    },
    onDelete: existing ? () => deleteMilestone(existing) : undefined,
  });
}

function addCard(milestone: Plan, title: string) {
  const last = cardsOf(all, milestone.id).at(-1)?.position;
  const card = draft<Plan>('plans', {
    type: 'card', title, board_id: milestone.board_id, milestone_id: milestone.id, _space: milestone._space,
    content: '', done: false, due_at: null, position: typeof last === 'number' ? last + 1024 : undefined,
    priority: 'normal', remind: 0, spent_min: 0,
  } as Partial<Plan>);
  background(save('plans', card));
}

export async function editCard(existing: Plan) {
  // Opened from outside the planning screen (the agenda): use the latest known records.
  const latest = snapshot<Plan>('plans');
  if (latest.length) all = latest;
  const module = await import('./editor').catch(() => null);
  if (!module) return toast(t('notes.not_duzenleyicisi_acilamadi_sayfayi_yenileyip_tekrar'));
  const milestones = milestonesOf(all, existing.board_id ?? '');
  const board = all.find((b) => b.id === existing.board_id);
  const assignable = canAssign(board);
  const people = membersOf(existing._space);
  const before = assigneesOf(existing);
  // Someone who left the space stays listed until they are unticked.
  for (const m of before) if (!people.some((p) => p.uid === m.uid)) people.push(m);
  let timer = { spent_min: existing.spent_min ?? 0, timer_started: existing.timer_started ?? null };
  const dlg = dialog(`<form class="editor" method="dialog">
      <div class="head"><label class="check-row"><input type="checkbox" id="done" ${existing.done ? 'checked' : ''}> ${t('planning.tamamlandi')}</label>
        <span style="flex:1"></span><button type="button" class="icon-btn" data-close title="${esc(t('notes.kapat_esc'))}">✕</button></div>
      <div class="content">
        <input class="title-input" id="title" aria-label="${esc(t('planning.baslik'))}" placeholder="${esc(t('planning.baslik'))}" value="${esc(existing.title)}">
        <div id="body"></div>
        <div class="opts">
          <label>${t('planning.kilometre_tasi')} <select id="milestone">${milestones.map((m) =>
            `<option value="${m.id}" ${m.id === existing.milestone_id ? 'selected' : ''}>${esc(m.title)}</option>`).join('')}</select></label>
          <label>${t('tasks.son_tarih')} <input type="datetime-local" id="due" value="${toLocalInput(existing.due_at)}"></label>
          <label>${t('tasks.hatirlatici')} <select id="remind">${selectOptions(REMINDS, asRemind(existing.remind), remindLabel, (v) => (v === null ? '' : String(v)))}</select></label>
          <div class="opts-wide"><span class="opts-label">${t('tasks.atanan_kisiler')}</span>
            <div class="people" role="group" aria-label="${esc(t('tasks.atanan_kisiler'))}">${people.map((m) => `<label class="person-chip">
              <input type="checkbox" name="assignee" value="${esc(m.uid)}" data-email="${esc(m.email)}" ${before.some((b) => b.uid === m.uid) ? 'checked' : ''} ${assignable ? '' : 'disabled'}>
              ${avatar(m.email || '?', m.uid === myUid())}<span>${esc(m.uid === myUid() ? `${m.email} (${t('sharing.sen')})` : m.email)}</span></label>`).join('')}</div></div>
          <label>${t('tasks.oncelik')} <select id="priority">${selectOptions(PRIORITIES, asPriority(existing.priority), priorityLabel)}</select></label>
          <label>${t('tasks.zorluk')} <select id="difficulty"><option value="">—</option>${selectOptions<Difficulty>([1, 2, 3], asDifficulty(existing.difficulty) as Difficulty, difficultyLabel)}</select></label>
          <label>${t('tasks.tahmini_sure_saat')} <input type="number" id="estimate" min="0" step="0.25" value="${existing.estimate_min ? existing.estimate_min / 60 : ''}"></label>
          <label>${t('tasks.harcanan_sure')} <span class="timer-row"><span id="spent">${duration(spentMinutes(existing.spent_min, existing.timer_started))}</span>
            <button type="button" class="btn small" id="timer">${existing.timer_started ? `${icons.stop} ${t('tasks.durdur')}` : `${icons.play} ${t('tasks.baslat')}`}</button></span></label>
        </div>
        ${!board?._space ? `<p class="hint share-hint">${icons.users} ${esc(t('tasks.kisilere_atamak_icin_paylas'))} <button type="button" class="link" id="shareBoard">${esc(t('tasks.panoyu_paylas'))}</button></p>`
          : assignable ? '' : `<p class="hint">${esc(t('tasks.yalnizca_pano_sahibi_atayabilir'))}</p>`}
        <section id="comments"></section>
      </div>
      <div class="foot"><button type="button" class="btn danger" id="del">${t('notes.sil')}</button><span class="spacer"></span>
        <button type="button" class="btn" data-close>${t('ai.vazgec')}</button><button type="submit" class="btn primary">${t('ai.kaydet')}</button></div>
    </form>`, 'wide');
  const $ = <T extends HTMLElement>(s: string) => field<T>(dlg, s);
  const rich = module.createEditor($('#body'), existing.content ?? '', { space: () => (typeof existing._space === 'string' ? existing._space : null) });
  const comments = mountComments($('#comments'), { on: 'plans', id: existing.id, space: () => (typeof existing._space === 'string' ? existing._space : null) });
  dlg.addEventListener('close', () => {
    rich.destroy();
    comments.stop();
  });
  dlg.querySelectorAll('[data-close]').forEach((b) => b.addEventListener('click', () => dlg.close()));
  dlg.querySelector('#shareBoard')?.addEventListener('click', () => {
    dlg.close();
    if (board) editBoard(board);
  });
  $('#del').addEventListener('click', async () => {
    if (!(await ask(t('ui.silinsin_mi'), { danger: true }))) return;
    background(remove('plans', existing.id, existing));
    dlg.close();
  });
  $('#timer').addEventListener('click', () => {
    timer = toggleTimer({ ...existing, ...timer }) as typeof timer;
    $('#timer').innerHTML = timer.timer_started ? `${icons.stop} ${t('tasks.durdur')}` : `${icons.play} ${t('tasks.baslat')}`;
    $('#spent').textContent = duration(spentMinutes(timer.spent_min, timer.timer_started));
  });
  $<HTMLFormElement>('form').addEventListener('submit', (e) => {
    e.preventDefault();
    if (rich.isBusy()) return;
    const due = $<HTMLInputElement>('#due').value;
    const milestoneId = $<HTMLSelectElement>('#milestone').value || existing.milestone_id;
    const chosen = assignable
      ? [...dlg.querySelectorAll<HTMLInputElement>('input[name="assignee"]:checked')].map((i) => ({ uid: i.value, email: i.dataset.email ?? '' }))
      : before;
    const added = chosen.filter((m) => !before.some((b) => b.uid === m.uid) && m.uid !== myUid());
    const remind = $<HTMLSelectElement>('#remind').value;
    const estimate = Number($<HTMLInputElement>('#estimate').value);
    const done = $<HTMLInputElement>('#done').checked;
    background(save('plans', {
      ...withDone({ ...existing, ...timer }, done),
      ...(done === !!existing.done ? { done_at: existing.done_at ?? null } : {}),
      title: $<HTMLInputElement>('#title').value.trim() || existing.title,
      content: rich.markdown(),
      due_at: due ? new Date(due).toISOString() : null,
      remind: remind === '' ? null : Number(remind),
      ...withAssignees(chosen),
      assigned_by: added.length ? myUid() : existing.assigned_by ?? null,
      priority: asPriority($<HTMLSelectElement>('#priority').value),
      difficulty: asDifficulty($<HTMLSelectElement>('#difficulty').value),
      estimate_min: estimate > 0 ? Math.round(estimate * 60) : null,
      milestone_id: milestoneId,
      ...(milestoneId !== existing.milestone_id ? { position: undefined } : {}),
    }));
    notifyAssigned(existing._space, added.map((m) => m.uid));
    dlg.close();
  });
  $<HTMLInputElement>('#title').focus();
}

// Menus

function planActions(p: Plan): MenuAction[] {
  const board = all.find((b) => b.id === p.board_id);
  if (p.type === 'card') {
    const others = milestonesOf(all, p.board_id ?? '').filter((m) => m.id !== p.milestone_id);
    return [
      { label: t('expense-import.duzenle'), icon: icons.edit, hint: 'Enter', run: () => void editCard(p) },
      {
        label: p.done ? t('notes.tamamlanmadi_olarak_isaretle') : t('notes.tamamlandi_olarak_isaretle'),
        icon: p.done ? icons.undo : icons.check, hint: 'X',
        run: () => background(save('plans', withDone(p, !p.done))),
      },
      {
        label: p.timer_started ? t('tasks.zamanlayiciyi_durdur') : t('tasks.zamanlayiciyi_baslat'),
        icon: p.timer_started ? icons.stop : icons.play,
        run: () => background(save('plans', toggleTimer(p))),
      },
      ...(p.done ? [] : [focusAction({ id: p.id, coll: 'plans', title: p.title })]),
      ...(board?._space && canAssign(board) ? [{
        label: t('tasks.kisi_ata'), icon: icons.userPlus, hint: 'A',
        run: () => pickAssignees(p),
      }] : []),
      ...(canAssign(board) && !isMine(p) ? [{
        label: t('tasks.bana_ata'), icon: icons.user,
        run: () => {
          const me = membersOf(p._space).find((m) => m.uid === myUid()) ?? { uid: myUid()!, email: '' };
          background(save('plans', { ...p, ...withAssignees([...assigneesOf(p), me]), assigned_by: myUid() }));
        },
      }] : []),
      ...(canAssign(board) && isMine(p) ? [{
        label: t('tasks.beni_cikar'), icon: icons.user,
        run: () => background(save('plans', { ...p, ...withAssignees(assigneesOf(p).filter((m) => m.uid !== myUid())) })),
      }] : []),
      ...(canAssign(board) && assigneesOf(p).some((m) => m.uid !== myUid()) ? [{
        label: t('tasks.atamayi_kaldir'), icon: icons.user,
        run: () => background(save('plans', { ...p, ...withAssignees([]) })),
      }] : []),
      ...others.map((m) => ({
        label: t('planning.tasi', { p0: m.title }), icon: icons.chevron,
        run: () => background(save('plans', { ...p, milestone_id: m.id, position: undefined })),
      })),
      { label: t('notes.sil'), icon: icons.trash, danger: true, hint: 'Del', run: () => void ask(t('ui.silinsin_mi'), { danger: true }).then((ok) => ok && background(remove('plans', p.id, p))) },
    ];
  }
  if (p.type === 'milestone' && board) {
    return [
      { label: t('expense-import.duzenle'), icon: icons.edit, hint: 'Enter', run: () => editMilestone(p, board) },
      {
        label: p.done ? t('notes.tamamlanmadi_olarak_isaretle') : t('notes.tamamlandi_olarak_isaretle'),
        icon: p.done ? icons.undo : icons.check, hint: 'X',
        run: () => background(save('plans', { ...p, done: !p.done })),
      },
      { label: t('notes.sil'), icon: icons.trash, danger: true, hint: 'Del', run: () => deleteMilestone(p) },
    ];
  }
  return [
    { label: t('planning.ac'), icon: icons.kanban, hint: 'Enter', run: () => (location.hash = `#/planning/${p.id}`) },
    { label: t('expense-import.duzenle'), icon: icons.edit, run: () => editBoard(p) },
    ...spaceActions('plans', p, (to) => moveBoard(p, to)),
    { label: t('notes.sil'), icon: icons.trash, danger: true, hint: 'Del', run: () => void ask(t('planning.pano_silinsin_mi', { p0: p.title }), { danger: true }).then((ok) => ok && deleteBoard(p)) },
  ];
}

// Views

/** Open cards per person on a board, with their estimated hours. */
function workload(board: Plan) {
  const open = boardCards(all, board.id).filter((c) => !c.done && assigneesOf(c).length);
  if (!open.length) return '';
  const per = new Map<string, { email: string; count: number; minutes: number }>();
  for (const c of open) {
    for (const m of assigneesOf(c)) {
      const row = per.get(m.uid) ?? { email: m.email || '?', count: 0, minutes: 0 };
      row.count++;
      row.minutes += c.estimate_min ?? 0;
      per.set(m.uid, row);
    }
  }
  return `<span class="workload">${[...per.entries()].map(([uid, r]) =>
    `<span class="load">${avatar(r.email, uid === myUid())}${r.count}${r.minutes ? ` · ${esc(duration(r.minutes))}` : ''}</span>`).join('')}</span>`;
}

/** Open cards given to me across every board, most urgent first. */
function myTasks() {
  const mine = all.filter((c) => c.type === 'card' && !c.done && isMine(c)).sort((a, b) =>
    (a.due_at ?? '9999').localeCompare(b.due_at ?? '9999') || priorityRank(a.priority) - priorityRank(b.priority));
  if (!mine.length) return '';
  return `<section class="my-tasks"><h3>${icons.user} ${t('tasks.bana_atanan_gorevler')} <span class="count">${mine.length}</span></h3>
    <ul>${mine.slice(0, 12).map((c) => {
      const board = all.find((b) => b.id === c.board_id);
      return `<li data-id="${c.id}" tabindex="0" class="${isLate(c) ? 'late' : ''}"><input type="checkbox" data-card-done aria-label="${esc(t('planning.tamamlandi'))}">
        <button type="button" class="link tree-open">${esc(c.title)}</button>
        <span class="muted">${esc(board?.title ?? '')}</span>${dueChip(c.due_at)}${priorityChip(c.priority)}${timeChip(c.estimate_min, c.spent_min, c.timer_started)}</li>`;
    }).join('')}</ul></section>`;
}

function boardList(host: HTMLElement, query: string) {
  const q = query.trim().toLocaleLowerCase();
  const list = boards(all).filter((b) => !q || `${b.title} ${b.description ?? ''}`.toLocaleLowerCase().includes(q));
  host.innerHTML = `
    <div class="page-head"><h2 class="module-heading">${icons.kanban} ${t('planning.panolar')}</h2>
      <button class="btn primary" data-new-board>${icons.plus} ${t('planning.yeni_pano')}</button></div>
    ${q ? '' : myTasks()}
    ${list.length ? `<div class="board-grid" data-drop="boards">${list.map((b) => {
      const cards = boardCards(all, b.id);
      const { done, total, pct } = progressOf(cards);
      const ms = milestonesOf(all, b.id);
      const next = ms.filter((m) => !m.done && m.due_at).sort((x, y) => x.due_at!.localeCompare(y.due_at!))[0];
      return `<article class="board-tile" data-id="${b.id}" tabindex="0" style="--c:${esc(b.color ?? COLORS[0])}">
        <h3><span class="title">${esc(b.title)}</span>${recordMenuButton()}</h3>
        ${b.description ? `<p>${esc(b.description)}</p>` : ''}
        ${spaceBadge(b)}
        ${bar(pct, 'var(--c)')}
        <div class="meta"><span>${t('planning.kart_sayisi', { p0: done, p1: total })}</span><span>${t('planning.tas_sayisi', { p0: ms.length })}</span>
          ${next ? `<span>${esc(next.title)} ${dueChip(next.due_at)}</span>` : ''}</div>
      </article>`;
    }).join('')}</div>`
    : emptyState(q ? icons.search : icons.kanban, q ? t('planning.eslesen_pano_yok') : t('planning.henuz_pano_yok'))}`;
}

type CardFilter = 'all' | 'mine' | 'late' | 'open';
const FILTER_KEY = 'reminote.plan-filter';

/** The people on a card; a button that opens the people picker when I may hand it out. */
function whoButton(c: Plan, board: Plan | undefined) {
  const list = assigneesOf(c);
  if (!board?._space || !canAssign(board)) return avatars(list);
  const label = t('tasks.kisi_ata');
  return `<button type="button" class="assign-btn ${list.length ? '' : 'empty'}" data-assign title="${esc(label)}" aria-label="${esc(label)}">${list.length ? avatars(list) : `${icons.userPlus}<span>${esc(label)}</span>`}</button>`;
}

/** Picks who does a card (only people in the board's space). */
export function pickAssignees(card: Plan) {
  const before = assigneesOf(card);
  const people = membersOf(card._space);
  for (const m of before) if (!people.some((p) => p.uid === m.uid)) people.push(m);
  formDialog({
    title: t('tasks.kisi_ata'),
    body: `<p class="hint">${esc(card.title)}</p><div class="people people-list" role="group" aria-label="${esc(t('tasks.atanan_kisiler'))}">${people.map((m) => `<label class="person-chip">
      <input type="checkbox" name="assignee" value="${esc(m.uid)}" data-email="${esc(m.email)}" ${before.some((b) => b.uid === m.uid) ? 'checked' : ''}>
      ${avatar(m.email || '?', m.uid === myUid())}<span>${esc(m.uid === myUid() ? `${m.email} (${t('sharing.sen')})` : m.email)}</span></label>`).join('')}</div>`,
    onSubmit: (form) => {
      const chosen = [...form.querySelectorAll<HTMLInputElement>('input[name="assignee"]:checked')].map((i) => ({ uid: i.value, email: i.dataset.email ?? '' }));
      const added = chosen.filter((m) => !before.some((b) => b.uid === m.uid) && m.uid !== myUid());
      background(save('plans', { ...card, ...withAssignees(chosen), assigned_by: added.length ? myUid() : card.assigned_by ?? null }));
      notifyAssigned(card._space, added.map((m) => m.uid));
      if (added.length) toast(t('tasks.atandi_bildirim_gitti', { p0: added.map((m) => m.email).join(', ') }));
    },
  });
}

function cardMeta(c: Plan, items: { done: boolean }[]) {
  const parts = [
    dueChip(c.due_at, c.done),
    priorityChip(c.priority),
    difficultyChip(c.difficulty),
    timeChip(c.estimate_min, c.spent_min, c.timer_started),
    items.length ? `<span class="tree-count">☑ ${items.filter((i) => i.done).length}/${items.length}</span>` : '',
    commentChip(c.id),
  ].join('');
  const who = whoButton(c, all.find((b) => b.id === c.board_id));
  return parts || who ? `<div class="meta">${parts}<span class="grow"></span>${who}</div>` : '';
}

function boardView(host: HTMLElement, board: Plan, query: string, mode: 'board' | 'tree', filter: CardFilter) {
  const q = query.trim().toLocaleLowerCase();
  const shown = (c: Plan) =>
    filter === 'mine' ? isMine(c) : filter === 'late' ? isLate(c) : filter === 'open' ? !c.done : true;
  const ms = milestonesOf(all, board.id);
  const { done, total, pct } = progressOf(boardCards(all, board.id));
  const matches = (c: Plan) => !q || `${c.title} ${plainText(c.content ?? '')}`.toLocaleLowerCase().includes(q);
  const head = `<div class="plan-head" style="--c:${esc(board.color ?? COLORS[0])}">
      <a class="btn" href="#/planning" aria-label="${esc(t('planning.panolar'))}">←</a>
      <div class="grow"><h2>${esc(board.title)}</h2>${board.description ? `<p>${esc(board.description)}</p>` : ''}
        <div class="plan-progress">${bar(pct, 'var(--c)')}<span>${t('planning.kart_sayisi', { p0: done, p1: total })} · %${pct}</span></div></div>
      <div class="seg" role="group"><button type="button" data-mode="board" aria-pressed="${mode === 'board'}" class="${mode === 'board' ? 'on' : ''}">${icons.kanban}<span>${t('planning.pano')}</span></button>
        <button type="button" data-mode="tree" aria-pressed="${mode === 'tree'}" class="${mode === 'tree' ? 'on' : ''}">${icons.tree}<span>${t('planning.agac')}</span></button></div>
      ${board._space ? '' : `<button class="btn" data-edit-board title="${esc(t('tasks.kisilere_atamak_icin_paylas'))}">${icons.users}<span class="hide-narrow">${t('tasks.panoyu_paylas')}</span></button>`}
      <button class="btn" data-edit-board aria-label="${esc(t('expense-import.duzenle'))}">${icons.edit}</button>
    </div>
    <div class="chips plan-filter" role="group" aria-label="${esc(t('tasks.filtre'))}">${(
      [['all', t('tasks.tumu')], ['open', t('tasks.acik')], ['mine', t('tasks.bana_atanan')], ['late', t('tasks.geciken')]] as [CardFilter, string][]
    ).map(([k, label]) => `<button type="button" class="chip ${filter === k ? 'on' : ''}" data-filter="${k}" aria-pressed="${filter === k}">${esc(label)}</button>`).join('')}
      ${workload(board)}</div>`;

  if (mode === 'tree') {
    host.innerHTML = `${head}<ul class="tree">${ms.map((m) => {
      const cards = cardsOf(all, m.id).filter(matches).filter(shown);
      const p = progressOf(cardsOf(all, m.id));
      return `<li data-id="${m.id}"><details open><summary><span class="tree-title ${m.done ? 'done' : ''}">${esc(m.title)}</span>
          ${dueChip(m.due_at, m.done)}<span class="tree-pct">${bar(m.done ? 100 : p.pct)} ${p.done}/${p.total}</span>${recordMenuButton()}</summary>
        <ul>${cards.map((c) => {
          const items = checklist(c.content);
          return `<li data-id="${c.id}" tabindex="0"><div class="tree-card"><input type="checkbox" data-card-done ${c.done ? 'checked' : ''} aria-label="${esc(t('planning.tamamlandi'))}">
              <button type="button" class="link tree-open ${c.done ? 'done' : ''}">${esc(c.title)}</button>${dueChip(c.due_at, c.done)}${priorityChip(c.priority)}${avatars(assigneesOf(c))}${commentChip(c.id)}
              ${items.length ? `<span class="tree-count">${items.filter((i) => i.done).length}/${items.length}</span>` : ''}${recordMenuButton()}</div>
            ${items.length ? `<ul class="tree-tasks">${items.map((i, n) => `<li><label><input type="checkbox" data-task="${n}" ${i.done ? 'checked' : ''}> <span class="${i.done ? 'done' : ''}">${esc(i.text)}</span></label></li>`).join('')}</ul>` : ''}
          </li>`;
        }).join('') || `<li class="tree-empty">${t('planning.kart_yok')}</li>`}
          <li class="tree-add"><form class="quick-card" data-milestone="${m.id}"><input name="title" maxlength="200" placeholder="${esc(t('planning.kart_ekle'))}" aria-label="${esc(t('planning.kart_ekle'))}"></form></li></ul></details></li>`;
    }).join('') || `<li class="tree-empty">${t('planning.ilk_kilometre_tasini_ekleyin')}</li>`}</ul>
    <button class="btn" data-add-milestone>${icons.plus} ${t('planning.kilometre_tasi_ekle')}</button>`;
    return;
  }

  host.innerHTML = `${head}
    <div class="board" data-scroll-x><div class="board-row" data-drop="row">${ms.map((m) => {
      const cards = cardsOf(all, m.id);
      const p = progressOf(cards);
      return `<section class="column ${m.done ? 'done' : ''}" data-id="${m.id}" tabindex="0" aria-label="${esc(m.title)}">
        <header class="col-head"><div class="grow"><h3>${esc(m.title)}</h3>
          <div class="col-meta">${dueChip(m.due_at, m.done)}<span>${p.done}/${p.total}</span></div>${bar(m.done ? 100 : p.pct)}</div>${recordMenuButton()}</header>
        <div class="col-cards" data-drop="cards" data-milestone="${m.id}">${cards.filter(matches).filter(shown).map((c) => {
          const items = checklist(c.content);
          return `<article class="plan-card ${c.done ? 'done' : ''} ${isLate(c) ? 'late' : ''} prio-${asPriority(c.priority)}" data-id="${c.id}" tabindex="0">
            <div class="plan-card-top"><input type="checkbox" data-card-done ${c.done ? 'checked' : ''} aria-label="${esc(t('planning.tamamlandi'))}">
              <span class="title">${esc(c.title)}</span>${recordMenuButton()}</div>
            ${c.content && !items.length ? `<div class="md">${markdownHtml(c.content)}</div>` : ''}
            ${cardMeta(c, items)}
          </article>`;
        }).join('')}</div>
        <form class="quick-card" data-milestone="${m.id}"><input name="title" maxlength="200" placeholder="${esc(t('planning.kart_ekle'))}" aria-label="${esc(t('planning.kart_ekle'))}"></form>
      </section>`;
    }).join('')}<button type="button" class="add-column" data-drop-end data-add-milestone>${icons.plus} ${t('planning.kilometre_tasi_ekle')}</button></div></div>`;
  hydrate(host);
}

routes.planning = (host, ctx) => {
  const boardId = ctx.args[0];
  let mode: 'board' | 'tree' = localStorage.getItem(VIEW_KEY) === 'tree' ? 'tree' : 'board';
  let filter = (localStorage.getItem(FILTER_KEY) as CardFilter | null) ?? 'all';
  let ready = false;

  const render = () => {
    if (!ready) {
      host.innerHTML = `<div class="empty">${t('admin.yukleniyor')}</div>`;
      return;
    }
    const board = boardId ? all.find((p) => p.id === boardId && p.type === 'board') : undefined;
    if (boardId && !board) {
      host.innerHTML = `<div class="empty">${t('planning.pano_bulunamadi')} <a href="#/planning">${t('planning.panolar')}</a></div>`;
      return;
    }
    const active = document.activeElement as HTMLElement | null;
    const typing = active instanceof HTMLInputElement && host.contains(active) && active.closest('.quick-card') ? active : null;
    const selection = typing && [typing.selectionStart, typing.selectionEnd] as const;
    const typingIn = typing?.form?.dataset.milestone;
    const focused = typing ? undefined : active?.closest<HTMLElement>('[data-id]')?.dataset.id;
    // A save or someone else's change draws the board again: what is being typed, the scroll
    // position and the closed branches stay as they were.
    const typed = new Map([...host.querySelectorAll<HTMLFormElement>('.quick-card')].map((f) => [f.dataset.milestone, val(f, 'title') && (f.elements.namedItem('title') as HTMLInputElement).value]));
    const scrolled = host.querySelector('.board')?.scrollLeft ?? 0;
    const closed = [...host.querySelectorAll<HTMLElement>('.tree > li')].filter((li) => li.querySelector('details:not([open])')).map((li) => li.dataset.id);
    if (board) {
      boardView(host, board, ctx.query(), mode, filter);
      const columns = host.querySelector('.board');
      if (columns) columns.scrollLeft = scrolled;
      host.querySelectorAll<HTMLElement>('.tree > li').forEach((li) => {
        if (closed.includes(li.dataset.id)) li.querySelector('details')!.open = false;
      });
      host.querySelectorAll<HTMLFormElement>('.quick-card').forEach((f) => {
        const input = f.elements.namedItem('title') as HTMLInputElement;
        input.value = typed.get(f.dataset.milestone) ?? '';
        if (selection && f.dataset.milestone === typingIn) {
          input.focus({ preventScroll: true });
          input.setSelectionRange(...selection);
        }
      });
    }
    else boardList(host, ctx.query());
    if (focused) host.querySelector<HTMLElement>(`[data-id="${focused}"]`)?.focus({ preventScroll: true });
  };

  const find = (id: string) => all.find((p) => p.id === id);
  bindRecordMenu<Plan>(host, 'plans', find, (p) => (p.type === 'card' ? void editCard(p) : p.type === 'board' ? editBoard(p) : undefined), planActions);

  host.addEventListener('click', (e) => {
    const target = e.target as HTMLElement;
    const board = boardId ? find(boardId) : undefined;
    if (target.closest('[data-new-board]')) return editBoard(null);
    if (target.closest('[data-edit-board]') && board) return editBoard(board);
    if (target.closest('[data-add-milestone]') && board) return editMilestone(null, board);
    const filterButton = target.closest<HTMLElement>('[data-filter]');
    if (filterButton) {
      filter = filterButton.dataset.filter as CardFilter;
      localStorage.setItem(FILTER_KEY, filter);
      return render();
    }
    const modeButton = target.closest<HTMLElement>('[data-mode]');
    if (modeButton) {
      mode = modeButton.dataset.mode as 'board' | 'tree';
      localStorage.setItem(VIEW_KEY, mode);
      return render();
    }
    const row = target.closest<HTMLElement>('[data-id]');
    const item = row && find(row.dataset.id!);
    if (!item) return;
    if (target.matches('[data-card-done]')) {
      if ((target as HTMLInputElement).checked) haptic();
      background(save('plans', withDone(item, (target as HTMLInputElement).checked)));
      return;
    }
    if (target.matches('[data-task]')) {
      const box = target as HTMLInputElement;
      background(save('plans', { ...item, content: toggleTask(item.content ?? '', Number(box.dataset.task), box.checked) }));
      return;
    }
    if (target.closest('[data-assign]') && item.type === 'card') return pickAssignees(item);
    if (target.closest('input, a, select, textarea, .quick-card, summary, [data-record-menu]')) return;
    if (item.type === 'card') void editCard(item);
    else if (item.type === 'board') location.hash = `#/planning/${item.id}`;
    else if (item.type === 'milestone' && target.closest('.col-head h3') && board) editMilestone(item, board);
  });

  host.addEventListener('submit', (e) => {
    const form = (e.target as HTMLElement).closest<HTMLFormElement>('.quick-card');
    if (!form) return;
    e.preventDefault();
    const milestone = find(form.dataset.milestone!);
    const title = val(form, 'title');
    if (!milestone || !title) return;
    addCard(milestone, title);
    form.reset();
    // Keep typing cards into the same column.
    requestAnimationFrame(() => host.querySelector<HTMLInputElement>(`.quick-card[data-milestone="${milestone.id}"] input`)?.focus());
  });

  enableReorder(host, {
    enabled: () => !ctx.query().trim(),
    onDrop: ({ id, order, container }) => {
      const moved = find(id);
      if (!moved) return;
      const milestoneId = container.dataset.milestone;
      const changes = positionsFor(order, id, (other) => {
        const p = find(other)?.position;
        return typeof p === 'number' ? p : null;
      });
      const movedColumn = moved.type === 'card' && milestoneId && milestoneId !== moved.milestone_id;
      for (const [pid, position] of changes) {
        const p = find(pid)!;
        background(save('plans', { ...p, position, ...(pid === id && movedColumn ? { milestone_id: milestoneId } : {}) }));
      }
      if (movedColumn && !changes.has(id)) background(save('plans', { ...moved, milestone_id: milestoneId }));
    },
  });

  // New cards are typed straight into a column: Enter adds, Escape leaves the field.
  host.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && (e.target as HTMLElement).closest('.quick-card')) (e.target as HTMLElement).blur();
  });

  const stop = watch<Plan>('plans', (docs) => {
    all = docs;
    ready = true;
    render();
  });
  const stopComments = watch('comments', render);
  // Running timers and late marks move on with the clock.
  const tick = window.setInterval(() => {
    if (all.some((p) => p.timer_started) && !host.contains(document.activeElement)) render();
  }, 60_000);
  return {
    stop: () => {
      stop();
      stopComments();
      clearInterval(tick);
    },
    refresh: render,
    searchPlaceholder: boardId ? t('planning.kartlarda_ara') : t('planning.panolarda_ara'),
  };
};

/** "Add" on the planning page: a card in the first open milestone of the open board, else a new board. */
export function createOnPlanning() {
  const boardId = location.hash.split('/')[2];
  const board = boardId && all.find((p) => p.id === boardId);
  if (!board) return editBoard(null);
  const milestone = milestonesOf(all, board.id).find((m) => !m.done);
  if (!milestone) return editMilestone(null, board);
  const input = document.querySelector<HTMLInputElement>(`.quick-card[data-milestone="${milestone.id}"] input`);
  input?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  input?.focus();
}
