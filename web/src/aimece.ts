// AImece in the main window. On Windows its own window (rust/desktop/src/aimece.rs) lies over the room this
// screen keeps for it; that window covers everything the page draws there, so it steps aside for dialogs
// and menus. On other systems the screen opens it next to Reminote.
import './aimece.css';
import { desktop } from './desktop';
import { icons } from './icons';
import { locale } from './i18n';
import { routes } from './routes';
import { esc } from './ui';
import { pushAimeceSession } from './aimece-session';

const OVER = 'dialog[open], .menu-list:not(.hidden), .record-menu, [popover]:popover-open';

/** What is left between the header, the second screen and, on narrow windows, the bar at the bottom. */
function room(): [number, number, number, number] {
  const box = (selector: string) => document.querySelector(selector)?.getBoundingClientRect();
  const bar = document.querySelector('nav.nav');
  const top = box('header.top')?.bottom ?? 0;
  const right = box('#splitSide')?.left ?? document.documentElement.clientWidth;
  const bottom = bar && getComputedStyle(bar).position === 'fixed' ? bar.getBoundingClientRect().top : innerHeight;
  const [x, y, x2, y2] = [0, top, right, bottom].map((n) => Math.round(n * devicePixelRatio));
  return [x, y, Math.max(x2 - x, 1), Math.max(y2 - y, 1)];
}

routes.aimece = (host) => {
  const L = (a: string, b: string) => (locale() === 'tr' ? a : b);
  host.innerHTML = `<div class="aimece">${icons.command}<h2>AImece</h2><p role="status"></p><button type="button" class="btn primary" hidden></button></div>`;
  const status = host.querySelector('p')!, button = host.querySelector('button')!;
  const say = (text: string, label = '') => {
    if (status.textContent !== text) status.textContent = text;
    button.hidden = !label;
    button.textContent = label;
  };
  if (!desktop?.aimece) {
    say(desktop?.openAimece
      ? L('Bu sistemde kendi penceresinde açılır.', 'On this system it opens in its own window.')
      : L('AImece masaüstü uygulamasında kullanılabilir.', 'AImece is available in the desktop app.'),
    desktop?.openAimece ? L('AImece’yi aç', 'Open AImece') : '');
    button.onclick = () => void pushAimeceSession().then(() => desktop!.openAimece!()).catch((e: Error) => { status.innerHTML = esc(e.message); });
    return { stop: () => {} };
  }
  const place = desktop.aimece;
  let stopped = false, timer = 0, sent = '', open = false;
  /** Calls run one after the other, so that the last wish is the one that stays. */
  let line = Promise.resolve();
  const tell = (start = false) => {
    line = line.then(async () => {
      if (stopped) return;
      clearTimeout(timer);
      const rect = document.querySelector(OVER) ? null : room();
      sent = JSON.stringify(rect);
      try {
        // Make sure the sidecar finds a current account file when it is first spawned.
        if (start) await pushAimeceSession();
        const now = await place(rect, start);
        open = now.state === 'open';
        // The lock counts the time without input, and does not see what is typed in there.
        if (now.used) window.dispatchEvent(new Event('pointerdown'));
        if (now.state === 'starting') say(L('Açılıyor…', 'Opening…'));
        else if (now.state === 'busy') say(L('AImece ayrı bir pencerede açık. Onu kapatıp yeniden dene.', 'AImece is open in a window of its own. Close that one and try again.'), L('Yeniden dene', 'Try again'));
        else if (now.state === 'closed') say(L('AImece kapandı.', 'AImece has closed.'), L('Yeniden aç', 'Open again'));
        else say('');
        if (!stopped) timer = window.setTimeout(tell, now.state === 'starting' ? 150 : 3000);
      } catch (e) {
        say((e as Error).message, L('Yeniden dene', 'Try again'));
      }
    });
  };
  const look = () => {
    if (open && JSON.stringify(document.querySelector(OVER) ? null : room()) !== sent) tell();
  };
  button.onclick = () => tell(true);
  const changes = new MutationObserver(look);
  changes.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'open'] });
  const hide = () => void place(null);
  window.addEventListener('resize', look);
  window.addEventListener('pagehide', hide);
  tell(true);
  return {
    stop: () => {
      stopped = true;
      clearTimeout(timer);
      changes.disconnect();
      window.removeEventListener('resize', look);
      window.removeEventListener('pagehide', hide);
      void line.then(hide);
    },
  };
};
