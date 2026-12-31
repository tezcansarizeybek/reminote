import { enterView, installPullToRefresh, leaveView } from './feel';
import { assistantWindow, desktop } from './desktop';
import './files';
import { openPalette, setCommands, type PickItem } from './palette';
import { snapshot, watch, type NoteDoc as SyncNote } from './sync';
import { myMentions } from './comments';
import { installNativeShell, isNative, onAppLink } from './native';
import { loadCore } from './core';
import { startFreshness } from './freshness';
import { startOffline } from './offline';
import { forgetLock, lockNow, lockSet, openLockSettings, startLock } from './lock';
import { initializeLocale, languages, locale, selectLanguage, t } from './i18n';
import './style.css';
import './components.css';
import type { User } from 'firebase/auth';
import { mountHome } from './home';
import { mountDesktopWidget } from './desktop-widget';
import './fridge';
import './shopping';
import './recipes';
import './expenses';
import { openRecurring, startRecurring, stopRecurring } from './recurring';
import './planning';
import { icons } from './icons';
import { capture, openCreate, openQuickAdd } from './create';
import { mountNotes, openNoteEditor } from './notes';
import { openShoppingEditor } from './shopping';
import { startWidgets, stopWidgets } from './widgets';
import { clearAttachmentCache, shareAttachments } from './attachments';
import './admin';
import { adSlot } from './ads';
import { isAdmin } from './ai';
import { restorePlay } from './play';
import { routes, type Route } from './routes';
import { installShortcuts, showShortcuts } from './shortcuts';
import './sharing';
import './mentions';
import './agenda';
import './calendar';
import './habits';
import './counters';
import './meals';
import './tools';
import './aimece';
import { pushAimeceSession } from './aimece-session';
import { purgeOldTrash } from './trash';
import { mountFocusPill } from './focus';
import './templates';
import { settingsRoute } from './settings';
import './pages.css';
import { startReminders, stopReminders } from './reminders';
import { onSpaces, pendingInvitations, startSpaces, stopSpaces } from './spaces';
import {
  ensureMigrated,
  onUser,
  openEncryption,
  register,
  resetPassword,
  refreshAccount,
  serverAccount,
  signInEmail,
  signInGoogle,
  signOut,
  unsent,
  stopAllFeeds,
  unlockWithRecoveryKey,
} from './sync';
import { ask, dialog, esc, requestClose, toast } from './ui';

const app = document.getElementById('app')!;
let user: User | null = null;

function authError(e: unknown): string {
  const code = (e as { code?: string })?.code ?? '';
  if (code.includes('invalid-email')) return t("main.gecersiz_e_posta_adresi");
  if (code.includes('user-disabled')) return t("main.bu_hesap_devre_disi_birakilmis");
  if (/user-not-found|wrong-password|invalid-credential/.test(code)) return t("main.e_posta_veya_sifre_hatali");
  if (code.includes('email-already-in-use')) return t("main.bu_e_posta_zaten_kayitli");
  if (code.includes('weak-password')) return t("main.sifre_en_az_6_karakter_olmali");
  if (code.includes('too-many-requests')) return t("main.cok_fazla_deneme_biraz_sonra_tekrar");
  if (code.includes('network-request-failed')) return t("main.baglanti_yok");
  if (code.includes('popup-closed') || code.includes('cancelled-popup')) return '';
  if (code.includes('unauthorized-domain')) return t("main.bu_alan_adi_firebase_authentication_icin");
  return t("main.bir_seyler_ters_gitti_tekrar_deneyin");
}

// Sign-in and unlocking

function languagePicker() {
  return `<label class="language-picker"><span>${t("common.language")}</span><select data-language aria-label="${esc(t("common.language"))}">
    ${languages.map((code) => {
      const name = new Intl.DisplayNames([code], { type: 'language' }).of(code) ?? code;
      return `<option value="${code}" lang="${code}" ${code === locale() ? 'selected' : ''}>${esc(name)}</option>`;
    }).join('')}
  </select></label>`;
}

app.addEventListener('change', (event) => {
  if (event.target instanceof HTMLSelectElement && event.target.hasAttribute('data-language')) {
    selectLanguage(event.target.value);
  }
});

