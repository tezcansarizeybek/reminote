// Every widget, in the order the picker lists them and a new home screen shows them.

import { budget, spend, week } from './summary';
import type { Widget } from './widget';
import { agenda, counters, expiring, habits, jot, meals, month, notes, occasions, shopping, todo } from './widgets-lists';
import { focus, links, modules, rates, system } from './widgets-more';
import { clock, moon, sun, weather } from './widgets-sky';

export const widgets = (): Widget[] =>
  [clock, modules, habits, weather, notes, todo, agenda, shopping, focus, counters, sun, spend, week, budget, links, jot, month, moon, meals, expiring, occasions, rates, system]
    .filter((w) => w.available?.() ?? true);
