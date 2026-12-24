import { t } from './i18n';
import { icons } from './icons';
import { currentPeriod, periodBoundary, periodDay } from './period';
import { daysLeft, isIncome } from './food';
import { mountHabitStrip } from './habits';
import { mountPinnedCounters } from './counters';
import type { Route } from './routes';
import { currentUid, watch, type Doc } from './sync';
import { esc, money } from './ui';

type Tile = { path: string; icon: string; label: string; color: string; summary: (docs: Doc[]) => string; collection: 'shopping' | 'expenses' | 'notes' };

const highlights: Tile[] = [
  {
    path: 'notes',
    icon: icons.note,
    get label() { return t('recipes.notlar'); },
    color: '#0D9488',
    collection: 'notes',
    summary: (docs) => t('notes.kayit', { p0: docs.filter((n) => n.kind === 'note').length }),
  },
  {
    path: 'tasks',
    icon: icons.todo,
    get label() { return t('shortcuts.planlama'); },
    color: '#2563EB',
    collection: 'notes',
    summary: (docs) => {
      const open = docs.filter((n) => n.kind === 'todo' && !n.is_done);
      const late = open.filter((n) => typeof n.due_at === 'string' && Date.parse(n.due_at) < Date.now()).length;
      return `${t('tasks.openCount', { p0: open.length })}${late ? ` · <b class="warn">${t('tasks.geciken_sayi', { p0: late })}</b>` : ''}`;
    },
  },
  {
    path: 'shopping',
    icon: icons.house,
    get label() { return t('nav.household'); },
    color: '#EA580C',
    collection: 'shopping',
    summary: (d) => {
      const open = d.filter((x) => !x.checked).length;
      return open ? t('home.shoppingCount', { p0: open }) : t('home.liste_bos');
    },
  },
  {
    path: 'expenses',
    icon: icons.wallet,
    get label() { return t("home.harcamalar"); },
    color: '#7C3AED',
    collection: 'expenses',
    summary: (d) => {
      const day = periodDay(currentUid());
      const month = currentPeriod(new Date(), day);
      const start = periodBoundary(month, day).getTime();
      const end = periodBoundary(month, day, 1).getTime();
      const total = d
        .filter((x) => {
          const date = Date.parse(String(x.spent_at ?? ''));
          return !isIncome(x.category) && date >= start && date < end && (x.currency ?? 'TRY') === 'TRY';
        })
        .reduce((s, x) => s + Number(x.amount ?? 0), 0);
      return `${day === 1 ? t("home.bu_ay") : t("home.bu_donem")} ${money(total)}`;
    },
  },
];

const tileLink = (tile: Tile) => `<a class="module" href="#/${tile.path}" style="--c:${tile.color}">
  <span class="m-icon">${tile.icon}</span>
  <span class="m-text"><span class="m-label">${esc(tile.label)}</span><span class="m-sum" data-sum="${tile.path}">…</span>
      ${tile.path === 'shopping' ? '<span class="m-sum warn" data-expiring hidden></span>' : ''}</span>
</a>`;

export const mountHome: Route = (host) => {
  host.innerHTML = `
    <section class="modules highlights">${highlights.map(tileLink).join('')}</section>
    <section id="habitStripSlot"></section>
    <section id="countersSlot"></section>`;
  const update = (tile: Tile, docs: Doc[]) => {
    host.querySelector(`[data-sum="${tile.path}"]`)!.innerHTML = tile.summary(docs);
  };
  const stops = [
    ...highlights.map((tile) => watch(tile.collection, (docs) => update(tile, docs))),
    watch('fridge', (docs) => {
      const soon = docs.filter((item) => daysLeft(item.expires_at) <= 3).length;
      const warning = host.querySelector<HTMLElement>('[data-expiring]')!;
      warning.hidden = !soon;
      warning.textContent = t('home.tarihi_yakin', { p0: soon });
    }),
    mountHabitStrip(host.querySelector('#habitStripSlot')!),
    mountPinnedCounters(host.querySelector('#countersSlot')!),
  ];
  return { stop: () => stops.forEach((stop) => stop()) };
};