function renderSignIn() {
  app.innerHTML = `
  <div class="center"><form class="panel" id="login">
    ${languagePicker()}
    <img class="logo" src="/icon.png" alt="">
    <h1>Reminote</h1>
    <p>${t("main.notlariniz_gorevleriniz_buzdolabiniz_ve_alisveris_li")}</p>
    <label class="field">${t("main.e_posta")}<input name="email" type="email" autocomplete="email" required></label>
    <label class="field">${t("main.sifre")}<input name="password" type="password" autocomplete="current-password" required minlength="6"></label>
    <div class="error" id="err"></div>
    <button class="btn primary wide" type="submit">${t("main.giris_yap")}</button>
    <div class="row between" style="margin-top:10px">
      <button class="link" type="button" id="register">${t("main.hesap_olustur")}</button>
      <button class="link" type="button" id="reset">${t("main.sifremi_unuttum")}</button>
    </div>
    <div class="divider">${t("main.veya")}</div>
    <button class="btn wide" type="button" id="google">${t("main.google_ile_devam_et")}</button>
  </form></div>`;
  const form = app.querySelector<HTMLFormElement>('#login')!;
  const err = app.querySelector<HTMLElement>('#err')!;
  const values = () => ({
    email: (form.elements.namedItem('email') as HTMLInputElement).value,
    password: (form.elements.namedItem('password') as HTMLInputElement).value,
  });
  const busy = async (fn: () => Promise<void>) => {
    err.textContent = '';
    form.querySelectorAll('button').forEach((b) => (b.disabled = true));
    try {
      await fn();
    } catch (e) {
      err.textContent = authError(e);
    } finally {
      form.querySelectorAll('button').forEach((b) => (b.disabled = false));
    }
  };
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const { email, password } = values();
    void busy(() => signInEmail(email, password));
  });
  app.querySelector('#register')!.addEventListener('click', () => {
    if (!form.reportValidity()) return;
    const { email, password } = values();
    void busy(() => register(email, password));
  });
  app.querySelector('#reset')!.addEventListener('click', () => {
    const { email } = values();
    if (!email) {
      err.textContent = t("main.once_e_posta_adresinizi_yazin");
      return;
    }
    void busy(async () => {
      await resetPassword(email);
      err.textContent = t("main.sifre_sifirlama_baglantisi_gonderildi");
    });
  });
  app.querySelector('#google')!.addEventListener('click', () => void busy(signInGoogle));
}

/** Signs out, asking first when records written here have not reached the server: they go with the device's copy. */
async function leave() {
  const waiting = await unsent().catch(() => 1);
  if (waiting && !(await ask(t('main.gonderilmemis_kayitlar', { p0: waiting }), { danger: true }))) return;
  adSlot.account(null);
  await signOut();
}

// Bought, refunded or listed elsewhere: seen when the window comes back to the front.
window.addEventListener('reminote:account', () => { if (shellReady) adSlot.known(serverAccount()); });
document.addEventListener('visibilitychange', () => { if (shellReady && document.visibilityState === 'visible') void refreshAccount().then(restorePlay); });

window.addEventListener('reminote:refused', (e) => toast(t('sync.kayitlar_reddedildi', { p0: (e as CustomEvent<number>).detail })));

function renderMessage(title: string, text: string, withSignOut = false) {
  app.innerHTML = `<div class="center"><div class="panel">
    <img class="logo" src="/icon.png" alt=""><h1>${esc(title)}</h1><p>${esc(text)}</p>
    ${withSignOut ? `<button class="btn wide" id="out">${t("main.cikis_yap")}</button>` : ''}
  </div></div>`;
  app.querySelector('#out')?.addEventListener('click', () => void signOut());
}

function renderKeyEntry() {
  app.innerHTML = `
  <div class="center"><form class="panel" id="key">
    ${languagePicker()}
    <img class="logo" src="/icon.png" alt="">
    <h1>${t("main.kurtarma_anahtari")}</h1>
    <p>${t("main.recovery_help", { p0: `<b>${t("main.ayarlar_gizlilik")}</b>` })}</p>
    <label class="field">${t("main.anahtar")}<input name="k" autocomplete="off" spellcheck="false" required></label>
    <div class="error" id="err"></div>
    <button class="btn primary wide" type="submit">${t("main.kilidi_ac")}</button>
    <button class="btn wide" type="button" id="out" style="margin-top:8px">${t("main.cikis_yap")}</button>
  </form></div>`;
  const form = app.querySelector<HTMLFormElement>('#key')!;
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const key = (form.elements.namedItem('k') as HTMLInputElement).value;
    const ok = await unlockWithRecoveryKey(key).catch(() => false);
    if (ok) {
      renderShell();
      if (user) startSpaces(user).catch((e) => console.warn('Shared spaces unavailable', e));
    } else app.querySelector('#err')!.textContent = t("main.anahtar_bu_hesaba_ait_degil");
  });
  app.querySelector('#out')!.addEventListener('click', () => void signOut());
}

// Shell and routing

let cleanup: (() => void) | null = null;
let query = '';
let activePath = '';
let refreshView: (() => void) | null = null;

