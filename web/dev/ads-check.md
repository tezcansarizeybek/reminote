# Deneme reklam alanı denetimi

2026-12-26T20:51:21.612Z, `ads-check.mjs` ile: Auth/Firestore emülatörü, geçici veritabanı, sahte ödeme imzalayıcı, başsız Chrome.

| Denetim | Sonuç | Ayrıntı |
| --- | --- | --- |
| Ücretsiz hesap: alan görünür | geçti | `{"free":false,"reason":null}` Reklam Deneme alanı: burada henüz gerçek reklam yok. Reklamları kaldır |
| Ücretsiz hesap: ikinci oturum, yenilenince aynı | geçti |  |
| Ödemiş hesap: alan görünmez | geçti | `{"free":true,"reason":"purchase"}`  |
| Ödemiş hesap: açılırken de hiç görünmedi | geçti |  |
| Ödemiş hesap: ikinci oturum, yenilenince aynı | geçti |  |
| İade edilmiş hesap: alan görünür | geçti | `{"free":false,"reason":"refunded"}` Reklam Deneme alanı: burada henüz gerçek reklam yok. Reklamları kaldır |
| İade edilmiş hesap: ikinci oturum, yenilenince aynı | geçti |  |
| Listedeki hesap: alan görünmez | geçti | `{"free":true,"reason":"admin"}`  |
| Listedeki hesap: açılırken de hiç görünmedi | geçti |  |
| Listedeki hesap: ikinci oturum, yenilenince aynı | geçti |  |
| 1280px, #/: tek alan, üstü örtülmüyor | geçti |  |
| 1280px, #/notes: tek alan, üstü örtülmüyor | geçti |  |
| 1280px, #/shopping: tek alan, üstü örtülmüyor | geçti |  |
| 390px, #/: tek alan, üstü örtülmüyor | geçti |  |
| 390px, #/notes: tek alan, üstü örtülmüyor | geçti |  |
| 390px, #/shopping: tek alan, üstü örtülmüyor | geçti |  |
| Çıkışa basılınca alan hemen kayboldu | geçti |  |
| Ücretsizden ödemişe geçiş: alan hiç görünmedi | geçti |  |
| Denemeye alınmamış ücretsiz hesap: fiyat ve düğme yok | geçti | Reklamları kaldır Bir kez ödersiniz. Abonelik değildir. Bu hesapla giriş yaptığınız bütün cihazlarda geçerlidir. Henüz satın alınamıyor. Satış açıldığında fiyatı burada göreceksiniz. |
| Ödemiş hesap: teklif yok | geçti | Reklamsız · satın alındı |
| Listedeki hesap: teklif yok | geçti | Reklamsız · yönetici ekledi |
| Ödeme öncesi: web | geçti | Reklamsız değil |
| Ödeme öncesi: ikinci tarayıcı | geçti | Reklamsız değil |
| Ödeme öncesi: masaüstü sayfası | geçti | Reklamsız değil |
| Masaüstü sayfasında ödemeye giden yol yok | geçti |  |
| Teklifte tek fiyat, abonelik değil, bütün cihazlar | geçti | Reklamları kaldır Bir kez ödersiniz. Abonelik değildir. Bu hesapla giriş yaptığınız bütün cihazlarda geçerlidir. Satın al · ₺99,00 Deneme modu: gerçek para çekilmez. |
| Düğme ödeme sayfasını açar | geçti |  |
| Ödeme sayfası hesaba dönecek adresi taşır | geçti | http://127.0.0.1:5175/#/settings/paid |
| Dönüşte ödemenin işlendiği yazar | geçti | Ödemeniz işleniyor… |
| Bildirim gelince kendiliğinden reklamsız | geçti |  |
| Ödeme sonrası: web | geçti | Reklamsız · satın alındı |
| Ödeme sonrası: ikinci tarayıcı | geçti | Reklamsız · satın alındı |
| Ödeme sonrası: masaüstü sayfası | geçti | Reklamsız · satın alındı |
| Tek satın alma kaydı | geçti |  |
| İade sonrası: web | geçti | Reklamsız değil · ödeme iade edildi |
| İade sonrası: ikinci tarayıcı | geçti | Reklamsız değil · ödeme iade edildi |
| İade sonrası: masaüstü sayfası | geçti | Reklamsız değil · ödeme iade edildi |
| İade sonrası web alanı geri geldi | geçti |  |
