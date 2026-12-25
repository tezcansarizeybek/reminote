// When recurring payments fall due. No browser imports.
import { nextOccurrence } from './recurrence.ts';

export type Every = 'weekly' | 'monthly' | 'yearly';
export const EVERY: Every[] = ['weekly', 'monthly', 'yearly'];
export const asEvery = (v: unknown): Every => (EVERY.includes(v as Every) ? (v as Every) : 'monthly');

/** The payment after `iso`; `day` keeps the 31st through shorter months. */
export const following = (iso: string, every: Every, day?: number) => nextOccurrence(iso, every, new Date(0), day)!;

/** The payments due by now, and the first one that is not. Longer gaps are caught up in several goes. */
export function due(next: string, every: Every, day: number | undefined, now = new Date(), most = 60): { dates: string[]; next: string } {
  const dates: string[] = [];
  while (Date.parse(next) <= now.getTime() && dates.length < most) {
    dates.push(next);
    next = following(next, every, day);
  }
  return { dates, next };
}

/** One id per payment, so that two devices adding the same one make a single record. */
export const paymentId = (rule: string, iso: string) => `${rule}-${iso.slice(0, 10)}`;

/** What it comes to in an average month. */
export const perMonth = (price: number, every: Every) => (every === 'weekly' ? (price * 52) / 12 : every === 'yearly' ? price / 12 : price);

/** Reminders go out at nine, this many days before. */
export function remindTime(next: string, days: number): number {
  const d = new Date(next);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - days, 9).getTime();
}
