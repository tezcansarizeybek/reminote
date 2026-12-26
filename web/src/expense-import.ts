import { locale, t } from './i18n';
import { documentText } from './document-text';
import { editExpense } from './expenses';
import { readReceipt, readStatement, type Transaction } from './expense-parser';
import { parseMoney } from './money';
import { EXPENSE, guessExpenseCategory, options } from './food';
import { currentUid, draft, save, snapshot } from './sync';
import { dialog, esc, fmtDay, money, toast } from './ui';

export function openExpenseImport() {
  const dlg = dialog(`<form method="dialog">
    <div class="dlg-body capture-body">
      <h2>${t("expense-import.belge_aktar")}</h2>
      <label class="field">${t("expense-import.belge_turu")}<select name="kind"><option value="receipt">${t("expense-import.fis_veya_fatura")}</option><option value="statement">${t("expense-import.banka_veya_kart_ekstresi")}</option></select></label>
      <label class="field">${t("expense-import.belge")} <input name="file" type="file" accept=".pdf,.txt,.csv,image/*" required></label>
      <p class="hint">${t("expense-import.pdf_fotograf_txt_ve_csv_desteklenir")}</p>
      <div class="hint" role="status"></div>
    </div>
    <div class="dlg-foot"><span class="spacer"></span><button type="button" class="btn" data-close>${t("ai.vazgec")}</button>
      <button type="submit" class="btn primary">${t("expense-import.belgeyi_oku")}</button></div>
  </form>`);
  const form = dlg.querySelector('form')!;
  const status = dlg.querySelector<HTMLElement>('[role=status]')!;
  const submit = dlg.querySelector<HTMLButtonElement>('button[type=submit]')!;
  const fileInput = form.elements.namedItem('file') as HTMLInputElement;
  const kind = form.elements.namedItem('kind') as HTMLSelectElement;
  const abort = new AbortController();
  dlg.addEventListener('close', () => abort.abort(), { once: true });
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const file = fileInput.files?.[0];
    if (!file || submit.disabled) return;
    const statement = kind.value === 'statement';
    submit.disabled = fileInput.disabled = kind.disabled = true;
    status.textContent = t("expense-import.belge_okunuyor");
    try {
      const input = await documentText(file, (progress) => { status.textContent = progress; }, abort.signal);
      if (!dlg.open) return;
      if (!input.trim()) throw new Error(t("expense-import.belgede_okunabilir_metin_bulunamadi"));
      if (statement) {
        const rows = readStatement(input, /^\s$/.test(new Intl.NumberFormat(locale()).formatToParts(12345).find((p) => p.type === 'group')?.value ?? ''));
        if (!rows.length) throw new Error(t("expense-import.tarihi_ve_tutari_olan_islem_satiri"));
        if (rows.length > 500) throw new Error(t("expense-import.bir_seferde_en_fazla_500_islem"));
        await reviewStatement(rows, dlg);
      } else {
        const receipt = readReceipt(input);
        editExpense(null, false, {
          note: receipt.note, amount: receipt.amount, currency: receipt.currency,
          category: guessExpenseCategory(receipt.note),
          ...(receipt.spent_at ? { spent_at: receipt.spent_at } : {}),
        });
        dlg.close();
        if (receipt.amount === undefined) toast(t("expense-import.belge_toplami_bulunamadi_tutari_forma_girin"));
      }
    } catch (error) {
      status.textContent = abort.signal.aborted ? '' : (error as Error).message || t("expense-import.belge_okunamadi");
    } finally {
      submit.disabled = fileInput.disabled = kind.disabled = false;
    }
  });
}

