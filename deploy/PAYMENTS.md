# Tek seferlik reklam kaldırma ödemesi

Bu özellik **test modundadır**. Sitede Polar, Android uygulamasında Google Play ile satılır; ikisi de aynı hesap hakkını
açar. Sunucu Polar'ın yalnızca deneme ortamına (sandbox) bağlanır, Google Play'den de yalnızca deneme kartıyla yapılan
satın almaları kabul eder. Canlıya geçiren bir ayar yoktur. Web sağlayıcısı ve fiyat **henüz proje sahibi tarafından onaylanmadı**. Kod, aşağıdaki karşılaştırmada öne çıkan
Polar'a göre yazıldı.

## Sağlayıcı karşılaştırması

Bilgiler Aralık 2026'da sağlayıcıların herkese açık sayfalarından alındı. Karardan önce yeniden bakın.

| | Polar | Paddle | iyzico | Lemon Squeezy |
| --- | --- | --- | --- | --- |
| Türkiye'den satıcı | Ödeme aldığı ülkeler arasında Türkiye var; bireysel hesap Stripe Connect Express'e bağlı | Doğrulanamadı | Yerli sağlayıcı; başvuru koşullarına bakılmadı | Kapanıyor görünüyor |
| Tek seferlik ödeme | Var | Var | Var | – |
| İade | Tam ve kısmi; komisyon geri gelmez. Polar 60 gün içinde kendisi de iade edebilir | Canlı iadelerin çoğu Paddle onayı ister | Ayrıntısına bakılmadı | – |
| İmzalı bildirim | HMAC-SHA256, imzalı zaman var | HMAC-SHA256, imzalı zaman var | HMAC-SHA256, imzalı zaman yok; iyzico'nun açması gerekir | – |
| Komisyon | %5 + 50¢, ABD dışı kartta +%1,5 | %5 + 50¢; 10 doların altı için özel fiyat | İş yerine göre; doğrulanamadı | – |
| Satış vergisini üstlenir (merchant of record) | Evet | Evet | Olduğuna dair bilgi bulunamadı | – |

Sabit 50¢ ucuz bir üründe büyük pay tutar. 3 dolarlık satışta kesinti yaklaşık 0,70 dolar (%23), 5 dolarlıkta yaklaşık
0,83 dolardır (%17). Polar'da itiraz (chargeback) ücreti ayrıca 15 dolardır.

## Google Play kuralı

