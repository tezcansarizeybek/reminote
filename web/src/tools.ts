import './tools.css';
import { desktop } from './desktop';
import { icons } from './icons';
import { locale, t } from './i18n';
import { openNoteEditor, noteTitle } from './notes';
import { routes } from './routes';
import { esc } from './ui';
import { snapshot, watch, type NoteDoc } from './sync';
import { atHome, type Recipe } from './recipes';
import type { FridgeItem } from './fridge';
import { editCard, type Plan } from './planning';
import { mountAssistant, mountMeeting } from './assistants';

const tools = [
  ...(desktop?.kind === 'main' ? [['convert', icons.image, 'Dosya araçları', 'File tools']] : []),
  ['assistant', icons.ai, 'Kişisel asistan', 'Personal assistant'],
  ['meeting', icons.mic, 'Toplantı asistanı', 'Meeting assistant'],
  ...(desktop?.openAimece ? [['aimece', icons.command, 'AImece', 'AImece']] : []),
  ['kitchen', icons.utensils, 'Akıllı mutfak', 'Smart kitchen'],
  ['projects', icons.kanban, 'Proje merkezi', 'Project hub'],
  ['flows', icons.play, 'Otomasyonlar', 'Automations'],
  ['dev', icons.code, 'Geliştirici araçları', 'Developer tools'],
  ['screen', icons.scissors, 'Ekran alıntısı', 'Screen snip'],
  ['clips', icons.clipboard, 'Askı', 'Shelf'],
  ['system', icons.chart, 'Sistem monitörü', 'System monitor'],
];

const saveNote = (title: string, content: string) => openNoteEditor(null, 'note', { title, content });
const download = (blob: Blob, name: string) => {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
};