type Destination = [path: string, icon: string, label: string];
/** A menu entry; one with tabs opens on the first and shows the rest above the screen. */
type MenuItem = [...Destination, tabs?: Destination[]];

/** Files and AImece are top-level destinations in the desktop main window's bar. */
const desktopNavItems = (): MenuItem[] =>
  desktop?.kind === 'main'
    ? [
        ['files', icons.folder, t('nav.dosyalar')] as MenuItem,
        ...(desktop.aimece || desktop.openAimece
          ? ([['aimece', icons.command, 'AImece']] as MenuItem[])
          : []),
      ]
    : [];

const primaryItems = (): MenuItem[] => [
  ['', icons.overview, t('home.ana_sayfa')],
  ['notes', icons.note, t('shortcuts.planlama'), [
    ['notes', icons.note, t('recipes.notlar')],
    ['tasks', icons.todo, t('notes.gorevler')],
    ['planning', icons.kanban, t('planning.panolar')],
    ['calendar', icons.calendarDays, t('nav.takvim')],
    ['agenda', icons.calendar, t('tasks.ajanda')],
  ]],
  ['shopping', icons.house, t('nav.household'), [
    ['shopping', icons.cart, t('food.alisveris')],
    ['fridge', icons.refrigerator, t('ai.buzdolabi')],
    ['recipes', icons.book, t('home.tarifler')],
    ['meals', icons.utensils, t('nav.yemek_plani')],
  ]],
  ...desktopNavItems(),
];

const moreItems = (): MenuItem[] => [
  ['expenses', icons.wallet, t('home.harcamalar')],
  ['habits', icons.habit, t('nav.takip'), [
    ['habits', icons.habit, t('nav.aliskanliklar')],
    ['counters', icons.hourglass, t('nav.gun_sayaclari')],
    ['focus', icons.timer, t('nav.odak')],
  ]],
  ['tools', icons.grid, t('nav.tools')],
  // On the web and phone, Files lives under More; the desktop main window shows it in the bar.
  ...(!desktop ? [['files', icons.folder, t('nav.dosyalar')] as MenuItem] : []),
];

// The palette and split view can open individual tabs directly.
type NavItem = [...Destination, group?: string];
const navItems = (): NavItem[] =>
  [...primaryItems(), ...moreItems()].flatMap<NavItem>(([path, icon, label, tabs]) =>
    tabs ? tabs.map((tab): NavItem => [...tab, label]) : [[path, icon, label]]);
/** Whether a menu entry is, or holds, the screen at `path`. */
const holds = ([own, , , tabs]: MenuItem, path: string) => own === path || !!tabs?.some(([tab]) => tab === path);

/** The agenda is the calendar's list: the two share a tab. */
const tabOf = (path: string) => (path === 'agenda' ? 'calendar' : path);

/** #/notes/<id> opens that note over its list and #/notes/new a new one, which is how desktop widgets hand over. */
const noteScreen = (kind: 'note' | 'todo'): Route => (host, ctx) => {
  const [id] = ctx.args;
  if (id) {
    history.replaceState(history.state, '', `#/${kind === 'note' ? 'notes' : 'tasks'}`);
    const found = snapshot<SyncNote>('notes').find((n) => n.id === id);
    if (found || id === 'new') void openNoteEditor(found ?? null, kind);
  }
  return mountNotes(host, ctx.query, kind);
};
routes.notes = noteScreen('note');
routes.tasks = noteScreen('todo');
routes.settings = settingsRoute({ signOut: () => void leave(), languagePicker });

let stopFocusPill: (() => void) | null = null;
let stopMentions: (() => void) | null = null;
let trashPurged = false;

/** Invitations and unseen mentions, counted in the account menu; a dot on its button says there are some. */
function paintCounts() {
  const paint = (id: string, n: number) => {
    const count = document.getElementById(id);
    if (count) count.textContent = String(n);
    count?.classList.toggle('hidden', !n);
    return n;
  };
  const waiting = paint('inviteCount', pendingInvitations().length) + paint('mentionCount', myMentions().filter((m) => !m.seen).length);
  document.getElementById('menuBtn')?.classList.toggle('has-badge', waiting > 0);
}

function focusSearch() {
  const input = app.querySelector<HTMLInputElement>('#q');
  if (!input) return;
  if (!activePath) return void openPalette();
  input.closest('header')?.classList.add('searching');
  input.focus();
  input.select();
}

