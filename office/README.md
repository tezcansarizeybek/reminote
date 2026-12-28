# Tam Office düzenleyicisi

Word, Excel ve PowerPoint dosyalarını tarayıcıda, belge sunucusu olmadan açar. Belge cihazdan çıkmaz.

Paket üç parçadan oluşur:

| Parça | Kaynak | Lisans |
| --- | --- | --- |
| Düzenleyici | [cryptpad/onlyoffice-editor](https://github.com/cryptpad/onlyoffice-editor) v9.3.2+3 ([ONLYOFFICE](https://github.com/ONLYOFFICE)) | AGPL-3.0 |
| Dosya çevirici (x2t, Wasm) | [cryptpad/onlyoffice-x2t-wasm](https://github.com/cryptpad/onlyoffice-x2t-wasm) v9.3.2+4 | AGPL-3.0 |
| `host`, `bridge.js`, `convert.js` | bu klasör | AGPL-3.0-or-later |

Lisans metni `AGPL-3.0.txt` dosyasındadır ve yalnızca bu klasörle üretilen paketi kapsar. Düzenleyicide yapılan bütün
değişiklikler `pack.mjs` içindedir. ONLYOFFICE, Ascensio System SIA'nın markasıdır.

## Derleme

```sh
node office/pack.mjs      # office/dist/<sürüm>/
```

Betik iki arşivi indirir, SHA-256 özetlerini denetler, kullanılmayan bölümleri çıkarır ve `.gz` kopyalarını yazar.
Geliştirme sunucusu (`npm run dev`) paketi `/office/` altında sunar.

Dosyalar tarayıcıda kalıcı olarak önbelleğe alınır. Yayınlanmış bir pakette değişiklik yapınca `VERSION` dosyasını ve
`web/src/office-frame.ts` içindeki `VERSION` değerini birlikte yükseltin.

## Nasıl çalışır

```
uygulama ── port ── host.html ── port ── düzenleyici + bridge.js ── worker: convert.js (x2t)
```

- `host.js` tek kişilik bir belge sunucusunun yerini tutar.
- `bridge.js` düzenleyicinin içinde çalışır: dosyayı çevirir, resimleri ve PDF çıktısını hazırlar.
- Çerçeve `sandbox` içindedir ve kendi kaynağı (origin) yoktur. Düzenleyici de belge de uygulamanın anahtarlarına ve
  kayıtlarına erişemez. Aynı kural sunucuda başlıkla da verilir (`deploy/nginx.conf`). Belgelerdeki makrolar çalışmaz.
- İndirilen derlemede Microsoft'un Arial ve Calibri yazı tipleri bulunur. Bunlar dağıtılamadığı için pakete girmez;
  yerlerini aynı genişlikteki Arimo ve Carlito alır.
- x2t, hücrenin içine yazılmış metinleri (`inlineStr`) bozar. Uygulama bunları önce ortak metin listesine taşır
  (`web/src/file-sheet-strings.ts`).
