import { fileBlob, uploadAttachment } from './attachments';
import { baseName, normalizePath, rebase } from './doc-paths';
import { t } from './i18n';
import { createFileShare, fileRole, invite, myUid, spaces, type FileRole, type Space } from './spaces';
import { draft, save, watch, type Doc } from './sync';
import { esc, formDialog, toast, val } from './ui';

type FileRecord = Doc & { path: string; attachment?: string; content?: string; language?: string | null; format?: string };
type Selection = { scope: string | null; path: string; dir: boolean };
export const shareLabel = () => t('files.sifreli_kopya_paylas');
export const commentsLabel = () => t('comments.yorumlar');
export const fileSpace = (sid: string | null) => spaces().find((s) => s.id === sid && s.roles);
export const canEdit = (space?: Space) => !space || fileRole(space) === 'edit';

async function copySelection(from: Selection, records: FileRecord[], check: (r: FileRecord) => void) {
  if (!records.length) throw new Error('Empty selection');
  records.forEach(check);
  const space = await createFileShare();
  for (const r of records) {
    check(r);
    const path = from.dir ? rebase(normalizePath(r.path), from.path, baseName(from.path)) : baseName(from.path);
    const attachment = r.attachment ? await uploadAttachment(await fileBlob(r.attachment, from.scope),
      { name: baseName(path), space: space.id, cache: false }) : undefined;
    check(r);
    await save('docs', draft<FileRecord>('docs', {
      path, attachment, content: r.content ?? '', language: r.language, format: r.format, _space: space.id,
    }));
  }
  return space;
}

export function shareSelection(from: Selection, records: FileRecord[], check: (r: FileRecord) => void, existing?: Space) {
  const send = t('sharing.davet_et');
  formDialog({
    title: existing ? send : shareLabel(),
    body: `<p>${esc(existing ? existing.name : baseName(from.path))}</p>
      <p>${existing ? t('files.paylasim_tum_alan')
        : t('files.paylasim_ayri_kopya')}</p>
      <label class="field full">${t('sharing.e_posta_ile_davet_et')}<input name="email" type="email" required></label>
      <label class="field full">${t('files.erisim')}<select name="role">
        <option value="view">${t('files.erisim_gor')}</option>
        <option value="comment">${t('files.erisim_yorum')}</option>
        <option value="edit">${t('files.erisim_duzenle')}</option>
      </select></label>`,
    submitLabel: send,
    onSubmit(form) {
      const email = val(form, 'email').toLowerCase();
      const role = val(form, 'role') as FileRole;
      void (async () => {
        const space = existing ?? await copySelection(from, records, check);
        if (space.owner !== myUid() || space.member_emails.includes(email) || space.invited.includes(email)) {
          return toast(t('files.zaten_uye'));
        }
        await invite(space, email, role);
        toast(t('sharing.davet_gonderildi', { p0: email }));
      })().catch(() => toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin')));
    },
  });
}

export function fileComments(space: Space, id: string) {
  const readonly = fileRole(space) === 'view';
  const dlg = formDialog({
    title: commentsLabel(),
    body: `<div data-thread aria-live="polite"></div>${readonly ? '' :
      `<label class="field full">${t('files.yorum_ekle')}<textarea name="text" required maxlength="4000"></textarea></label>`}`,
    submitLabel: readonly ? t('create.kapat') : t('comments.gonder'),
    onSubmit(form) {
      if (readonly) return;
      const text = val(form, 'text');
      if (text) {
        const comment = draft('comments', { on: 'docs', record_id: id, text, _space: space.id });
        void save('comments', comment).then(() => form.reset()).catch(() => toast(t('ui.kaydedilemedi_baglantinizi_kontrol_edin')));
      }
      return false;
    },
  });
  const thread = dlg.querySelector('[data-thread]')!;
  const stop = watch('comments', (all) => {
    const rows = all.filter((c) => c._space === space.id && c.on === 'docs' && c.record_id === id && typeof c.text === 'string');
    thread.innerHTML = rows.sort((a, b) => String(a.created_at).localeCompare(String(b.created_at)))
      .map((c) => `<p style="white-space:pre-wrap;overflow-wrap:anywhere">${esc(String(c.text))}</p>`).join('')
      || t('files.yorum_yok');
  });
  dlg.addEventListener('close', stop, { once: true });
}