function renderShell() {
  if (desktop?.kind === 'widget') {
    cleanup?.();
    cleanup = mountDesktopWidget(app);
    return;
  }
  app.innerHTML = `
  <header class="top">
    <a class="brand" href="#/"><img src="/icon.png" alt="">Reminote</a>
    <nav class="nav" aria-label="${esc(t("main.ana_gezinme"))}">${primaryItems()
      .map(([path, icon, label]) => `<a href="#/${path}" data-path="${path}" class="nav-${path || 'home'}" title="${esc(label)}" aria-label="${esc(label)}">${icon}<span class="label">${esc(label)}</span></a>`)
      .join('')}<button type="button" class="nav-more" id="navMore" title="${esc(t('main.daha_fazla'))}" aria-label="${esc(t('main.daha_fazla'))}" aria-haspopup="dialog">${icons.grid}<span class="label">${esc(t('main.daha_fazla'))}</span></button></nav>
    <h1 class="top-title" id="topTitle"></h1>
    <button type="button" class="icon-btn search-toggle" id="searchToggle" aria-label="${esc(t("main.ara"))}">${icons.search}</button>
    <button type="button" class="top-search" id="homeSearch" aria-haspopup="dialog">${icons.search}<span>${esc(t('palette.komut_ya_da_kayit_ara'))}</span><kbd class="search-kbd" aria-hidden="true">/</kbd></button>
    <label class="top-search">${icons.search}<input type="search" id="q" aria-label="${esc(t("main.ara"))}" placeholder="${esc(t("main.ara_2"))}"><kbd class="search-kbd" aria-hidden="true">/</kbd></label>
    <span class="focus-slot" id="focusSlot"></span>
    <div class="menu">
      <button class="btn" id="menuBtn" aria-label="${esc(t("main.hesap_menusu"))}" aria-expanded="false">${icons.menu}</button>
      <div class="menu-list hidden" id="menu">
        <div class="who">${esc(user?.email ?? '')}</div>
        <a href="#/settings" class="menu-link">${t('settings.baslik')}</a>
        ${isAdmin() ? `<a href="#/admin" class="menu-link">${t("main.yonetim")}</a>` : ''}
        <a href="#/sharing" class="menu-link" id="sharingLink">${t("sharing.ortak_alanlar")}<span class="badge-count hidden" id="inviteCount"></span></a>
        <a href="#/mentions" class="menu-link" id="mentionsLink">${t('comments.bahsetmeler')}<span class="badge-count hidden" id="mentionCount"></span></a>
        <button id="showShortcuts">${t("shortcuts.kisayollar")} <kbd>?</kbd></button>
        <a href="#/trash" class="menu-link">${t('nav.cop_kutusu')}</a>
        <button id="logout">${t("main.cikis_yap")}</button>
      </div>
    </div>
  </header>
  <main id="view"></main>
  <button class="app-fab btn primary" id="create" aria-haspopup="dialog">${icons.plus}<span>${t("admin.ekle")}</span></button>`;
  app.querySelector('#create')!.addEventListener('click', () => openCreate(activePath));
  app.querySelector('#navMore')!.addEventListener('click', openMore);
  const search = app.querySelector<HTMLInputElement>('#q')!;
  const header = app.querySelector('header.top')!;
  app.querySelector('#searchToggle')!.addEventListener('click', focusSearch);
  app.querySelector('#homeSearch')!.addEventListener('click', focusSearch);
  search.addEventListener('blur', () => {
    if (!search.value) header.classList.remove('searching');
  });
  search.addEventListener('input', () => {
    query = search.value;
    refreshView?.();
  });
  const menu = app.querySelector('#menu')!;
  const menuButton = app.querySelector('#menuBtn')!;
  const setMenu = (open: boolean) => {
    menu.classList.toggle('hidden', !open);
    menuButton.setAttribute('aria-expanded', String(open));
  };
  menuButton.addEventListener('click', () => setMenu(menu.classList.contains('hidden')));
  app.onclick = (event) => {
    if (!(event.target as Element).closest('.menu')) setMenu(false);
  };
  app.onkeydown = (event) => {
    if (event.key === 'Escape' && !menu.classList.contains('hidden')) {
      setMenu(false);
      (menuButton as HTMLElement).focus();
    }
  };
  app.querySelector('#logout')!.addEventListener('click', () => void leave());
  stopFocusPill?.();
  stopFocusPill = mountFocusPill(app.querySelector<HTMLElement>('#focusSlot')!);
  if (!trashPurged) {
    trashPurged = true;
    // Once the shared spaces are open too.
    setTimeout(purgeOldTrash, 15_000);
  }
  shareAttachments();
  app.querySelector('#showShortcuts')!.addEventListener('click', () => {
    setMenu(false);
    showShortcuts();
  });
  if (!assistantWindow) installShortcuts(focusSearch);
  // In the desktop app only the main window reminds (the quick and Today windows would repeat it).
  if (!desktop || desktop.kind === 'main') {
    startReminders();
    void import('./occasions').then((m) => m.startOccasions());
    startRecurring();
    void import('./push').then((m) => m.startPush());
    startWidgets();
  }
  if (!assistantWindow) installCommands();
  if (isNative() || desktop?.kind === 'main') void import('./update').then((u) => u.watchForUpdates());
  app.querySelectorAll('.menu-link').forEach((link) => link.addEventListener('click', () => setMenu(false)));
  stopMentions?.();
  stopMentions = watch('comments', paintCounts);
  paintCounts();
  route();
  adSlot.known(serverAccount());
  void restorePlay();
  restoreSplit();
  startDesktopWindow();
  if (!pullReady) {
    pullReady = true;
    installPullToRefresh(() => refreshView?.());
  }
  shellReady = true;
  if (desktop?.kind === 'main') {
    void import('./file-tools').then(m => m.installFileWheel(() => shellReady));
  }
  if (pendingLink) runLink(pendingLink);
  pendingLink = null;
  if (isNative()) void import('./share').then((m) => m.startShares());
}

