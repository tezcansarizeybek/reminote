import { t } from './i18n';
import { api } from './api';
import { isAdmin } from './ai';
import { routes } from './routes';
import { ask, esc, toast } from './ui';

routes.admin = (host) => {
  if (!isAdmin()) {
    host.innerHTML = `<div class="empty">${t("admin.bu_sayfa_yalnizca_yoneticiye_acik")}</div>`;
    return { stop: () => {} };
  }
  let emails: string[] = [];
  host.innerHTML = `
    <div class="page-head"><h2>${t("admin.yonetim")}</h2></div>
    <p class="hint" style="margin:-6px 0 14px">${esc(t('admin.nim'))}</p>
    <form class="quick-add" id="add"><input name="email" type="email" required placeholder="${esc(t("admin.ornek_gmail_com"))}" autocomplete="off"><button class="btn primary">${t("admin.ekle")}</button></form>
    <div class="list" id="list"><div class="item">${t("admin.yukleniyor")}</div></div>`;
  const list = host.querySelector<HTMLElement>('#list')!;
  const render = () => {
    list.innerHTML = emails.length
      ? `<div class="list-title">${t("admin.nvidia_kullanabilen_hesaplar")} <span>${emails.length}</span></div>${emails
          .map((e) => `<div class="item" style="cursor:default"><div class="grow name">${esc(e)}</div><button class="btn" data-del="${esc(e)}">${t("admin.kaldir")}</button></div>`)
          .join('')}`
      : `<div class="item" style="cursor:default">${t("admin.henuz_kimse_eklenmedi")}</div>`;
  };
  const store = async (next: string[]) => {
    emails = (await api<{ emails: string[] }>('PUT', '/api/admin/ai-access', { emails: next })).emails;
    render();
  };
  api<{ emails: string[] }>('GET', '/api/admin/ai-access')
    .then((data) => {
      emails = (data.emails ?? []).slice().sort();
      render();
    })
    .catch(() => (list.innerHTML = `<div class="item">${t("admin.liste_okunamadi_baglantinizi_kontrol_edin")}</div>`));
  host.querySelector<HTMLFormElement>('#add')!.addEventListener('submit', (e) => {
    e.preventDefault();
    const input = (e.target as HTMLFormElement).elements.namedItem('email') as HTMLInputElement;
    const email = input.value.trim().toLowerCase();
    if (!email || emails.includes(email)) return;
    store([...emails, email].sort())
      .then(() => {
        input.value = '';
        toast(t("admin.eklendi", { p0: (email) }));
      })
      .catch(() => toast(t("admin.kaydedilemedi")));
  });
  list.addEventListener('click', async (e) => {
    const email = (e.target as HTMLElement).closest<HTMLElement>('[data-del]')?.dataset.del;
    if (!email) return;
    if (!(await ask(t("admin.listeden_cikarilsin_mi", { p0: (email) }), { danger: true }))) return;
    store(emails.filter((x) => x !== email)).catch(() => toast(t("admin.kaydedilemedi")));
  });
  return { stop: () => {} };
};
