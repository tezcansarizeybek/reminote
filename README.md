<p align="center"><img src="assets/branding/app-icon.png" width="96" alt="Reminote"></p>

<h1 align="center">Reminote</h1>

<p align="center">
  Notlar, görevler, ajanda, planlama panoları, alışveriş listesi, buzdolabı, tarifler ve harcamalar tek yerde.<br>
  Web, Android, Windows, macOS ve Linux'ta aynı uygulama. Kayıtlar cihazda şifrelenir.
</p>

<p align="center">
  <a href="../../releases/latest">İndir</a> ·
  <a href="#geliştirme">Geliştirme</a> ·
  <a href="deploy/README.md">Kendi sunucunda çalıştır</a>
</p>

## Özellikler

- **Notlar:** klasörler, renkler, sabitleme, şablonlar ve dosya ekleri.
- **Ana sayfa:** sırası, genişliği ve içeriği düzenlenebilen widget'lar: notlar, görevler, ajanda, alışveriş, alışkanlıklar, harcama özeti, hava durumu, gün doğumu, döviz, saatler ve zamanlayıcılar, hesap makinesi, çeviriciler, bilgisayarın masaüstündeki dosyalar ve daha fazlası; toplam 47 çeşit. Masaüstü uygulamasında her biri masaüstüne de konabilir, ızgaraya hizalanır. Düzenler adla kaydedilir ve başka cihazlarda seçilip uygulanır.
- **Planlama:** notlar, görevler, planlar ve takvim tek bölümde. Takvim liste (ajanda), ay ve hafta olarak görünür; özel günler ve Google Takvim etkinlikleri burada durur, görev listesine karışmaz. Google’dan gelen doğum günleri ve yıldönümleri her yıl tekrarlanır. Tekrar, ertelenebilen hatırlatıcılar ve birden fazla kişiye atama. Başlığa yazılan “yarın 9'da” gibi zamanlar tarihe çevrilir. Ajanda takvim dosyası (`.ics`) olarak dışa aktarılır.
- **Ev:** alışveriş listesi, buzdolabı, tarifler ve haftalık yemek planı. Ürünler barkodla eklenir; adı ilk seferde sorulur, sonra hatırlanır.
- **Harcamalar:** aylık takip, bütçeler, günü gelince kendiliğinden eklenen kira, fatura ve abonelikler.
- **Takip:** alışkanlıklar, gün sayaçları ve odak sayacı.
- **Ortak alanlar:** aile veya ekiple paylaşılan, kendi anahtarı olan kayıtlar. Notlar birlikte düzenlenir, geçmişi tutulur; notlara ve kartlara yorum yazılır, `@` ile kişiler haberdar edilir.
- **Notlar** açıldığında önce şifreli başlıklar ve liste bilgileri okunur. Kartlar görünür oldukça önizlemeleri hazırlanır. Daha önce açılan içerikler cihazda şifreli saklanır. Eski notlar ilk geçişte gruplar hâlinde açılır. Arama, başlık ve etiketlerle başlar. **Metinde de ara** ile not metinlerini de tarayabilirsiniz.
- **Dosyalar** bölümünde metin düzenleyebilir, PDF üzerine işaret ekleyebilir, önceki sürümlere dönebilirsiniz. Dosya başına sınır 50 MB, hesap başına toplam 500 MB.
- **Word, Excel ve PowerPoint** dosyaları tam düzenleyicide açılır: biçim, tablo, resim, grafik, formül, slayt ve PDF çıktısı. Düzenleyici cihazda çalışır, belge sunucuya gitmez. Telefonda ve çevrimdışıyken metinleri ve hücreleri değiştiren basit düzenleyici açılır; istenirse tam düzenleyiciye geçilir. Masaüstü uygulamasında bilgisayardaki Office ve PDF dosyaları da böyle açılır ve bulundukları yere kaydedilir.
- Ortak alanlardaki metin dosyaları aynı anda düzenlenebilir, değişiklikler birleştirilir. PDF ve Office dosyalarını tek seferde bir kişi düzenler, diğerleri görüntüler. Yine de çakışan iki kayıt olursa ikisi de saklanır.
- **Yedek**, kayıtları ve ekleri tek bir ZIP dosyasına yazar. Bu dosya şifrelenmez. Eski JSON yedekleri de içe aktarılabilir.
- **Şifreli kopya paylaş** seçtiğiniz kişisel dosyayı veya klasörü ayrı bir ortak alana kopyalar. Daveti kabul edenler görüntüleme, yorum veya düzenleme yetkisiyle bu kopyaya erişir. Asıl dosya bağımsız kalır. Alan sahibinin davet kabul edildikten sonra anahtarı dağıtmak için çevrimiçi olması gerekir.
- Kişisel kota dolduğunda uygulama kayıtları, çöp kutusunu ve geçmişi tarar. Kullanılmayan ekler için hesap başına en fazla 32 MiB kota geri kazanılabilir. Çevrimdışı kopyaları korumak için ekler sunucudan silinmez.
- **Araçlar:** JSON, Base64, ekran görüntüsünden metin okuma. Masaüstünde görsel ve PDF işlemleri, dosya düzenleyici.
- **Yerel pencereler** (masaüstü, webview’suz): arama ve çalıştırma, renk seçici, üzerine çizilebilen ekran görüntüsü, kopyalama bildirimi, gerçek zamanlı akvaryum ve sanal bebek.
- **Stüdyo** (masaüstü, webview’suz): ekran kaydı, oynatıcı, video düzenleyici ve arka planı cihazda silen görsel/vektör düzenleyici.
- **AImece:** Claude, Codex, Antigravity, OpenCode ve Ollama’yı tek pencerede kullanan kodlama aracı. Masaüstü uygulamasıyla birlikte kurulur; masaüstünde üst gezinme çubuğundan, web ve telefonda Daha fazla menüsünden, ayrıca komut paletinden ya da simge menüsünden açılır. Windows’ta Reminote penceresinin içinde, macOS ve Linux’ta kendi penceresinde çalışır. Reminote hesabını ortak kullanır; ayrıntısı [`rust/aimece/README.md`](rust/aimece/README.md) içinde.
- **Arama:** ana sayfadaki arama ve `F1` bütün kayıtların başlıklarında ve metinlerinde arar.
- **Çevrimdışı:** site de uygulamalar gibi bağlantı olmadan açılır, tarayıcıdan uygulama olarak yüklenebilir.
- **Android:** başka uygulamaların paylaş menüsünden kaydetme, ana ekran widget'ları, bildirimler ve uygulama içi güncelleme.

