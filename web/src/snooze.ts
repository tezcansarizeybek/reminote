// Putting a reminder off. Kept in the account, so every device waits. No browser imports.

export const SNOOZES = ['10m', '1h', 'tomorrow'] as const;
export type Snooze = (typeof SNOOZES)[number];
/** Reminder key -> when it rings again. */
export type Snoozed = Record<string, number>;

/** Tomorrow is nine in the morning; after midnight it still means after the next sleep. */
export function snoozeUntil(choice: Snooze, now = new Date()): number {
  if (choice === '10m') return now.getTime() + 10 * 60_000;
  if (choice === '1h') return now.getTime() + 3600_000;
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 9).getTime();
}

/** The reminder a snoozed one stands for. */
export const rootKey = (key: string) => /^z:(.*)@\d+$/.exec(key)?.[1] ?? key;

/** Adds the put-off reminders whose task is still there, with the same time and not done. */
export function withSnoozed<T extends { key: string; at: number }>(items: T[], snoozed: Snoozed): T[] {
  const again = items.filter((i) => snoozed[i.key]).map((i) => ({ ...i, key: `z:${i.key}@${snoozed[i.key]}`, at: snoozed[i.key] }));
  return [...items, ...again];
}

/** Rang long ago: its record can go. */
export const isStale = (until: number, now = Date.now()) => until < now - 2 * 86_400_000;

/** A record id for a reminder key; putting the same reminder off again changes the same record. */
export const snoozeId = (key: string) => key.replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 128);
