// Product barcodes: checking them, without the camera or the page.

/** The 13 digits of an EAN-13, EAN-8 or UPC-A code, or null when it cannot be one. */
export function productCode(raw: string): string | null {
  const digits = raw.replace(/[\s-]/g, '');
  if (!/^(\d{8}|\d{12}|\d{13})$/.test(digits)) return null;
  // The last digit follows from the others, weighted 3 and 1 from the right.
  const sum = [...digits].reverse().reduce((s, d, i) => s + Number(d) * (i % 2 ? 3 : 1), 0);
  return sum % 10 ? null : digits.padStart(13, '0');
}