// Command palette, side-by-side view, the desktop app's small windows

let commandsReady = false;

function installCommands() {
  setCommands(() => {
    const go = (path: string) => () => { location.hash = `#/${path}`; };
    const items: PickItem[] = [
      ...navItems().map(([p, icon, label, group]) => ({ id: `go:${p}`, label, icon, group: group ?? t('palette.git'), run: go(p) })),
      { id: 'go:sharing', label: t('sharing.ortak_alanlar'), icon: icons.users, group: t('palette.git'), run: go('sharing') },
      { id: 'go:mentions', label: t('comments.bahsetmeler'), icon: icons.at, group: t('palette.git'), run: go('mentions') },
      { id: 'go:settings', label: t('settings.baslik'), icon: icons.settings, group: t('palette.git'), run: go('settings') },
      { id: 'new:note', label: t('shortcuts.yeni_not'), icon: icons.note, hint: 'N', group: t('admin.ekle'), run: () => void openNoteEditor(null, 'note') },
      { id: 'new:template', label: t('templates.sablondan_not'), icon: icons.layout, group: t('admin.ekle'), run: () => void import('./templates').then((m) => m.openTemplatePicker()) },
      { id: 'go:backup', label: t('trash.yedekleme'), icon: icons.save, group: t('palette.git'), run: () => void import('./backup').then((m) => m.openBackup()) },
      { id: 'new:todo', label: t('shortcuts.yeni_gorev'), icon: icons.todo, hint: 'T', group: t('admin.ekle'), run: () => void openNoteEditor(null, 'todo') },
      { id: 'new:ai', label: t('create.yapay_zekayla_ekle'), icon: icons.ai, hint: 'Y', group: t('admin.ekle'), run: () => capture() },
      { id: 'new:here', label: t('shortcuts.bu_sayfaya_ekle'), icon: icons.plus, hint: 'E', group: t('admin.ekle'), run: () => openCreate(activePath) },
      { id: 'new:occasion', label: t('occasions.ozel_gun_ekle'), icon: icons.calendar, group: t('admin.ekle'), run: () => void import('./occasions').then((m) => m.openOccasionEditor()) },
      ...(lockSet() ? [{ id: 'lock:now', label: t('lock.simdi_kilitle'), icon: icons.lock, group: t('palette.gorunum'), run: lockNow }] : [{ id: 'lock:set', label: t('lock.baslik'), icon: icons.lock, group: t('palette.gorunum'), run: openLockSettings }]),
      { id: 'go:ics', label: t('agenda.takvime_aktar'), icon: icons.download, group: t('tasks.ajanda'), run: () => void import('./agenda-export').then((m) => m.exportAgenda()) },
      { id: 'go:recurring', label: t('recurring.tekrarlayanlar'), icon: icons.repeat, group: t('home.harcamalar'), run: openRecurring },
      { id: 'import:google', label: t('occasions.googledan_aktar'), icon: icons.calendar, group: t('palette.git'), run: () => void import('./occasions').then((m) => m.openGoogleImport()) },
      { id: 'view:split', label: splitPath ? t('palette.yan_gorunumu_kapat') : t('palette.yan_yana_ac'), icon: icons.columns, hint: 'Ctrl \\', group: t('palette.gorunum'), run: () => toggleSplit() },
      ...navItems().filter(([p]) => !ALONE.includes(p)).map(([p, icon, label]) => ({ id: `side:${p}`, label, icon, group: t('palette.yanda_ac'), run: () => toggleSplit(p) })),
      { id: 'help:keys', label: t('shortcuts.kisayollar'), icon: icons.keyboard, hint: '?', group: t('palette.gorunum'), run: showShortcuts },
      ...(desktop ? [
        { id: 'desk:quick', label: t('palette.hizli_not_penceresi'), icon: icons.note, hint: 'Ctrl Alt N', group: 'Windows', run: () => void desktop!.quick() },
        { id: 'desk:today', label: t('palette.bugun_penceresi'), icon: icons.calendar, hint: 'Ctrl Alt T', group: 'Windows', run: () => void desktop!.today() },
        { id: 'desk:folder', label: t('files.klasor_ac'), icon: icons.folderPlus, group: t('files.dosyalar'), run: () => void desktop!.files.openFolder().then(() => { location.hash = '#/files'; refreshView?.(); route(); }) },
        { id: 'desk:file', label: t('files.dosyaya_git'), icon: icons.file, hint: 'Ctrl P', group: t('files.dosyalar'), run: () => { location.hash = '#/files'; void import('./files').then((m) => m.quickOpen()); } },
      ] : []),
    ];
    return items;
  });
  if (commandsReady) return;
  commandsReady = true;
  document.addEventListener('keydown', (e) => {
    const ctrl = e.ctrlKey || e.metaKey;
    if ((ctrl && e.shiftKey && e.key.toLowerCase() === 'p') || e.key === 'F1') {
      e.preventDefault();
      void openPalette();
    } else if (ctrl && e.key === '\\' && activePath !== 'files' && !document.querySelector('dialog[open]')) {
      e.preventDefault();
      toggleSplit();
    }
  });
}

