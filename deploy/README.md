# Sunucu kurulumu

Reminote tek bir Linux sunucuda çalışır:
- **nginx:** Siteyi sunar, `/api` isteklerini API'ye aktarır.
- **API:** Tek dosyalık Rust servisi (`/usr/local/bin/reminote-api`), SQLite veritabanıyla birlikte çalışır.

Burada Oracle Linux 9 (RHEL ailesi, SELinux açık) üzerinde kurulum anlatılıyor. Başka dağıtımlarda paket ve SELinux
adımlarını uyarlamak gerekir.

## İlk kurulum

Depoyu sunucuya kopyalayın ve kök olarak çalıştırın:

```sh
sudo bash deploy/setup.sh
```

Bu betik şunları yapar:
- `reminote` servis kullanıcısını ve `/var/lib/reminote` veri klasörünü oluşturur.
- systemd birimlerini yerleştirir (API ve günlük yedek).
- `/usr/local/sbin/reminote-install` yardımcısını kurar.

Sonra aşağıdaki ayarları yapın.

**1. API ayarları.** `deploy/api.env.example` dosyasını `/etc/reminote/api.env` olarak kopyalayın:

```sh
sudo install -o root -g reminote -m 0640 deploy/api.env.example /etc/reminote/api.env
sudoedit /etc/reminote/api.env      # FIREBASE_PROJECT ve ADMIN_EMAILS
```

**2. Bildirimler (isteğe bağlı).**
1. Firebase konsolunda Proje ayarları → Hizmet hesapları → "Yeni özel anahtar oluştur" ile JSON dosyasını indirin.
2. Dosyayı `/etc/reminote/fcm.json` olarak koyun; sahibi `root:reminote`, izni `0640` olsun.
3. Dosya yoksa bildirim gönderimi kapalı kalır.

**3. nginx.**
1. `deploy/nginx.conf` dosyasını `/etc/nginx/conf.d/reminote.conf` olarak kopyalayın.
2. `server_name` satırındaki alan adını ve sertifika yollarını kendinize göre değiştirin.
3. `sudo nginx -t && sudo systemctl reload nginx` ile denetleyip yeniden yükleyin.

**4. NVIDIA modeli (isteğe bağlı).** Yönetim ekranındaki izin listesine yönetici dahil her hesap ayrıca eklenmelidir. E-posta doğrulaması zorunludur. Anahtar yalnızca sunucuda, kökün okuyabildiği bir dosyada durur:

```sh
echo 'set $nvidia_auth "Bearer nvapi-...";' | sudo tee /etc/nginx/reminote-nvidia.conf >/dev/null
sudo chmod 600 /etc/nginx/reminote-nvidia.conf && sudo systemctl reload nginx
```

**5. Reklam kaldırma ödemesi (isteğe bağlı, yalnızca test modu).** Ayarlar ve canlıya geçiş koşulları [PAYMENTS.md](PAYMENTS.md) dosyasındadır.

## Elle yayınlama

Kendi bilgisayarınızdan yayınlamak için `DEPLOY_HOST` değişkenine bir ssh adresi verin (`kullanıcı@sunucu` ya da
`~/.ssh/config` içindeki bir takma ad):

```sh
DEPLOY_HOST=reminote sh deploy/publish.sh web    # site
DEPLOY_HOST=reminote sh deploy/publish.sh api    # API (önce testler çalışır)
DEPLOY_HOST=reminote sh deploy/publish.sh office # tam Office düzenleyicisi (office/VERSION değişince)
DEPLOY_HOST=reminote sh deploy/publish.sh models # tarayıcıda fotoğraf ve ses okuyan modeller, 170 MB (rust/app/web/models.sh değişince)
DEPLOY_HOST=reminote sh deploy/publish.sh apps   # derlenmiş APK ve Windows kurulumu, uygulama içi güncelleme için
```

API derlemesi x86_64 Linux dışında Docker ister (`deploy/build-api.sh`).

Yeni sürüm açılmazsa kurulum kendiliğinden bir öncekine (`/usr/local/bin/reminote-api.old`) döner.

## GitHub Actions ile otomatik yayın

`main` dalına her push'tan sonra CI geçerse değişen kısım (site, API, Office düzenleyicisi, modeller) sunucuya kurulur.
`deploy/reminote-install` ve `deploy/nginx.conf` kendiliğinden kurulmaz; değişince sunucuya elle kopyalanır.
`v*` etiketleri de kurulum dosyalarını sunucudaki `/downloads/` klasörüne yükler.

### Yayın hesabı

Actions'ın kullandığı hesap yalnızca `reminote-install` komutunu çalıştırabilsin. Böylece anahtar sızsa bile
sunucunun geri kalanına erişilemez.

```sh
sudo useradd --create-home --shell /bin/bash deploy
sudo install -d -o deploy -g deploy -m 700 /home/deploy/.ssh
echo 'ssh-ed25519 AAAA... github-actions' | sudo tee /home/deploy/.ssh/authorized_keys >/dev/null
sudo chown deploy:deploy /home/deploy/.ssh/authorized_keys && sudo chmod 600 /home/deploy/.ssh/authorized_keys
echo 'deploy ALL=(root) NOPASSWD: /usr/local/sbin/reminote-install' | sudo tee /etc/sudoers.d/reminote-deploy >/dev/null
sudo chmod 440 /etc/sudoers.d/reminote-deploy && sudo visudo -c
```

Anahtar çifti yalnızca bu iş için üretilir: `ssh-keygen -t ed25519 -N '' -C github-actions -f deploy_key`.
Açık anahtar (`deploy_key.pub`) sunucuya gider, gizli anahtar (`deploy_key`) GitHub secret'ı olur.

### Secret'lar

Depoda Settings → Secrets and variables → Actions altında tanımlanır. Yayın işleri `production` ortamında çalışır;
secret'ları oraya da koyabilirsiniz.

| Secret | Ne için | İçerik |
| --- | --- | --- |
| `WEB_ENV` | Site ve uygulamalar | `web/.env.production` dosyasının tamamı (bkz. `web/.env.example`) |
| `GOOGLE_SERVICES_JSON` | Android | Firebase'den indirilen `google-services.json` |
| `ANDROID_KEYSTORE_BASE64` | Android imzası | `base64 -w0 release.jks` çıktısı |
| `ANDROID_KEYSTORE_PASSWORD` | Android imzası | Anahtar deposu şifresi |
| `ANDROID_KEY_ALIAS` | Android imzası | Anahtar adı |
| `ANDROID_KEY_PASSWORD` | Android imzası | Anahtar şifresi |
| `DEPLOY_HOST` | Yayın | Sunucunun adresi |
| `DEPLOY_USER` | Yayın | `deploy` |
| `DEPLOY_SSH_KEY` | Yayın | Gizli anahtar (`deploy_key`) |
| `DEPLOY_KNOWN_HOSTS` | Yayın | `ssh-keyscan <sunucu>` çıktısı |

`DEPLOY_*` secret'ları yoksa iş akışları derler ama sunucuya bir şey göndermez.

Android imza anahtarını kaybetmeyin. Başka bir anahtarla imzalanan APK, kurulu uygulamanın üstüne kurulamaz.