async function reviewStatement(transactions: Transaction[], source: HTMLDialogElement) {
  const uid = currentUid();
  const occurrences = new Map<string, number>();
  const ids = await Promise.all(transactions.map(async (row) => {
    const index = (occurrences.get(row.source) ?? 0) + 1;
    occurrences.set(row.source, index);
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode('statement:' + row.source + ':' + index));
    return [...new Uint8Array(digest).slice(0, 12)].map((n) => n.toString(16).padStart(2, '0')).join('');
  }));
  if (!source.open || uid !== currentUid()) return;
  const known = new Set(snapshot('expenses').map((row) => row.id));
  const dlg = dialog(`<form method="dialog">
    <div class="dlg-body capture-body"><h2>${t("expense-import.ekstreyi_gozden_gecir")}</h2>
      <label class="field">${t("expense-import.harcama_isareti")}<select name="direction"><option value="positive">${t("expense-import.pozitif_tutarlar_kredi_karti")}</option><option value="negative">${t("expense-import.negatif_tutarlar_banka_hesabi")}</option></select></label>
      <div class="hint" role="status"></div>
      <div class="statement-list">${transactions.map((row, index) => `<div class="suggestion statement-row">
        <label class="statement-transaction"><input type="checkbox" data-row="${index}" ${known.has(ids[index]) ? 'disabled' : ''}>
          <span class="grow"><b>${esc(row.description)}</b><span class="sub">${fmtDay(row.date.toISOString())} · ${esc(money(row.signedAmount, row.currency))}
          ${known.has(ids[index]) ? ` ${t("expense-import.daha_once_aktarildi")}` : row.transfer ? ' · Transfer' : row.incoming ? ` ${t("expense-import.gelen_islem")}` : ''}</span></span>
        </label>
        ${known.has(ids[index]) ? '' : `<details><summary>${t("expense-import.duzenle")}</summary><div class="form-grid">
          <label class="field full">${t("expense-import.aciklama")}<input name="description-${index}" value="${esc(row.description)}" maxlength="120"></label>
          <label class="field">${t("expense-import.tutar")}<input name="amount-${index}" inputmode="decimal" value="${Math.abs(row.signedAmount)}"></label>
          <label class="field">${t("expense-import.kategori")}<select name="category-${index}"><option value="">${t("expense-import.otomatik")}</option>${options(EXPENSE, '')}</select></label>
        </div></details>`}
      </div>`).join('')}</div>
    </div>
    <div class="dlg-foot"><span class="spacer"></span><button type="button" class="btn" data-close>${t("ai.vazgec")}</button>
      <button class="btn primary" type="submit">${t("expense-import.secilenleri_kaydet")}</button></div>
  </form>`);
  source.close();
  const form = dlg.querySelector('form')!;
  const status = dlg.querySelector<HTMLElement>('[role=status]')!;
  const direction = form.elements.namedItem('direction') as HTMLSelectElement;
  const checkboxes = [...dlg.querySelectorAll<HTMLInputElement>('[data-row]')];
  direction.value = transactions.filter((r) => r.signedAmount < 0).length > transactions.length / 2 ? 'negative' : 'positive';
  const isSpending = (row: Transaction) => !row.incoming && (row.signedAmount < 0) === (direction.value === 'negative');
  const preselect = () => checkboxes.forEach((box, i) => { box.checked = !box.disabled && !transactions[i].transfer && isSpending(transactions[i]); });
  preselect();
  direction.addEventListener('change', preselect);
  dlg.querySelector('[data-close]')!.addEventListener('click', () => dlg.close());
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const button = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
    const chosen = checkboxes.filter((box) => box.checked && !box.disabled);
    if (!chosen.length || button.disabled) {
      if (!button.disabled) status.textContent = t("expense-import.kaydedilecek_islemleri_secin");
      return;
    }
    const edits = chosen.map((box) => {
      const index = Number(box.dataset.row);
      const row = transactions[index];
      const description = form.elements.namedItem(`description-${index}`) as HTMLInputElement;
      const amount = form.elements.namedItem(`amount-${index}`) as HTMLInputElement;
      const category = form.elements.namedItem(`category-${index}`) as HTMLSelectElement;
      const parsed = parseMoney(amount.value) ?? NaN;
      return { index, row, box, description, amount, category, parsed };
    });
    const invalid = edits.find(({ description, parsed }) => !description.value.trim() || !Number.isFinite(parsed) || parsed < 0.01 || parsed > 9_999_999_999.99);
    if (invalid) {
      invalid.amount.closest('details')!.open = true;
      (invalid.description.value.trim() ? invalid.amount : invalid.description).focus();
      status.textContent = t("expense-import.secilen_islemlerin_aciklamasi_ve_gecerli_bir");
      return;
    }
    button.disabled = direction.disabled = true;
    status.textContent = t("expense-import.islemler_kaydediliyor");
    let saved = 0;
    try {
      for (const { box, index, row, description, parsed, category } of edits) {
        if (!dlg.open || uid !== currentUid()) return;
        const previous = snapshot('expenses').find((entry) => entry.id === ids[index]);
        const note = description.value.trim();
        const selectedCategory = category.value || (isSpending(row) ? guessExpenseCategory(note) : 'otherIncome');
        if (!previous) {
          await save('expenses', draft('expenses', {
            id: ids[index], spent_at: row.date.toISOString(), amount: Math.round(parsed * 100) / 100,
            category: selectedCategory, currency: row.currency, note,
          }));
          saved++;
        }
        box.checked = false;
        box.disabled = true;
        category.closest('details')?.remove();
      }
      toast(saved ? t("expense-import.islem_kaydedildi", { p0: (saved) }) : t("expense-import.secilen_islemler_daha_once_aktarilmis"));
      dlg.close();
    } catch {
      status.textContent = t("expense-import.islem_kaydedildi_kalanlari_tekrar_deneyebilirsiniz", { p0: (saved) });
    } finally {
      button.disabled = direction.disabled = false;
    }
  });
}