// A second screen beside the first (wide windows only), e.g. notes on the left, agenda on the right.
let splitPath: string | null = null;
/** Screens that need the whole window. */
const ALONE = ['files', 'aimece'];
let splitStop: (() => void) | null = null;

function toggleSplit(path?: string) {
  if (path === undefined && splitPath !== null) return closeSplit();
  if (innerWidth < 1000) return toast(t('palette.pencere_yan_yana_icin_dar'));
  openSplit(path ?? (activePath === 'agenda' ? 'notes' : 'agenda'));
}

function openSplit(path: string) {
  closeSplit(false);
  splitPath = path;
  localStorage.setItem('remi.split', path);
  document.documentElement.classList.add('split');
  const aside = document.createElement('aside');
  aside.className = 'split-side';
  aside.id = 'splitSide';
  aside.innerHTML = `<div class="split-head"><select aria-label="${esc(t('palette.yanda_ac'))}">${navItems().filter(([p]) => !ALONE.includes(p))
    .map(([p, , label]) => `<option value="${p}" ${p === path ? 'selected' : ''}>${esc(label)}</option>`).join('')}</select>
    <span class="spacer"></span><button type="button" class="icon-btn" data-close-split aria-label="${esc(t('create.kapat'))}" title="${esc(t('palette.yan_gorunumu_kapat'))} (Ctrl+\\)">✕</button></div>
    <div class="split-view"></div>`;
  document.getElementById('view')!.after(aside);
  aside.querySelector('select')!.addEventListener('change', (e) => openSplit((e.target as HTMLSelectElement).value));
  aside.querySelector('[data-close-split]')!.addEventListener('click', () => closeSplit());
  const host = aside.querySelector<HTMLElement>('.split-view')!;
  const mount: Route = routes[path] ?? mountHome;
  splitStop = mount(host, { query: () => '', args: [] }).stop;
}

function closeSplit(forget = true) {
  splitStop?.();
  splitStop = null;
  document.getElementById('splitSide')?.remove();
  document.documentElement.classList.remove('split');
  if (forget) {
    splitPath = null;
    localStorage.removeItem('remi.split');
  }
}

function restoreSplit() {
  const saved = localStorage.getItem('remi.split');
  if (saved !== null && (!desktop || desktop.kind === 'main') && innerWidth >= 1000 && !document.getElementById('splitSide')) openSplit(saved);
}

let desktopReady = false;

