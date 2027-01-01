import './tools.css';
import { desktop, type NativeWindow } from './desktop';
import { icons } from './icons';
import { locale, t } from './i18n';
import { openNoteEditor, noteTitle } from './notes';
import { routes } from './routes';
import { ask, esc } from './ui';
import { isTask } from './folders';
import { snapshot, watch, type NoteDoc } from './sync';
import { atHome, type Recipe } from './recipes';
import type { FridgeItem } from './fridge';
import { type Plan } from './planning';
import { mountAssistant, mountMeeting } from './assistants';

const tools = [
  ...(desktop?.kind === 'main' ? [['convert', icons.image, 'Dosya araçları', 'File tools']] : []),
  ['assistant', icons.ai, 'Kişisel asistan', 'Personal assistant'],
  ['meeting', icons.mic, 'Toplantı asistanı', 'Meeting assistant'],
  ['kitchen', icons.utensils, 'Akıllı mutfak', 'Smart kitchen'],
  ['flows', icons.play, 'Otomasyonlar', 'Automations'],
  ['dev', icons.code, 'Geliştirici araçları', 'Developer tools'],
  ['screen', icons.scissors, 'Ekran alıntısı', 'Screen snip'],
  ['clips', icons.clipboard, 'Askı', 'Shelf'],
  ...(desktop?.openNative ? [
    ['launcher', icons.search, 'Ara ve çalıştır', 'Search and run'],
    ['color', icons.palette, 'Renk seçici', 'Colour picker'],
    ['record', icons.monitor, 'Ekran kaydı', 'Screen recorder'],
    ['player', icons.play, 'Oynatıcı', 'Player'],
    ['cut', icons.film, 'Video düzenleyici', 'Video editor'],
    ['picture', icons.image, 'Görsel düzenleyici', 'Picture editor'],
    ['aquarium', icons.fish, 'Akvaryum', 'Aquarium'],
    ['baby', icons.baby, 'Sanal bebek', 'Virtual baby'],
  ] : []),
];

