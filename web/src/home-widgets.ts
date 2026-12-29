// Every widget, in the order the picker lists them and a new home screen shows them.

import { budget, spend, week } from './summary';
import type { Widget } from './widget';
import { agenda, counters, expiring, habits, jot, meals, month, notes, occasions, shopping, todo } from './widgets-lists';
import { battery, bookmarks, breathe, calculator, desktopfiles, dice, exchange, photo, units, water } from './widgets-handy';
import { focus, links, modules, rates, system } from './widgets-more';
import { boards, late, onenote, pinned, recipe, spent, tomorrow } from './widgets-records';
import { clock, moon, sun, weather } from './widgets-sky';
import { analog, golden, hourly, stopwatch, timer, worldclock, year } from './widgets-time';

export const widgets = (): Widget[] =>
  [clock, modules, habits, weather, notes, todo, agenda, shopping, focus, counters, sun, spend, week, budget, links, jot, month, moon, meals, expiring, occasions, rates, system,
    desktopfiles, onenote, pinned, tomorrow, late, boards, spent, recipe, analog, worldclock, timer, stopwatch, year, hourly, golden,
    calculator, units, exchange, water, breathe, bookmarks, photo, battery, dice]
    .filter((w) => w.available?.() ?? true);
