// The sharing screen (#/sharing) and the small pieces other modules use:
// the "who sees this" picker in forms, the space badge and the move actions.

import { t } from './i18n';
import { icons } from './icons';
import type { MenuAction } from './record-menu';
import { routes } from './routes';
import {
  SHAREABLE,
  acceptInvitation,
  createSpace,
  declineInvitation,
  deleteSpace,
  invite,
  leaveSpace,
  myUid,
  onSpaces,
  pendingInvitations,
  removeMember,
  renameSpace,
  setModules,
  spaces,
  withdrawInvite,
  type Shareable,
  type Space,
} from './spaces';
import { autoSpace, placePrefs, save, setPlacePref, spaceName, spacesFor, type Collection, type Doc } from './sync';
import { ask, askText, background, esc, toast } from './ui';

const moduleLabel = (m: Shareable) =>
  ({
    notes: t('sharing.notlar_ve_gorevler'),
    fridge: t('ai.buzdolabi'),
    shopping: t('food.alisveris'),
    expenses: t('home.harcamalar'),
    plans: t('shortcuts.planlama'),
    budgets: t('nav.butceler'),
    meals: t('nav.yemek_plani'),
    docs: t('nav.dosyalar'),
  })[m];

/** Per module: where a new record goes unless the form says otherwise. */
function placesCard() {
  const prefs = placePrefs();
  const rows = SHAREABLE.map((m) => {
    const options = spacesFor(m);
    const auto = autoSpace(m);
    const autoName = auto ? spaceName(auto) : t('places.kisisel');
    const now = prefs[m] ?? 'auto';
    return `<label class="place-row"><span>${esc(moduleLabel(m))}</span>
      <select data-place="${m}">
        <option value="auto" ${now === 'auto' ? 'selected' : ''}>${esc(t('places.otomatik', { p0: autoName }))}</option>
        <option value="personal" ${now === 'personal' ? 'selected' : ''}>🔒 ${esc(t('places.kisisel'))}</option>
        ${options.map((sp) => `<option value="${esc(sp.id)}" ${now === sp.id ? 'selected' : ''}>👥 ${esc(sp.name)}</option>`).join('')}
      </select></label>`;
  }).join('');
  return `<section class="card places"><h3>${esc(t('places.yeni_kayitlar_nereye'))}</h3>
    <p class="muted">${esc(t('places.aciklama'))}</p>${rows}</section>`;
}

// Pieces for the other modules

/** A "who sees this" select for a form, or nothing when no space shares this module. */
export function spaceField(name: Collection, record: Doc) {
  const options = spacesFor(name);
  if (!options.length) return '';
  const current = typeof record._space === 'string' ? record._space : '';
  return `<label class="field full space-field">${t('sharing.kimler_gorsun')}
    <select name="_space">
      <option value="">🔒 ${esc(t('sharing.yalnizca_ben'))}</option>
      ${options.map((s) => `<option value="${esc(s.id)}"${s.id === current ? ' selected' : ''}>👥 ${esc(s.name)}</option>`).join('')}
    </select></label>`;
}

/** The space picked in a form made with [spaceField]; the record's own when there is no picker. */
export function readSpaceField(form: HTMLFormElement, record: Doc): string | null {
  const select = form.querySelector<HTMLSelectElement>('select[name=_space]');
  if (!select) return typeof record._space === 'string' ? record._space : null;
  return select.value || null;
}

/** A small badge on shared records: the space's name. */
export function spaceBadge(record: Doc) {
  const name = spaceName(typeof record._space === 'string' ? record._space : null);
  return name ? `<span class="space-badge" title="${esc(t('sharing.ortak_alan', { p0: name }))}">${icons.users}<span>${esc(name)}</span></span>` : '';
}

/** Menu entries that move a record to private or to another space. */
export function spaceActions(name: Collection, record: Doc, move = (to: string | null) => save(name, { ...record, _space: to })): MenuAction[] {
  const here = typeof record._space === 'string' ? record._space : null;
  const others = spacesFor(name).filter((s) => s.id !== here);
  const actions: MenuAction[] = [];
  if (here) actions.push({ label: t('sharing.yalnizca_bana_tasi'), icon: icons.lock, run: () => void background(move(null)) });
  for (const s of others) {
    actions.push({ label: t('sharing.alanina_tasi', { p0: s.name }), icon: icons.users, run: () => void background(move(s.id)) });
  }
  return actions;
}