const nativeWindows: NativeWindow[] = ['aquarium', 'baby', 'color', 'cut', 'launcher', 'picture', 'player', 'record'];
const isNativeWindow = (id: string): id is NativeWindow => (nativeWindows as string[]).includes(id);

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

  const howTo = (key: 'assistant' | 'meeting' | 'shelf' | 'snip' | 'launcher' | 'color' | 'record' | null, steps: string[], label: string, open: () => unknown) => {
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
  } else if (desktop?.openNative && isNativeWindow(id)) {
    const open = () => desktop!.openNative!(id);
    const label = L('Pencereyi aç', 'Open the window');
    if (id === 'launcher') howTo(id, [
      L('Hangi programda olursan ol kısayola bas ve yaz: uygulama, dosya, klasör ya da Reminote ekranı.', 'Press the keys in any program and type: a program, file, folder or a screen of Reminote.'),
      L('Enter açar, Ctrl+Enter dosyayı klasöründe gösterir. 200*18% gibi bir işlem yazarsan sonucu çıkar.', 'Enter opens it, Ctrl+Enter shows a file in its folder. A sum such as 200*18% gives its result.'),
      L('Masaüstü, Belgeler, İndirilenler, Resimler, Videolar ve Müzik klasörlerindeki adlar aranır. Liste bu bilgisayarda kalır.', 'It looks through the names in Desktop, Documents, Downloads, Pictures, Videos and Music. The list stays on this computer.')], label, open);
    else if (id === 'color') howTo(id, [
      L('Alandan bir renk seç ya da kodunu yaz.', 'Choose a colour in the field or type its code.'),
      L('Ekrandan seç ile büyütecin altındaki pikselin rengi alınır ve kopyalanır.', 'Pick from screen takes and copies the colour of the pixel under the magnifier.')], label, open);
    else if (id === 'record') howTo(id, [
      L('Kısayol pencereyi açar; pencere açıkken kaydı başlatır ve bitirir.', 'The keys open the window; while it is open they start and stop the recording.'),
      L('Tüm ekranı seç ya da önizlemede bir bölge çiz. Mikrofonu, bilgisayarın sesini ve kamerayı ekleyebilirsin.', 'Record the whole screen or draw an area in the preview. Add the microphone, the computer’s sound and the camera.'),
      L('Duraklatıp sürdürebilirsin. Kayıt Videolar klasörüne MP4 ya da MKV olarak kaydedilir ve bilgisayardan çıkmaz.', 'Pause and go on as you like. The recording goes to your Videos folder as MP4 or MKV and never leaves the computer.')], label, open);
    else if (id === 'player') howTo(null, [
      L('Video ya da müzik dosyasını pencereye bırak. FFmpeg’in okuduğu her biçim açılır.', 'Drop a film or music on the window. It plays every format FFmpeg reads.'),
      L('Boşluk: oynat, ← →: 5 saniye, ↑ ↓: ses, F: tam ekran, N / P: sonraki ve önceki, S: kareyi kaydet, V: altyazı, [ ]: hız.', 'Space: play, ← →: 5 seconds, ↑ ↓: volume, F: full screen, N / P: next and previous, S: save the picture, V: subtitles, [ ]: speed.'),
      L('Aynı addaki altyazı kendiliğinden açılır, uzun filmler kaldığın yerden sürer.', 'Subtitles with the film’s name open by themselves, and long films go on where you left them.')], label, open);
    else if (id === 'cut') howTo(null, [
      L('Video, resim ve müzik ekle; klipleri sürükleyerek sırala, kenarlarından kısalt, S ile böl.', 'Add films, pictures and music; drag clips to order them, pull their edges to shorten them, split with S.'),
      L('Yazı, geçiş, hız, renk ve üst üste görüntü ekle. Önizlemede gördüğün, dışa aktardığınla aynıdır.', 'Add texts, transitions, speed, colours and overlays. What the preview shows is what you export.'),
      L('MP4, GIF ya da yalnız ses olarak dışa aktar. Her şey bu bilgisayarda yapılır.', 'Export as MP4, GIF or sound only. Everything happens on this computer.')], label, open);
    else if (id === 'picture') howTo(null, [
      L('Resim aç ya da boş sayfada başla. Resim, şekil, yazı ve çizimler ayrı katmanlarda durur.', 'Open a picture or begin with an empty sheet. Images, shapes, texts and drawings are layers.'),
      L('Kalemle eğri çiz, düğümleri sonradan düzenle; ışığı, rengi ve keskinliği ayarla.', 'Draw curves with the pen and edit their points later; adjust light, colour and sharpness.'),
      L('Arka planı sil ya da bulanıklaştır: yapay zekâ modeli bu bilgisayarda çalışır, resim dışarı gitmez.', 'Remove or blur the background: the AI model runs on this computer and the picture stays there.'),
      L('PNG, JPG, WebP ya da SVG olarak kaydet.', 'Save as PNG, JPG, WebP or SVG.')], label, open);
    else if (id === 'aquarium') howTo(null, [
      L('Balıklarını her gün besle. Pencere kapalıyken de zaman geçer; günlerce aç kalan balık ölür.', 'Feed your fish every day. Time goes on while the window is closed; fish left without food for days die.'),
      L('Suyu değiştir, filtreyi ve camı temizle. Fazla yem suyu kirletir.', 'Change the water, clean the filter and the glass. Too much food spoils the water.'),
      L('Mağaza ve Tasarım’dan balık, bitki ve dekor ekle, yerlerini değiştir.', 'Add fish, plants and decorations in the shop and the design tab, and move them.')], label, open);
    else howTo(null, [
      L('Bebeği besle, uyut, yıka, altını değiştir. Pencere kapalıyken de zaman geçer.', 'Feed the baby, put it to sleep, bathe and change it. Time goes on while the window is closed.'),
      L('Oyunlarda altın kazan; Dolap ve Mağaza’dan giydir, odasını düzenle.', 'Earn coins in the games, then dress it and furnish its room.'),
      L('İhmal edilen bebek hastalanır ve hastaneye gider, ama ölmez.', 'A neglected baby falls ill and goes to hospital, but it does not die.')], label, open);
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
  } else if (id === 'flows') {
    body.innerHTML = `<p>${L('Tek tıkla kayıtlarından bir not taslağı hazırla veya satırları alışveriş listene ekle.', 'Build a note draft from records, or add lines to your shopping list.')}</p>
      <div>${btn('day', L('Günlük plan', 'Daily plan'), true)} ${btn('report', L('Proje raporu', 'Project report'))}</div>
      <textarea rows="5" name="items" placeholder="${L('Her satıra bir ürün', 'One item per line')}"></textarea>
      <div>${btn('shop', L('Alışverişe aktar', 'Send to shopping'))}</div>`;
    bind('day', () => {
      const end = new Date();
      end.setHours(23, 59, 59, 999);
      const tasks = snapshot<NoteDoc>('notes')
        .filter((n) => isTask(n) && !n.is_done && n.due_at && new Date(n.due_at) <= end)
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
        !(await ask(
          L('Varsayılan alışveriş listesine eklensin mi?', 'Add to default shopping list?') +
            ' (' +
            items.length +
            ')',
        ))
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
        L('Ok, şekil, kalem, yazı, numara ve bulanıklaştırma ekle; sonra Kopyala, Kaydet, Sabitle, Düzenle veya Metni oku’yu seç. Kopyaladığın alıntı Askı’ya da eklenir, kaydettiğin Resimler klasörüne gider.', 'Add arrows, shapes, pen, text, numbers and blur, then choose Copy, Save, Pin, Edit or Read text. A copied snip goes on the shelf too, a saved one into your Pictures folder.'),
        L('Metin bu bilgisayarda okunur. Dil dosyası ilk kullanımda indirilir.', 'Text is read on this computer. The language file is downloaded the first time.')]
      : [L('Kısayola bas, Askı imlecin yanında açılır. İlk açılışta kopyalananları izlemesine izin ver.', 'Press the keys and the shelf opens by the pointer. The first time, let it follow what you copy.'),
        L('Kopyaladığın son 10 metin ve görsel burada durur. Birine tıkla ya da 1–9 ve 0 tuşuna bas, panoya döner.', 'The last 10 texts and pictures you copied stay there. Click one, or press 1–9 or 0, to copy it again.'),
        L('Askı açıkken her kopyadan sonra ekranın üstünden kısa bir bildirim sarkar. Üstüne gelirsen kalır; oradan yeniden kopyalayabilir ya da silebilirsin.', 'While the shelf is on, a notice hangs down from the top of the screen after every copy. Point at it and it stays: copy again or remove from there.'),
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
  } else body.textContent = desktopOnly;
  return { stop: () => cleanup.forEach((fn) => fn()) };
};
