# AImece

Claude, Codex, Antigravity, OpenCode ve Ollama'yı tek pencereden kullanmak için yazdığım masaüstü uygulaması. Birinin kotası dolunca konuşma kaybolmadan sıradakine geçiyor.

![Sohbet ekranı](docs/sohbet.png)

## Kurulum

Reminote'un masaüstü uygulamasıyla birlikte kurulur. **Araçlar → AImece** bölümünden, komut paletinden (`Ctrl+Shift+P`) ya da simge menüsünden açılır. Reminote kapansa da açık kalır.

Daha önce ayrı kurulan AImece ile aynı kayıtları kullanır, sohbetler ve ayarlar olduğu gibi gelir. İkisi aynı anda açılamaz.

Claude Code, Codex, Antigravity ve OpenCode her açılışta denetlenir: eksik olan yayıncısının resmî yolundan kurulur, eski olan güncellenir. **Ayarlar → Sağlayıcılar** bölümünden kapatılabilir. Yolu elle yazılmış istemcinin yerine başkası kurulmaz. Ollama kendiliğinden kurulmaz.

En az birinde hesaba giriş yapılmış olması gerekiyor. Uygulama giriş yapılmamış olanları açılışta söyler ve istemcinin kendi giriş penceresini açar. Bağlı hesap **Ayarlar → Sağlayıcılar** bölümünde görünür, oradan çıkış yapılabilir veya hesap değiştirilebilir. Elle yapmak istersen:

| İstemci | Giriş |
| --- | --- |
| Claude Code | `claude auth login` |
| Codex | `codex login` |
| Antigravity | `agy login` |
| OpenCode 2 | `opencode auth login` ya da masaüstü uygulaması, Nvidia ve ücretsiz modeller için |
| Ollama | `127.0.0.1:11434` adresinde çalışması yeterli |

## Sohbet

Ajan açık projenin klasöründe çalışır: her türlü dosyayı okur, yazar, taşır ve siler, görsellere ve PDF'lere bakar, komut çalıştırır, geliştirme sunucusunu arka planda açık tutar, sayfanın ekran görüntüsünü alıp kontrol eder, web'de arar, gerekirse alt ajan başlatır. Proje dışındaki klasörler için ayrıca izin ister. `.env`, anahtar ve oturum dosyaları tam erişimde de kapalıdır.

Varsayılan sıra Claude, GPT, Antigravity, OpenCode ücretsiz ve yerel model. Nvidia yalnızca Ayarlar'dan listeye eklenirse kullanılır. Mesaj kutusunun altındaki sağlayıcı adına tıklayınca model, düşünme seviyesi ve kalan limit görünür.

Mesaja dosya veya görsel eklemek için **+ Dosya veya görsel** düğmesini kullan, dosyayı pencereye sürükle ya da ekran görüntüsünü Ctrl+V ile yapıştır. Antigravity görselleri açamadığı için görselli mesajları sıradaki öteki model yanıtlar.

Model yanıtın ortasında da değiştirilebilir: **Modeli değiştir** ile seçilen model konuşmayı, biten adımları ve yarım kalan yazıyı devralıp sürdürür. Düşünen model süre yüzünden kesilmez, yalnızca kota dolunca, hata olunca veya sen isteyince değişir.

Yanıt sürerken yazdığın mesaj Enter ile süren işe eklenir, iş kesilmez. **Ctrl+Enter** mesajı sıraya alır. Uzun süren komut **Arka plana al** ile bırakılabilir, süresi dolunca kendiliğinden de arka plana geçer.

Her yanıtın altındaki **Buradan dallandır** konuşmayı o noktadan yeni bir sohbette sürdürür. Listede sağ tıklayınca sohbet sabitlenir, dallanır veya silinir.

Ajan gerçek bir tarayıcı penceresi de kullanabilir. Pencere kendi profilinde açılır, asıl tarayıcındaki oturumlara dokunmaz. Giriş gereken sitede parolayı o pencerede sen yazarsın.

### Eklentiler

**Ayarlar → Eklentiler** bölümünde Claude Code biçimindeki eklentiler açılır: becerileri, komutları, yardımcı ajanları ve MCP sunucuları her modelle çalışır. Claude Code'un bu bilgisayardaki eklentileri listede hazır gelir, başkaları `sahip/depo` yazarak indirilir. Kancalar (hooks) ve giriş isteyen uzak sunucular desteklenmez. Projenin veya kullanıcı klasörünün `.claude/skills` becerileri kendiliğinden görünür.

### Komutlar

Kutuya `/` yazınca komutlar listelenir: `/compact`, `/clear`, `/model`, `/effort`, `/usage`, `/context`, `/undo`, `/review`, `/init` ve diğerleri. Hepsi hangi model yanıtlarsa yanıtlasın aynı çalışır. Projedeki veya kullanıcı klasöründeki `.claude/commands`, `.codex/prompts` ve `.opencode/command` dosyaları da listeye eklenir.

Düzenlemeler doğrudan proje klasörüne yazılır. İlkinde izin istenir, yanıtın altındaki **Geri al** dosyaları eski hâline döndürür. Eski hâlleri ayrıca `.aimece/yedek` içinde de durur. Komutların yaptığı değişiklikler geri alınmaz. **Tam erişim** açıkken hiçbir şey sorulmaz.

## Ofis

Daha büyük işler için. Hedefi yazarsın, CTO kadroyu kurup işi böler, çalışanlar kodlar, yöneticiler denetler.

![Ofis ekranı](docs/ofis.png)