// The screen

const moduleChecks = (modules: Space['modules'], disabled = false) =>
  `<div class="module-checks">${SHAREABLE.map(
    (m) => `<label class="check-row"><input type="checkbox" name="m_${m}"${modules[m] ? ' checked' : ''}${disabled ? ' disabled' : ''}> ${esc(moduleLabel(m))}</label>`,
  ).join('')}</div>`;

const readModules = (root: HTMLElement) =>
  Object.fromEntries(SHAREABLE.map((m) => [m, root.querySelector<HTMLInputElement>(`[name=m_${m}]`)?.checked === true])) as Space['modules'];

function spaceCard(s: Space) {
  const uid = myUid();
  const owner = s.owner === uid;
  const members = s.members
    .map((m, i) => {
      const email = s.member_emails[i] ?? '';
      const tags = [m === s.owner ? t('sharing.sahip') : '', m === uid ? t('sharing.sen') : ''].filter(Boolean).join(' · ');
      return `<li><span class="grow">${esc(email)}${tags ? ` <span class="muted">(${esc(tags)})</span>` : ''}</span>
        ${owner && m !== uid ? `<button class="btn small danger" data-act="remove" data-uid="${esc(m)}">${t('sharing.cikar')}</button>` : ''}</li>`;
    })
    .join('');
  const invited = s.invited
    .map(
      (email) => `<li><span class="grow">${esc(email)} <span class="muted">(${t('sharing.davet_bekliyor')})</span></span>
        <button class="btn small" data-act="withdraw" data-email="${esc(email)}">${t('sharing.geri_al')}</button></li>`,
    )
    .join('');
  return `<section class="space-card card" data-space="${esc(s.id)}">
    <div class="space-head">
      <h3>${icons.users} ${esc(s.name)}</h3>
      ${s.ready ? '' : `<span class="pill">${t('sharing.anahtar_bekleniyor')}</span>`}
      <span class="spacer"></span>
      ${owner ? `<button class="btn small" data-act="rename">${t('expense-import.duzenle')}</button>` : ''}
      ${owner ? `<button class="btn small danger" data-act="delete">${t('notes.sil')}</button>` : `<button class="btn small danger" data-act="leave">${t('sharing.ayril')}</button>`}
    </div>
    <h4>${t('sharing.paylasilan_moduller')}</h4>
    ${moduleChecks(s.modules, !owner)}
    <h4>${t('sharing.uyeler')}</h4>
    <ul class="member-list">${members}${invited}</ul>
    <form class="invite-row" data-act="invite">
      <input type="email" name="email" required placeholder="${esc(t('sharing.e_posta_ile_davet_et'))}" aria-label="${esc(t('sharing.e_posta_ile_davet_et'))}">
      <button class="btn primary">${t('sharing.davet_et')}</button>
    </form>
  </section>`;
}