routes.tools = (host, { args }) => {
  const tr = locale() === 'tr';
  const L = (a: string, b: string) => (tr ? a : b);
  const [id, icon, turkish, english] = tools.find(([key]) => key === args[0]) ?? tools[0];
  const title = L(turkish, english);
  const controller = new AbortController();
  const { signal } = controller;
  const cleanup: (() => void)[] = [() => controller.abort()];
  const get = <T extends HTMLElement = HTMLElement>(selector: string) => host.querySelector<T>(selector)!;
  const input = (key: string) => get<HTMLInputElement>('[name=' + key + ']');
  const btn = (action: string, label: string, primary = false) =>
    `<button type="button" class="btn ${primary ? 'primary' : ''}" data-action="${action}">${esc(label)}</button>`;
  const bind = (action: string, fn: () => unknown) => {
    const button = get<HTMLButtonElement>('[data-action=' + action + ']');
    button.onclick = async () => {
      button.disabled = true;
      status.textContent = '';
      try {
        await fn();
      } catch (e) {
        if (!signal.aborted) status.textContent = (e as Error).message;
      } finally {
        button.disabled = false;
      }
    };
  };
  host.innerHTML = `<div class="toolbox"><nav aria-label="${esc(t('nav.tools'))}">${tools
    .map(
      ([key, svg, a, b]) =>
        `<a href="#/tools/${key}" ${id === key ? 'aria-current="page"' : ''}>${svg}${esc(L(a, b))}</a>`,
    )
    .join('')}</nav>
    <section><h2>${icon}${esc(title)}</h2><div class="tool-body"></div><p role="status"></p></section></div>`;
  const nav = get('.toolbox nav');
  const active = get('.toolbox nav [aria-current]');
  if (nav.scrollWidth > nav.clientWidth)
    nav.scrollLeft += active.getBoundingClientRect().left - nav.getBoundingClientRect().left - 10;
  const body = get('.tool-body'),
    status = get('[role=status]');
  const output = `<textarea name="result" rows="6" aria-label="${L('Sonuç', 'Result')}"></textarea>
    <div>${btn('copy', L('Kopyala', 'Copy'))} ${btn('save', t('shortcuts.yeni_not'))}</div>`;
  const bindOutput = () => {
    bind('copy', () => navigator.clipboard.writeText(input('result').value));
    bind('save', () => saveNote(title, input('result').value));
  };
  const desktopOnly = L(
    'Bu araç güncel masaüstü uygulamasında kullanılabilir.',
    'Use the current desktop build for this tool.',
  );

  const howTo = (key: 'assistant' | 'meeting' | 'shelf' | 'snip' | null, steps: string[], label: string, open: () => unknown) => {
    body.innerHTML = `${key ? '<p><kbd></kbd></p>' : ''}<ol>${steps.map((s) => `<li>${esc(s)}</li>`).join('')}</ol><div>${btn('open', label, true)}</div>`;
    if (key) void desktop!.keys().then((keys) => { if (!signal.aborted) get('kbd').textContent = (keys[key] ?? '').replaceAll('Control', 'Ctrl').replaceAll('+', ' + '); });
    bind('open', open);
  };

  if (id === 'convert' && desktop) {
    void import('./file-tools').then(({ mountConverter }) => {
      if (!signal.aborted) mountConverter(body);
    });
  } else if (id === 'assistant' || id === 'meeting') {
    if (desktop?.openAssistant) {
      // Each has a window of its own; this page only shows how it works.
      howTo(id, id === 'assistant'
        ? [L('Hangi programda olursan ol kısayola bas, asistan kendi penceresinde açılır. Reminote’un ana penceresi kapalı olabilir.', 'Press the keys in any program and the assistant opens in its own window. The main window can stay closed.'),
          L('Sorunu yaz, bir notunu seç ya da panodaki metni ekle, sonra Özetle’ye bas.', 'Ask a question, choose a note or add the text on the clipboard, then press Summarize.'),
          L('Bugünüm, görevlerini, planlarını ve alışveriş listeni kayıtlarından getirir.', 'My day brings today’s tasks, plans and shopping from your records.'),
          L('Yanıtı kopyala ya da nota çevir. Model bu bilgisayarda çalışır, ilk kullanımda yaklaşık 570 MB indirilir ve yanılabilir.', 'Copy an answer or make it a note. The model runs on this computer, downloads about 570 MB the first time and can be wrong.')]
        : [L('Toplantı başlarken kısayola bas ve Kaydı başlat’ı seç. Katılanlara önceden haber ver.', 'Press the keys when the meeting begins and choose Start. Tell the others first.'),
          ...(desktop.platform === 'win32' ? [L('Çevrim içi toplantıda karşı tarafın sesini almak için kutuyu işaretle, ekranı ve sistem sesini paylaş.', 'For an online meeting tick the box, then share the screen with system audio to include the other side.')] : []),
          L('Konuşma bu bilgisayarda, duraksamalarda yazıya dökülür. Ses saklanmaz. İlk kullanımda 80–410 MB indirilir.', 'Speech becomes text on this computer, at pauses. The sound is not kept. The first use downloads 80–410 MB.'),
          L('Bitince karar ve görev cümlelerini bul. Dökümle birlikte nota kaydet, görevleri listene ekle.', 'At the end find the sentences with decisions and tasks. Save them with the transcript as a note and add the tasks to your list.')],
        L('Pencereyi aç', 'Open the window'), () => desktop!.openAssistant!(id));
    } else cleanup.push((id === 'assistant' ? mountAssistant : mountMeeting)(body).stop);
  } else if (id === 'aimece') {
    howTo(null, [
      L('Claude, Codex, Antigravity, OpenCode ve Ollama tek pencerede çalışır. Birinin kotası dolunca konuşma sıradakiyle sürer.', 'Claude, Codex, Antigravity, OpenCode and Ollama work in one window. When one runs out of quota, the next carries the conversation on.'),
      L('Bir proje klasörü seç ve işi Sohbet’e yaz. Büyük işlerde Ofis’teki ekip işi bölüşür.', 'Choose a project folder and describe the work in the chat. For larger work the team in the Office shares it out.'),
      L('Yazdıkların ve işin gerektirdiği dosyalar seçtiğin sağlayıcıya gider. Reminote kayıtların AImece’ye verilmez.', 'What you write and the files the work needs go to the provider you choose. AImece does not get your Reminote records.'),
      L('Kendi hesabı ve ayarları vardır. Reminote kapansa da açık kalır.', 'It has its own account and settings, and stays open when Reminote quits.'),
    ], L('AImece’yi aç', 'Open AImece'), () => desktop!.openAimece!());
  } else if (id === 'dev') {
    const ops: Record<string, (s: string) => string> = {
      JSON: (s) => JSON.stringify(JSON.parse(s), null, 2),
      'JSON min': (s) => JSON.stringify(JSON.parse(s)),
      'Base64 ↑': (s) => btoa(Array.from(new TextEncoder().encode(s), (b) => String.fromCharCode(b)).join('')),
      'Base64 ↓': (s) => new TextDecoder().decode(Uint8Array.from(atob(s), (c) => c.charCodeAt(0))),
      'URL ↑': encodeURIComponent,
      'URL ↓': decodeURIComponent,
    };
    body.innerHTML = `<textarea name="raw" rows="7" maxlength="200000" placeholder="JSON · Base64 · URL"></textarea><div>${Object.keys(
      ops,
    )
      .map((label, i) => btn('op' + i, label))
      .join(' ')}</div>${output}`;
    Object.values(ops).forEach((op, i) =>
      bind('op' + i, () => {
        input('result').value = op(input('raw').value);
      }),
    );
    bindOutput();
  } else if (id === 'kitchen') {
    const render = () => {
      const now = Date.now();
      const stock = snapshot<FridgeItem>('fridge').filter(
        (f) => f.quantity > 0 && (!f.expires_at || Date.parse(f.expires_at) >= now),
      );
      const soon = stock.filter((f) => f.expires_at && Date.parse(f.expires_at) <= now + 3 * 86400000);
      const rows = snapshot<Recipe>('recipes')
        .filter((r) => r.ingredients?.length)
        .map((r) => ({
          r,
          missing: r.ingredients.filter((i) => !atHome(i, stock)).length,
          urgent: soon.filter((f) => r.ingredients.some((i) => !atHome(i, []) && atHome(i, [f]))).length,
        }))
        .sort((a, b) => a.missing - b.missing || b.urgent - a.urgent);
      body.innerHTML = `<a href="#/fridge">${L('3 gün içinde tüket', 'Use within 3 days')} · ${esc(soon.map((f) => f.name).join(', ') || '—')}</a>
        <p>${L('Kayıtlı tariflerin eksik malzeme sayısına göre sıralandı. Miktarları ayrıca kontrol et.', 'Saved recipes ranked by missing ingredients. Check quantities separately.')}</p>
        ${rows.map(({ r, missing, urgent }) => `<a class="tool-row" href="#/recipes/${encodeURIComponent(r.id)}"><b>${esc(r.title)}</b><small>${missing} ${L('eksik', 'missing')} · ${urgent} ${L('öncelikli', 'expiring')}</small></a>`).join('')}
        <a href="#/recipes">${esc(t('recipes.web_de_tarif_ara'))} →</a>`;
    };
    render();
    cleanup.push(watch('fridge', render), watch('recipes', render));
  } else if (id === 'projects') {
    const render = (plans: Plan[]) => {
      const boards = plans.filter((p) => p.type === 'board');
      const cards = plans.filter((p) => p.type === 'card');
      body.innerHTML =
        boards
          .map((b) => {
            const all = cards.filter((c) => c.board_id === b.id);
            const open = all
              .filter((c) => !c.done)
              .sort((a, b) => (a.due_at || 'z').localeCompare(b.due_at || 'z'));
            return `<article><a class="tool-row" href="#/planning/${encodeURIComponent(b.id)}"><b>${esc(b.title)}</b><span>${all.length - open.length} / ${all.length}</span></a>
          <progress max="${all.length || 1}" value="${all.length - open.length}"></progress>
          ${open
            .slice(0, 5)
            .map(
              (c) =>
                `<button class="tool-row" data-card="${esc(c.id)}">${esc(c.title)} <small>${c.due_at ? esc(new Date(c.due_at).toLocaleDateString(locale())) : ''}</small></button>`,
            )
            .join('')}</article>`;
          })
          .join('') + `<a href="#/planning">${esc(t('shortcuts.planlama'))} →</a>`;
      body.querySelectorAll<HTMLButtonElement>('[data-card]').forEach((b) => {
        b.onclick = () => {
          const item = cards.find((c) => c.id === b.dataset.card);
          if (item) void editCard(item);
        };
      });
    };
    render(snapshot<Plan>('plans'));
    cleanup.push(watch<Plan>('plans', render));
  } else if (id === 'flows') {
    body.innerHTML = `<p>${L('Tek tıkla kayıtlarından bir not taslağı hazırla veya satırları alışveriş listene ekle.', 'Build a note draft from records, or add lines to your shopping list.')}</p>
      <div>${btn('day', L('Günlük plan', 'Daily plan'), true)} ${btn('report', L('Proje raporu', 'Project report'))}</div>
      <textarea rows="5" name="items" placeholder="${L('Her satıra bir ürün', 'One item per line')}"></textarea>
      <div>${btn('shop', L('Alışverişe aktar', 'Send to shopping'))}</div>`;
    bind('day', () => {
      const end = new Date();
      end.setHours(23, 59, 59, 999);
      const tasks = snapshot<NoteDoc>('notes')
        .filter((n) => n.kind === 'todo' && !n.is_done && n.due_at && new Date(n.due_at) <= end)
        .map(noteTitle);
      const cards = snapshot<Plan>('plans')
        .filter((c) => c.type === 'card' && !c.done && c.due_at && new Date(c.due_at) <= end)
        .map((c) => c.title);
      const lines = [...tasks, ...cards].map((line) => '- [ ] ' + line);
      if (!lines.length) {
        status.textContent = t('tasks.ajanda_bos');
        return;
      }
      return saveNote(end.toLocaleDateString(locale()), lines.join('\n'));
    });
    bind('report', () => {
      const plans = snapshot<Plan>('plans');
      const report = plans
        .filter((b) => b.type === 'board')
        .map(
          (b) =>
            '## ' +
            b.title +
            '\n' +
            plans
              .filter((c) => c.type === 'card' && c.board_id === b.id)
              .map((c) => '- [' + (c.done ? 'x' : ' ') + '] ' + c.title)
              .join('\n'),
        )
        .join('\n\n');
      if (report) return saveNote(L('Proje raporu', 'Project report'), report);
      status.textContent = t('home.liste_bos');
    });
    bind('shop', async () => {
      const items = [
        ...new Set(
          input('items')
            .value.split(/\r?\n/)
            .map((x) => x.trim())
            .filter(Boolean),
        ),
      ];
      if (!items.length || items.length > 50) throw Error(L('1–50 ürün gir.', 'Enter 1–50 items.'));
      if (
        !confirm(
          L('Varsayılan alışveriş listesine eklensin mi?', 'Add to default shopping list?') +
            ' (' +
            items.length +
            ')',
        )
      )
        return;
      const { addToShopping } = await import('./shopping');
      while (items.length && !signal.aborted) {
        await addToShopping({ name: items[0], quantity: null, unit: null });
        items.shift();
        input('items').value = items.join('\n');
      }
      status.textContent = '✓';
    });
  } else if (desktop?.openShelf && args[0] && (id === 'screen' || id === 'clips')) {
    // Both have windows of their own; this page only shows how they work.
    const cut = id === 'screen', steps = cut
      ? [L('Hangi programda olursan ol kısayola bas. İmlecin bulunduğu ekran donar.', 'Press the keys in any program. The screen under the pointer freezes.'),
        L('Fareyle bir alan çiz ya da tüm ekran için Enter’a bas.', 'Draw an area, or press Enter for the whole screen.'),
        L('Kopyala, Kaydet veya Metni oku’yu seç. Kopyaladığın alıntı Askı’ya da eklenir, kaydettiğin Resimler klasörüne gider.', 'Choose Copy, Save or Read text. A copied snip goes on the shelf too, a saved one into your Pictures folder.'),
        L('Metin bu bilgisayarda okunur. Dil dosyası ilk kullanımda indirilir.', 'Text is read on this computer. The language file is downloaded the first time.')]
      : [L('Kısayola bas, Askı imlecin yanında açılır. İlk açılışta kopyalananları izlemesine izin ver.', 'Press the keys and the shelf opens by the pointer. The first time, let it follow what you copy.'),
        L('Kopyaladığın son 10 metin ve görsel burada durur. Birine tıkla ya da 1–9 ve 0 tuşuna bas, panoya döner.', 'The last 10 texts and pictures you copied stay there. Click one, or press 1–9 or 0, to copy it again.'),
        L('Görsellerdeki metni okutabilir, bir metni nota çevirebilirsin.', 'Read the text in a picture, or turn a text into a note.'),
        L('Öğeler yalnızca bellekte durur ve Reminote kapanınca silinir. Elle kopyaladığın parolalar da görünür.', 'Items stay in memory only and are gone when Reminote quits. Passwords you copy by hand show up too.')];
    howTo(cut ? 'snip' : 'shelf', steps, cut ? L('Ekran alıntısı al', 'Snip the screen') : L('Askı’yı aç', 'Open the shelf'), () => (cut ? desktop!.startSnip!() : desktop!.openShelf!()));
  } else if (id === 'screen') {
    body.innerHTML = `<p>${L('Ekran görüntüsü al veya bir resim yapıştır. Metin cihazında okunur.', 'Capture or paste a screenshot. Text recognition runs on your device.')}</p>
      <div>${btn('capture', L('Ekranı yakala', 'Capture screen'), true)} <input type="file" accept="image/*" name="image"></div>
      <img alt="" hidden><div>${btn('ocr', L('Metni oku', 'Read text'))} ${btn('download', L('İndir', 'Download'))}</div>${output}`;
    bindOutput();
    let file: File | undefined,
      url = '';
    const show = (f?: File) => {
      if (!f?.type.startsWith('image/') || signal.aborted) return;
      file = f;
      URL.revokeObjectURL(url);
      const image = get<HTMLImageElement>('img');
      image.src = url = URL.createObjectURL(f);
      image.hidden = false;
      input('result').value = '';
    };
    cleanup.push(() => URL.revokeObjectURL(url));
    document.addEventListener('paste', (e) => show(e.clipboardData?.files[0]), { signal });
    input('image').onchange = () => show(input('image').files?.[0]);
    bind('capture', async () => {
      const stream = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: false });
      try {
        const v = document.createElement('video');
        v.srcObject = stream;
        await v.play();
        const canvas = document.createElement('canvas');
        canvas.width = v.videoWidth;
        canvas.height = v.videoHeight;
        canvas.getContext('2d')!.drawImage(v, 0, 0);
        canvas.toBlob((blob) => {
          if (blob) show(new File([blob], 'screen.png', { type: 'image/png' }));
        });
      } finally {
        stream.getTracks().forEach((track) => track.stop());
      }
    });
    bind('download', () => {
      if (file) download(file, file.name);
    });
    bind('ocr', async () => {
      const selected = file;
      if (!selected) throw Error(L('Önce bir görsel seç.', 'Select an image first.'));
      const { documentText } = await import('./document-text');
      const text = await documentText(selected, (s) => (status.textContent = s), signal);
      if (!signal.aborted && selected === file) input('result').value = text;
      status.textContent = '';
    });
  } else if (id === 'system' && desktop?.stats && args[0]) {
    const gb = (n: number) => (n / 1073741824).toFixed(1);
    const update = async () => {
      if (signal.aborted || document.hidden) return;
      try {
        const s = await desktop!.stats!();
        if (signal.aborted) return;
        body.innerHTML = [
          ['CPU', s.cpu, 100],
          ['RAM', s.total - s.available, s.total],
          [L('Disk', 'Disk'), s.disk - s.diskFree, s.disk],
        ]
          .map(
            ([name, used, total]) =>
              `<div class="tool-meter"><div class="tool-row"><b>${name}</b>${name === 'CPU' ? used + '%' : gb(+used) + ' / ' + gb(+total) + ' GiB'}</div><progress max="${total}" value="${used}"></progress></div>`,
          )
          .join('');
      } catch {
        status.textContent = desktopOnly;
      }
    };
    void update();
    const timer = setInterval(update, 2500);
    cleanup.push(() => clearInterval(timer));
  } else body.textContent = desktopOnly;
  return { stop: () => cleanup.forEach((fn) => fn()) };
};