Buzdolabını fotoğraftan tarama ve kişisel asistan modelleri cihazda çalışır, ilk kullanımda indirilir (tarama için yaklaşık 195 MB). Uzaktaki NVIDIA modeli ayrıca onay ister ve yalnızca yöneticinin izin verdiği hesaplara açıktır.

## Gizlilik

Kayıtlar cihazdan çıkmadan önce hesabın anahtarıyla şifrelenir; sunucu yalnızca şifreli kayıtları saklar.
Anahtarın nasıl korunduğu giriş yöntemine göre değişir:

- **E-posta ve şifreyle giriş:** Anahtar, şifreden türetilen bir anahtarla sarılır. Sunucu kayıtları açamaz.
- **Google ile giriş:** Yeni cihazda şifre sorulmadan açılabilmesi için anahtar sunucuda hesaba bağlı tutulur ve
  yalnızca o hesap okuyabilir.

Her iki durumda da bir kurtarma anahtarı verilir. Ortak alanların ayrı anahtarı vardır ve yalnızca üyelerle paylaşılır.

Hava durumu için yazılan şehir ve yaklaşık konumu [Open-Meteo](https://open-meteo.com/)'ya gider. Döviz kurları
[Frankfurter](https://frankfurter.dev/)'dan alınır. İkisine de hesap ya da kayıt bilgisi gönderilmez.

İsteğe bağlı uygulama kilidi, cihazda PIN sorar; Android'de parmak izi ya da yüzle de açılır. Ekranı gizler, ek şifreleme yapmaz.

Giriş için Firebase Authentication kullanılır. Firebase'e kayıt içeriği gönderilmez.

## İndir

Son sürüm [Releases](../../releases/latest) sayfasında:

| Platform | Dosya |
| --- | --- |
| Android 8+ | `Reminote-<sürüm>.apk` |
| Windows 10/11 | `Reminote-Setup-<sürüm>.exe` |
| macOS (Intel ve Apple Silicon) | `Reminote-<sürüm>-x64.dmg`, `Reminote-<sürüm>-arm64.dmg` |
| Linux | `Reminote-<sürüm>-x86_64.AppImage`, `.deb` |

Masaüstü uygulamaları imzasızdır:
- **Windows:** SmartScreen uyarısında "Ek bilgi → Yine de çalıştır" deyin.
- **macOS:** Uygulama Apple'a kayıtlı bir geliştirici imzası taşımıyor. Dmg'deki Reminote'u Uygulamalar klasörüne
  sürükleyin, ilk açılışta sağ tıklayıp "Aç"ı seçin (ya da Sistem Ayarları → Gizlilik ve Güvenlik → "Yine de Aç").
  "Hasarlı" uyarısı alırsanız Terminal'de `xattr -cr /Applications/Reminote.app` komutunu bir kez çalıştırın.

Kurulduktan sonra uygulamalar yeni sürümleri kendileri haber verir.

## Yapı

| Dizin | İçerik |
| --- | --- |
| [`web/`](web) | İstemci: Vite + TypeScript, çerçeve yok. `web/android/` aynı istemciyi Capacitor ile Android uygulaması yapar (widget'lar Java). |
| [`desktop/`](desktop) | 2.2 ve öncesinin Electron kabuğu. |
| [`rust/`](rust) | API (`api`: Axum, SQLite, SSE, FCM), web istemcisine Wasm olarak giren ortak hesaplamalar (`core`), kayıtların Rust’taki şifrelemesi (`vault`, biçimi `web/src/crypto.ts` ile aynı), masaüstü uygulamalarının FFmpeg’i indirip doğrulaması (`ffmpeg`), hesap, çevrimdışı kayıt ve eşitleme (`client`; gerçek sunucuya karşı denemesi `rust/client/tests/live.mts`), fotoğraftaki yazıyı ve konuşmayı cihazda okuyan modeller (`local`: PP-OCRv5 ve Whisper, rten ile; tarayıcıda `worker` içinde), kopyalananları izleme (`copies`), bunların üstünde yeni istemci (`app`: Dioxus; geliştiriliyor, `rust-client` dalında; masaüstünde webview’süz, tarayıcıda Wasm olarak çalışır, Android’de aynı Wasm dosyaları `app/android` ile sistemin web görünümünde açılır; tarayıcı sürümünü `app/web/build.sh` derler, modelleri siteye `app/web/models.sh` koyar) ve Tauri masaüstü uygulaması (`desktop`), onunla gelen kodlama aracı (`aimece`: egui) ve webview kullanmayan pencereler (`native`: egui). |
| [`office/`](office) | Tam Office düzenleyicisi: ONLYOFFICE'ın tarayıcıda çalışan paketi ve onu Reminote'a bağlayan dosyalar (AGPL-3.0). |
| [`deploy/`](deploy) | Sunucu kurulumu, systemd birimleri, nginx yapılandırması, yayınlama betikleri. |
| [`firebase/`](firebase) | Firestore kuralları (eski verilerin ilk girişte sunucuya taşınması için). |

## Geliştirme

Node 24 ve API için Rust gerekir.

```sh
cd web
cp .env.example .env.production   # Firebase değerlerini doldurun
npm ci
npm run dev                       # http://localhost:5173, /api isteklerini 8787'ye yollar

cd ..
cargo test && cargo build -p reminote-api --example contract
node --test rust/api/http/*.test.mts   # API'yi HTTP üzerinden sınar
FIREBASE_PROJECT=<proje> cargo run -p reminote-api
```

**Firebase hesabı olmadan denemek için** emülatörü kullanın:
1. `web/` içinde `npm run emulators` ile emülatörü başlatın.
2. Ana klasörde `AUTH_EMULATOR=1 FIREBASE_PROJECT=demo-reminote FIRESTORE_URL=http://127.0.0.1:8080 REMINOTE_DATA=data/emulator cargo run -p reminote-api` ile API'yi başlatın.
3. `web/` içinde `npm run dev:emulator` ile siteyi açın (http://localhost:5174).

Site `web/.env.emulator` içindeki örnek değerleri kullanır.

**Tam Office düzenleyicisi** depoda durmaz. `node office/pack.mjs` ile bir kez derleyin (yaklaşık 370 MB); derlenmemişse basit düzenleyici açılır. Ayrıntısı [`office/README.md`](office/README.md) içinde.

### Ortak Rust çekirdeği

`web/src/core.wasm` depoda hazır gelir, siteyi derlemek için Rust gerekmez. `rust/core` değişirse yeniden üretin ve dosyayı birlikte kaydedin:

```sh
rustup target add wasm32-unknown-unknown
cd web && npm run core && npm test
```

### Android

Android Studio (ya da Android SDK) ve JDK 21 gerekir.

```sh
cd web
npm run android            # hata ayıklama APK'sı
npm run android:release    # imzalı APK; REMINOTE_KEYSTORE* değişkenleri gerekir
```

Google ile giriş ve bildirimler için Firebase'den indirdiğiniz `google-services.json` dosyasını `web/android/app/` içine koyun.

### Masaüstü

Rust ve [Tauri'nin sistem gereksinimleri](https://tauri.app/start/prerequisites/) gerekir. Sitenin adresi `web/.env.production` içindeki `VITE_SITE_URL` değerinden alınır.

```sh
cd web && REMINOTE_NO_GZIP=1 npx vite build
cd ../rust/desktop && npx @tauri-apps/cli@2 build --config tauri.bundle.json    # AImece’yi de derler; kurulum dosyası: target/release/bundle/
```

Geliştirirken AImece’yi Reminote’tan açabilmek için önce `cargo build -p aimece`, yerel pencereler için `cargo build -p reminote-native` çalıştırın. Bir pencere tek başına da açılır: `cargo run -p reminote-native -- aquarium` (`baby`, `color`, `launcher`, `snip`, `record`, `player`, `cut`, `picture`; son üçüne dosya yolu da verilebilir).

Emülatörle uçtan uca deneme `rust/desktop/smoke.mjs` içinde anlatılır.

Kısayollar:

| Kısayol | İşlev |
| --- | --- |
| `Ctrl+Alt+B` | Ana sayfa |
| `Ctrl+Alt+N` | Hızlı not |
| `Ctrl+Alt+T` | Bugün penceresi |
| `Ctrl+Alt+Space` | Ara ve çalıştır |
| `Ctrl+Alt+C` | Renk seçici |
| `Ctrl+Alt+R` | Ekran kaydı: pencereyi açar, açıkken başlatır ve bitirir |
| `Ctrl+Shift+P` | Komut paleti |
| `Ctrl+\` | Yan yana görünüm |
| `Ctrl+P` | Dosyaya git |

**Dosya Adası:** Reminote çalışırken (penceresi kapalı olsa da) herhangi bir yerden dosya sürükleyip bir tuşa basınca imlecin
üstünde, dosya türüne göre değişen bir çark açılır. Çark, dosya bırakılana kadar açık kalır; başka bir tuşa basınca onun çarkına geçer.

- **Shift, dönüştürme:** görsel, ses, video, PDF, belge, tablo, altyazı.
- **Cmd/Ctrl, araçlar:** sıkıştırma (istenen boyuta da), kesme, kırpma, sansürleme, sesi gizleme, hız, bölme, birleştirme, metin okuma, arşiv açma.
- **Alt, eylemler:** not, görev, kopyalama, ZIP, yol, SHA-256.

Sonuç dosyanın yanına kaydedilir ve geri alınabilir, asıl dosya değişmez; işlem bilgisayarda yapılır. Sansürleme alttaki bilgiyi siler:
PDF'te alan çizilen sayfalar resme dönüşür. "Kişisel bilgileri bul" e-posta, telefon, kart, IBAN ve T.C. kimlik numaralarını işaretler.

Ses ve video [FFmpeg](https://ffmpeg.org) ile işlenir. Bilgisayarda yoksa ilk kullanımda sorularak indirilir ve özeti denetlenir
(Windows ve Apple Silicon); Linux'ta ve Intel Mac'te paket yöneticisinden kurulur. Dosyayı ortaya bırakınca son kullanılan işlem yinelenir.
Simge menüsünden kapatılabilir. Linux'ta yalnızca X11 oturumlarında çalışır; Wayland'da dosya Reminote penceresinin üstüne sürüklenir.

**Askı ve ekran alıntısı:** `Ctrl+Alt+V` her programda Askı'yı açar: izin verilince kopyalanan son 10 metin ve görsel yalnızca bellekte
tutulur, parola yöneticilerinin işaretlediği kopyalar alınmaz (Linux'ta böyle bir işaret yok). Askı açıkken her kopyadan sonra ekranın üstünden kısa bir bildirim sarkar; tam ekran film, oyun
ve sunumlarda çıkmaz, simge menüsünden kapatılır. `Ctrl+Alt+S` imlecin olduğu ekranı dondurur; alanın üzerine ok, şekil, yazı, numara
ve bulanıklaştırma eklenir, sonra kopyalanır, kaydedilir, ekrana sabitlenir ya da metni bilgisayarda okunur (Linux'ta çizim araçları yok). Linux'ta ekran alıntısı yalnızca X11 oturumlarında çalışır.

**Stüdyo:** Simge menüsünden ya da Araçlar’dan açılır, her pencere ayrı ve kapanınca biten bir süreçtir. Ses ve video yukarıdaki FFmpeg ile işlenir.

- **Ekran kaydı:** tüm ekran ya da bölge, mikrofon, bilgisayarın sesi (Windows ve Linux), köşede kamera, duraklatma; MP4 ya da MKV. Windows’ta varsa ekran kartının kodlayıcısı kullanılır ve kayıt penceresi görüntüye girmez. Linux’ta yalnızca X11 oturumlarında çalışır.
- **Oynatıcı:** FFmpeg’in okuduğu bütün biçimler, ses parçaları, altyazı (SRT, VTT, ASS ve dosyanın içindekiler; resim olarak saklanan altyazılar hariç), hız, bölüm yineleme, yayın adresi.
- **Video düzenleyici:** ana çizgide klipler, üstünde yazı, resim, video ve müzik; geçiş, hız, renk, sığdırma. Önizleme ve dışa aktarma aynı FFmpeg süzgeçlerinden geçer. Proje dosyası `.rmvideo`.
- **Görsel düzenleyici:** katmanlar, şekiller, kalem ve düğümler, yazı, ışık ve renk ayarları, silgi, kırpma; PNG, JPG, WebP, SVG. Arka plan [U²-Net](https://github.com/xuebinqin/U-2-Net)’in programa gömülü küçük sürümüyle bu bilgisayarda bulunur. Çizim dosyası `.rmpicture`.

**Asistanlar:** `Ctrl+Alt+A` kişisel asistanı, `Ctrl+Alt+M` toplantı asistanını kendi penceresinde açar; ana pencere kapalı olabilir.
Kişisel asistan metin, not ya da pano içeriği özetler, soru yanıtlar ve günün kayıtlarını getirir. Toplantı asistanı mikrofonu
(Windows'ta istenirse sistem sesini de) bilgisayarda yazıya döker, karar ve görev cümlelerini bulur, nota kaydeder; ses saklanmaz. Modeller ilk
kullanımda indirilir: dil modeli yaklaşık 570 MB ve WebGPU ister, konuşma modeli ekran kartına göre 80–410 MB'tır.

## Sürüm ve yayın

Sürüm numarası `web/package.json` ve `desktop/package.json` içinde aynı tutulur. Android `versionCode` bu numaradan
hesaplanır: `2.1.0` → `20100`.

`main` dalına giden her push test edilir, geçerse değişen kısım sunucuya kurulur. `v*` etiketi kurulum dosyalarını derler ve GitHub sürümü açar.

```sh
# sürümü iki package.json'da yükseltin, commit'leyin, sonra:
git tag v2.1.0 && git push origin v2.1.0
```

Gereken secret'lar ve sunucu kurulumu [`deploy/README.md`](deploy/README.md) içinde.