routes.sharing = (host) => {
  let shown = '';
  // The server is asked every few seconds: only a real change draws the page again, and the
  // new space being filled in is kept.
  const render = (force = false) => {
    const invites = pendingInvitations();
    const list = spaces();
    const html = `
      <div class="page-head"><h2 class="module-heading">${icons.users} ${t('sharing.ortak_alanlar')}</h2></div>
      <p class="muted sharing-intro">${t('sharing.aciklama')}</p>
      ${invites.length ? `<section class="card invitations"><h3>${t('sharing.davetler')}</h3>${invites
        .map(
          (s) => `<div class="item" data-invite="${esc(s.id)}"><div class="grow"><div class="name">${esc(s.name)}</div>
            <div class="sub">${esc(s.member_emails.join(', '))}</div></div>
            <button class="btn" data-act="decline">${t('sharing.reddet')}</button>
            <button class="btn primary" data-act="accept">${t('sharing.katil')}</button></div>`,
        )
        .join('')}</section>` : ''}
      ${list.map(spaceCard).join('')}
      ${list.length ? placesCard() : ''}
      <form class="card new-space" id="newSpace">
        <h3>${t('sharing.yeni_ortak_alan')}</h3>
        <label class="field">${t('sharing.alan_adi')} <input name="name" required maxlength="80" placeholder="${esc(t('sharing.or_aile'))}"></label>
        ${moduleChecks({ notes: true, fridge: true, shopping: true, expenses: true, plans: false })}
        <button class="btn primary">${t('sharing.olustur')}</button>
      </form>`;
    if (html === shown && !force) return;
    const fields = () => [...host.querySelectorAll<HTMLInputElement>('#newSpace input')];
    const before = new Map(fields().map((i) => [i.name, { value: i.value, checked: i.checked }]));
    host.innerHTML = shown = html;
    for (const i of fields()) Object.assign(i, before.get(i.name));
  };

  const find = (el: Element) => spaces().find((s) => s.id === el.closest<HTMLElement>('[data-space]')?.dataset.space);

  host.addEventListener('click', async (e) => {
    const button = (e.target as HTMLElement).closest<HTMLElement>('button[data-act]');
    if (!button) return;
    const act = button.dataset.act;
    const invitation = pendingInvitations().find((s) => s.id === button.closest<HTMLElement>('[data-invite]')?.dataset.invite);
    if (invitation && act === 'accept') return void background(acceptInvitation(invitation).then(() => toast(t('sharing.katildiniz', { p0: invitation.name }))));
    if (invitation && act === 'decline') return void background(declineInvitation(invitation));
    const space = find(button);
    if (!space) return;
    if (act === 'rename') {
      const name = (await askText(t('sharing.alan_adi'), space.name))?.trim();
      if (name) void background(renameSpace(space, name));
    } else if (act === 'delete') {
      if (await ask(t('sharing.silinsin_mi', { p0: space.name }), { danger: true })) void background(deleteSpace(space));
    } else if (act === 'leave') {
      if (await ask(t('sharing.ayrilinsin_mi', { p0: space.name }), { danger: true })) void background(leaveSpace(space));
    } else if (act === 'remove') {
      const index = space.members.indexOf(button.dataset.uid!);
      if (await ask(t('sharing.cikarilsin_mi', { p0: space.member_emails[index] ?? '' }), { danger: true })) {
        void background(removeMember(space, button.dataset.uid!));
      }
    } else if (act === 'withdraw') {
      void background(withdrawInvite(space, button.dataset.email!));
    }
  });

  host.addEventListener('change', (e) => {
    const place = (e.target as HTMLElement).closest<HTMLSelectElement>('select[data-place]');
    if (place) {
      setPlacePref(place.dataset.place as Collection, place.value);
      toast(t('places.kaydedildi'));
      return;
    }
    const input = e.target as HTMLInputElement;
    if (!input.name.startsWith('m_')) return;
    const space = find(input);
    const card = input.closest<HTMLElement>('[data-space]');
    // Drawn again even when it failed, so the tick shows what is really shared.
    if (space && card) void background(setModules(space, readModules(card))).finally(() => render(true));
  });

  host.addEventListener('submit', (e) => {
    e.preventDefault();
    const form = e.target as HTMLFormElement;
    if (form.id === 'newSpace') {
      const name = (form.elements.namedItem('name') as HTMLInputElement).value.trim();
      if (!name) return;
      void background(
        createSpace(name, readModules(form)).then(() => {
          toast(t('sharing.alan_olusturuldu'));
          form.reset();
          (document.activeElement as HTMLElement | null)?.blur();
          render();
        }),
      );
      return;
    }
    const space = find(form);
    const email = (form.elements.namedItem('email') as HTMLInputElement | null)?.value ?? '';
    if (space && form.dataset.act === 'invite') {
      void invite(space, email)
        .then(() => {
          toast(t('sharing.davet_gonderildi', { p0: email.trim() }));
          form.reset();
          (document.activeElement as HTMLElement | null)?.blur();
          render();
        })
        .catch((err: Error) => toast(err.message === 'invalid-email' ? t('sharing.gecersiz_e_posta') : t('ui.kaydedilemedi_baglantinizi_kontrol_edin')));
    }
  });

  render();
  const stop = onSpaces(() => {
    // Keep what is being typed: no re-render while a text field in this screen has focus.
    const active = document.activeElement;
    const typing = active instanceof HTMLInputElement && active.type !== 'checkbox' && host.contains(active);
    if (!typing) render();
  });
  return { stop: () => void stop() };
};