/** The quick-add window opens the add menu and hides when it is done; Today shows the agenda. */
function startDesktopWindow() {
  if (!desktop || desktop.kind === 'main' || assistantWindow) return;
  if (desktop.kind === 'today') {
    if (!document.getElementById('miniBar')) {
      const bar = document.createElement('div');
      bar.className = 'mini-bar';
      bar.id = 'miniBar';
      bar.innerHTML = `<strong>${esc(t('tasks.ajanda'))}</strong><span class="spacer"></span>
        <button type="button" class="icon-btn" data-pin title="${esc(t('palette.ustte_tut'))}">${icons.pin}</button>
        <button type="button" class="icon-btn" data-open title="${esc(t('palette.reminoteu_ac'))}">${icons.external}</button>
        <button type="button" class="icon-btn" data-hide title="${esc(t('create.kapat'))}">✕</button>`;
      app.prepend(bar);
      const pin = bar.querySelector<HTMLElement>('[data-pin]')!;
      void desktop.pinned().then((on) => pin.classList.toggle('on', on));
      pin.addEventListener('click', () => { const on = !pin.classList.contains('on'); pin.classList.toggle('on', on); void desktop!.pin(on); });
      bar.querySelector('[data-open]')!.addEventListener('click', () => void desktop!.show('#/agenda'));
      bar.querySelector('[data-hide]')!.addEventListener('click', () => void desktop!.today(false));
    }
    if (location.hash !== '#/agenda') location.hash = '#/agenda';
    return;
  }
  // Quick add: the add menu right away; when every dialog is closed, the window goes away.
  const ask = () => {
    if (!document.querySelector('dialog[open]')) openQuickAdd();
  };
  ask();
  if (desktopReady) return;
  desktopReady = true;
  desktop.onQuick(ask);
  new MutationObserver(() => {
    // The next form may take a moment to load (the editor): only an empty window for a while means done.
    if (!document.querySelector('dialog[open]')) setTimeout(() => { if (!document.querySelector('dialog[open]')) void desktop!.hide(); }, 900);
  }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['open'], childList: true });
}

// Links from home-screen widgets and notifications

let shellReady = false;
let pendingLink: string | null = null;

