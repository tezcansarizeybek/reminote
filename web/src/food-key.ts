const fold = (s: string) => s.replace(/İ/g, 'i').replace(/I/g, 'ı').toLocaleLowerCase('tr');
export const foodKey = (name: unknown) => fold(String(name ?? '')).replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