Play'in ödeme politikası "uygulamanın reklamsız sürümünü" Play faturalandırması isteyen ürünler arasında sayar ve
uygulama içinden başka ödeme yoluna yönlendirmeyi, uygun ülke programları dışında yasaklar
([politika](https://support.google.com/googleplay/android-developer/answer/9858738)). Bu yüzden Android uygulaması
yalnızca Google Play ile satar; web ödeme sayfasına giden bir bağlantı içermez. Masaüstü uygulamasında teklif yoktur,
yalnızca hesabın durumu görünür. Türkiye için seçeneklerin genişleyeceğine dair bir duyuru var; bağlantı eklemeden önce güncel kural incelenmelidir.

## Polar deneme ortamını kurma

1. [sandbox.polar.sh](https://sandbox.polar.sh) üzerinde hesap ve kuruluş açın. Canlı hesaptan ayrıdır.
2. Tek seferlik bir ürün oluşturun ve kimliğini alın.
3. `checkouts:write` yetkili bir erişim anahtarı oluşturun.
4. `https://<site>/api/payments/events` adresine bir webhook ekleyin; `order.paid` ve `order.refunded` olaylarını seçin.
5. `/etc/reminote/api.env` dosyasına ayarları yazıp servisi yeniden başlatın:

| Ayar | İçerik |
| --- | --- |
| `PAYMENT_WEBHOOK_SECRET` | Webhook'un gizli anahtarı. Yoksa her olay reddedilir |
| `PAYMENT_TOKEN` | Erişim anahtarı |
| `PAYMENT_PRODUCT` | Ürün kimliği |
| `PAYMENT_PRICE` | En küçük birimle tutar ve para birimi, örneğin `300 usd` (3 dolar) |
| `PAYMENT_TESTERS` | Teklifi görebilecek doğrulanmış e-postalar, virgülle ayrılır |

Biri eksikse teklif hiç görünmez. Deneme kartı `4242 4242 4242 4242` herkesçe bilindiği için yalnızca
`PAYMENT_TESTERS` listesindeki hesaplar ödeme açabilir. Polar'ın Türk lirasını kabul ettiği doğrulanmadı; lira
kullanacaksanız önce deneme ortamında sınayın.

Site Cloudflare arkasındaysa Bot Fight Mode Polar'ın bildirimlerini engeller. Polar, art arda 10 başarısız olaydan sonra
webhook'u kapatır.

## Google Play denemesini kurma

1. Play Console'da `dev.reminote.life_os` uygulamasını açın ve imzalı bir sürümü dahili test kanalına yükleyin.
2. Tek seferlik bir ürün oluşturup etkinleştirin (örneğin `remove_ads`). Fiyat burada belirlenir; uygulama Google
   Play'in verdiği fiyatı gösterir.
3. Denemeyi yapacak Google hesabını hem dahili test kullanıcılarına hem lisans testi listesine ekleyin. Lisans testinde
   olmayan bir hesap gerçek kartla öder; sunucu o ödemeyi kabul etmez ve onaylamaz.
4. Google Cloud'da Google Play Android Developer API'yi açın, bir hizmet hesabı ve JSON anahtarı oluşturun. Hesabı Play
   Console'a davet edip finansal verileri görme ile siparişleri yönetme izinlerini verin.
5. Anahtarı sunucuya, yalnızca `reminote` grubunun okuyabileceği bir dosyaya koyun. `/etc/reminote/api.env` dosyasına
   ayarları yazıp servisi yeniden başlatın:

| Ayar | İçerik |
| --- | --- |
| `PLAY_CREDENTIALS` | Hizmet hesabı anahtarının dosya yolu |
| `PLAY_PRODUCT` | Ürün kimliği, örneğin `remove_ads` |
| `PAYMENT_TESTERS` | Polar ile ortaktır: teklifi görebilecek doğrulanmış Reminote e-postaları |

Biri eksikse uygulamada teklif görünmez. Polar ayarları Google Play için gerekmez.

## Nasıl çalışır

Polar:

- Giriş yapmış hesap `POST /api/payments/checkout` ile bir ödeme numarası alır. Numara, ödeme sayfası açılmadan önce
  hesaba bağlanır. Polar'a hesap bilgisi gönderilmez.
- Olaylar imzayla ve en çok 5 dakikalık zaman farkıyla kabul edilir. Yinelenen olay ikinci satın alma oluşturmaz.
- Kısmi iade hakkı bozmaz.

Google Play:

- Uygulama `POST /api/payments/play/start` ile hesaba bağlı bir numara alır; Google bunu satın almayla birlikte saklar.
- Uygulama satın alma jetonunu `POST /api/payments/play` adresine verir. Sunucu jetonu Google'a sorar; ürün, deneme kartı
  ve numara uyuyorsa hakkı açar ve satın almayı onaylar. Onaylanmayan satın almayı Google kendisi iade eder.
- Bekleyen ödeme hak vermez. Uygulama kapalıyken tamamlanan ödeme, uygulamaya dönüldüğünde sunucuya bildirilir.
- Sunucu iade, iptal ve itirazları Google'a 5 dakikada bir sorar.

İkisinde de:

- Tam iade satın alınmış hakkı kaldırır; sonradan gelen satın alma olayı onu geri açmaz.
- Yönetici listesindeki hesaplar satın alma ve iadeden bağımsız olarak reklamsız kalır.

Denetimler: `rust/api/http/api.test.mts`, `web/dev/ads-check.mjs` (site) ve `web/dev/apps-check.mjs` (gerçek masaüstü ve
Android uygulaması). Polar yerine `web/dev/polar.mjs`, Google Play sunucusu yerine `web/dev/play.mjs` taklidini
kullanırlar; Google Play'in satın alma penceresi de taklittir. Gerçek bir deneme satın alması yapılmadan ödeme denenmiş
sayılmaz.

## Canlıya geçmeden önce

Gerçek reklamlar çalışmadan ve proje sahibi açıkça onaylamadan canlı ödeme açılmaz. O zaman yapılacaklar:

- [ ] Sağlayıcı ve fiyat onayı
- [ ] Deneme ortamında gerçek Polar ile bir satın alma ve bir iade
- [ ] Google Play dahili test kanalında gerçek bir deneme satın alması ve bir iade
- [ ] `purchase.rs` içinde canlı adres, `play.rs` içinde gerçek satın almaların kabulü ve ikisinde **ayrı bir kaynak
      adı**; `ads()` deneme satın almalarını saymamalı
- [ ] `PAYMENT_TESTERS` sınırının kaldırılması
- [ ] Polar itirazlarının (chargeback) işlenmesi; şu an işlenmiyor
- [ ] Oturum başına gönderilen fiyatta verginin nasıl eklendiğinin denenmesi
- [ ] Satış, iade ve gizlilik metinleri