/** reminote://open?to=#/agenda opens a screen; reminote://create/<note|todo|item|ai> opens a form. */
function runLink(url: string) {
  let link: URL;
  try {
    link = new URL(url);
  } catch {
    return;
  }
  if (link.protocol !== 'reminote:') return;
  if (link.host === 'open') {
    const to = link.searchParams.get('to') ?? '';
    if (to.startsWith('#/')) location.hash = to;
    return;
  }
  if (link.host !== 'create') return;
  document.querySelectorAll<HTMLDialogElement>('dialog[open]').forEach(requestClose);
  if (document.querySelector('dialog[open]')) return; // Unsaved text there, and it stays.
  const kind = link.pathname.replace(/^\//, '');
  if (kind === 'note' || kind === 'todo') void openNoteEditor(null, kind);
  else if (kind === 'item') {
    location.hash = '#/shopping';
    openShoppingEditor();
  } else if (kind === 'ai') capture();
}

onAppLink((url) => {
  if (shellReady && document.getElementById('view')) runLink(url);
  else pendingLink = url;
});

let pullReady = false;

function route() {
  const old = document.getElementById('view');
  if (!old) return;
  // An assistant's window shows nothing else: other screens open in the main window.
  if (assistantWindow && location.hash !== '#/' + assistantWindow) {
    if (location.hash.length > 2) void desktop!.show(location.hash);
    history.replaceState(null, '', '#/' + assistantWindow);
    if (old.childElementCount) return;
  }
  leaveView();
  // A fresh element per screen: listeners a screen adds to its host must not pile up
  // across visits (each would open its own dialog).
  const view = old.cloneNode(false) as HTMLElement;
  old.replaceWith(view);
  cleanup?.();
  cleanup = refreshView = null;
  // The dashboard and the summary are widgets of the home screen now; older links still lead there.
  if (/^#\/(board|summary)\b/.test(location.hash)) history.replaceState(history.state, '', '#/');
  const [path, ...rest] = location.hash.replace(/^#\/?/, '').split('/');
  activePath = path;
  document.documentElement.dataset.route = path || 'home';
  const primary = primaryItems().find((item) => holds(item, path));
  const titled = primary ?? moreItems().find((item) => holds(item, path));
  const tabs = titled?.[3];
  const title = document.getElementById('topTitle');
  if (title) title.textContent = titled ? titled[2] : path === 'sharing' ? t('sharing.ortak_alanlar') : path === 'mentions' ? t('comments.bahsetmeler') : path === 'admin' ? t('main.yonetim') : path === 'settings' ? t('settings.baslik') : 'Reminote';
  document.querySelector('header.top')?.classList.remove('searching');
  document.getElementById('navMore')?.classList.toggle('on', !primary && !!titled);
  document.querySelectorAll<HTMLAnchorElement>('.nav a').forEach((a) => {
    const active = a.dataset.path === primary?.[0];
    a.classList.toggle('on', active);
    if (active) a.setAttribute('aria-current', 'page');
    else a.removeAttribute('aria-current');
  });
  const search = document.querySelector<HTMLInputElement>('#q');
  if (search) {
    query = '';
    search.value = '';
  }
  const mount: Route = routes[path] ?? mountHome;
  // Keep the section navigation outside screens that redraw their entire host.
  let content = view;
  if (titled && tabs && desktop?.kind !== 'today') {
    const heading = esc(titled[2]);
    view.innerHTML = `<h1 class="page-title">${heading}</h1>
      <nav class="section-nav" aria-label="${heading}">${tabs.filter(([p]) => tabOf(p) === p)
        .map(([p, icon, label]) => `<a href="#/${p}" ${p === tabOf(path) ? 'aria-current="page"' : ''}>${icon}${esc(label)}</a>`).join('')}</nav>`;
    content = document.createElement('section');
    view.append(content);
  }
  const mounted = mount(content, { query: () => query, args: rest });
  cleanup = mounted.stop;
  refreshView = mounted.refresh ?? null;
  if (search) {
    search.placeholder = mounted.searchPlaceholder ?? t("main.ara_2");
    search.setAttribute('aria-label', search.placeholder.replace(/…$/, ''));
  }
  const top = enterView(view);
  // The screen may fill in a moment later (records arrive): scroll once it has.
  requestAnimationFrame(() => window.scrollTo(0, top));
}

window.addEventListener('hashchange', route);

/** What does not fit the navigation bar. Spaces, the trash and the admin page are in the account menu. */
function openMore() {
  const dlg = dialog(`<div class="sheet more-sheet">
    <div class="sheet-grip" aria-hidden="true"></div>
    <h2>${esc(t('main.daha_fazla'))}</h2>
    <div class="more-grid">${moreItems().map((item) => `<a href="#/${item[0]}" class="more-link ${holds(item, activePath) ? 'on' : ''}">${item[1]}<span>${esc(item[2])}</span></a>`).join('')}</div>
  </div>`, 'sheet-dialog');
  dlg.addEventListener('click', (e) => {
    if ((e.target as Element).closest('a')) dlg.close();
  });
  // Leaving the screen another way (back button, a shortcut) closes it too.
  window.addEventListener('hashchange', () => dlg.close(), { once: true });
}

await Promise.all([initializeLocale(), loadCore()]);
startLock(leave);
void installNativeShell();
startFreshness();
startOffline();

// Invitations to shared spaces: a count in the menu and a note when a new one arrives.
const seenInvites = new Set<string>();
onSpaces(() => {
  const invites = pendingInvitations();
  paintCounts();
  for (const s of invites) {
    if (seenInvites.has(s.id)) continue;
    seenInvites.add(s.id);
    toast(t("sharing.yeni_davet", { p0: s.name }));
  }
});

onUser(async (u) => {
  adSlot.account(u?.uid ?? null);
  cleanup?.();
  cleanup = null;
  shellReady = false;
  stopSpaces();
  stopReminders();
  void import('./occasions').then((m) => m.stopOccasions());
  stopRecurring();
  stopWidgets();
  seenInvites.clear();
  stopAllFeeds();
  document.querySelectorAll('dialog[open]').forEach((dlg) => (dlg as HTMLDialogElement).close());
  clearAttachmentCache();
  user = u;
  // Keep the bundled AImece signed in as the same Reminote account (or signed out with it).
  void pushAimeceSession();
  if (!u) {
    forgetLock();
    renderSignIn();
    return;
  }
  renderMessage(t("main.aciliyor"), t("main.sifreli_kayitlariniz_hazirlaniyor"));
  try {
    await ensureMigrated(u, (p) => {
      if (user?.uid === u.uid) renderMessage(t("main.veriler_tasiniyor", { p0: String(p) }), t("main.tasima_bir_kez"));
    });
  } catch (e) {
    if (user?.uid !== u.uid) return;
    const moving = e instanceof Error && e.message === 'migration failed';
    renderMessage(
      t("main.baglanti_kurulamadi"),
      moving ? t("main.tasima_tamamlanamadi") : t("main.hesabiniza_ulasilamadi_baglantinizi_kontrol_edip_say"),
      true,
    );
    return;
  }
  if (user?.uid !== u.uid) return;
  try {
    const state = await openEncryption(u);
    if (user?.uid !== u.uid) return;
    if (state === 'unlocked') {
      renderShell();
      startSpaces(u).catch((e) => console.warn('Shared spaces unavailable', e));
    }
    else renderKeyEntry();
  } catch {
    renderMessage(t("main.baglanti_kurulamadi"), t("main.hesabiniza_ulasilamadi_baglantinizi_kontrol_edip_say"), true);
  }
});