Her görev kısa bir toplantıyla başlar. İşi ilgilendiren kişiler aynı anda görüşünü söyler, sıra beklenmez. Biri sözünü bitirince diğerleri onun söylediğine ekleme yapabilir ya da karşı çıkabilir. Yönetici karara bağlar, çalışan o karara göre kodlar.

Sağ panelin üstünden bütün ekibin, çalışan kişinin altından yalnızca onun modeli değiştirilebilir. İş o ana kadar okunanlarla birlikte yeni modele geçer.

Birkaç iş teslim edilince ekip bir de ara toplantı yapar. Öğrendiklerini konuşur, gerekirse başlamamış görevlerin nasıl yapılacağını değiştirir. İki toplantı da **Bütçe** penceresinden kapatılabilir. Toplantılar işi biraz uzatır ve daha çok model hakkı harcar.

Ekibin sana bir sorusu varsa sağ altta yanıt kutusu açılır, yanıtlayınca iş kaldığı yerden sürer. İşi olmayanlar o sırada en üst kattaki dinlenme odasında bekler.

Biten her iş hemen proje klasörüne yazılır, uygulama kapansa da kaybolmaz. Değişen dosyaların eski hâli projedeki gizli `.aimece/yedek` klasöründe durur ve git'e girmez. Görevler sekmesinden farkı görebilir, testleri çalıştırabilir ya da **Değişiklikleri geri al** diyebilirsin. Ekip çalışırken elle değiştirdiğin dosyanın üstüne sormadan yazılmaz.

## Hafıza

Sohbet ve Ofis'teki bütün ajanlar aynı hafızayı görür. Bir konuşma bitince tercihlerin, kararların ve projeyle ilgili kalıcı bilgiler buraya eklenir. Bunun için konuşma hafif bir modele bir kez okutulur, istemezsen kapatabilirsin. Kendin de bilgi yazabilir, istemediğini silebilirsin. Bilgi tek bir projeye ya da hepsine ait olabilir. Projeler arasında taşınabilir ve kopyalanabilir. Ajan da konuşma sırasında hafızaya yazabilir ve öteki projelerin bilgilerinde arama yapabilir. **Claude Code hafızasını aktar** düğmesi, Claude Code'un bu bilgisayardaki proje notlarını buraya kopyalar.

## Hesap ve eşitleme

**Ayarlar → Hesap** bölümünden e-posta ve parolayla hesap açılabilir, zorunlu değil. Giriş yapılan cihazlarda hafıza, model tercihleri, ekip ayarları, proje adları ve sohbetler ortak olur. Başka cihazdan gelen projenin klasörü o bilgisayarda bir kez seçilir.

Dosya içerikleri, komut çıktıları, Ofis oturumları, MCP sunucuları, tam erişim izni ve istemci girişleri gönderilmez. Kayıtlar Firebase'de durur, `firestore.rules` her hesabın yalnızca kendi kayıtlarına erişmesini sağlar. Uçtan uca şifreli değildir. Sohbetlerin eşitlenmesi ayrıca kapatılabilir.

### Reminote ile ortak hesap

AImece, Reminote masaüstü uygulamasının içinden açıldığında Reminote'un Firebase hesabını ve proje kimliğini otomatik kullanır; ayrıca giriş yapması gerekmez. Reminote oturum anahtarını uygulama veri klasöründeki `aimece-session.json` dosyası üzerinden aktarır; dosya oturum süresince durur, Reminote'tan çıkış yapılınca silinir. AImece dosyadaki hesabı kendi şifreli hesabı gibi içe alır ve eşitlemeyi o projeye yapar; çalışırken dosyayı dakikada bir denetler, değişiklik ve çıkışları en fazla 60 saniye içinde uygular. Tek başına kurulan AImece kendi `aimece-app` hesabını kullanmayı sürdürür.

Ortak eşitlemenin çalışması için Reminote'un Firebase projesinde AImece'in `users/{uid}/records` kayıtlarını kabul eden kuralın yayınlanması gerekir. Depo kökündeki `firebase/firestore.rules` bunu içerir; kök klasörden `firebase deploy --only firestore:rules` komutuyla yüklenir. Kural yoksa AImece yerelde çalışır ama eşitleme yazma hatası gösterir.

## Bilinmesi gerekenler

- Yazdıkların ve işin gerektirdiği dosyalar seçili sağlayıcılara gönderilir. `.env`, anahtar ve imza dosyaları okunmaz, yine de gizli bilgiyi proje klasöründe tutmamak en iyisi.
- Test ve derleme komutları sormadan çalışır, diğerleri izin ister. Çalışan kod bilgisayarına senin yetkinle erişir.
- Nvidia sayacı dakikada 20 istekle sınırlıdır ve uygulamanın kendi sayımıdır.
- **Ayarlar → Araçlar** bölümünden MCP sunucusu eklenebilir.
- Kayıtlar Windows'ta `%LOCALAPPDATA%\DusunmeOfisi`, Mac'te `~/Library/Application Support/DusunmeOfisi`, Linux'ta `~/.local/share/DusunmeOfisi` altındadır (uygulamanın eski adı, kayıtlar taşınmasın diye aynı kaldı). `DUSUNME_OFISI_DATA` ile değiştirilebilir.

## Geliştirme

Rust stable yeterli. Windows'ta ayrıca Visual Studio Build Tools, Linux'ta `libssl-dev`, `pkg-config` ve `libxkbcommon-dev` gerekir. Komutlar deponun ana klasöründe çalışır:

```sh
cargo run --release -p aimece
cargo test -p aimece
```

`#[ignore]` işaretli testler gerçek hesapları kullanır ve kota harcar.

Kurulum dosyasına `rust/desktop/tauri.bundle.json` ile girer, sürümler Reminote ile birlikte yayınlanır.
