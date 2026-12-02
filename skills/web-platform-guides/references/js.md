# JavaScript guides

## js/core-language-apis

Use when: you replace hand-written helpers for copy, sort, group, cancel, query parse, text decode or DOM clear by built-in APIs.
Rules:
1. Deep copy with `structuredClone()`, because it keeps cycles, shared references, `Date`, `Map`, `Set`, `RegExp`, buffers, `BigInt`, `Error`, `undefined`, `NaN`, `-0` and holes. Use `transfer` to move a buffer without a byte copy.
2. Do not clone functions, symbol values, DOM nodes, live browser objects (storage, `FormData`, `Headers`), promises, weak collections or any `Proxy`, such as a reactive store, because it throws `DataCloneError`. Prototypes, private fields and descriptors are lost.
3. Keep the JSON round trip if a caller needs its changes: dates to strings, `toJSON`, replacer filter, removal of `undefined`, broken shared references.
4. Use `toSorted()`, `toReversed()`, `toSpliced()` and `with()` in place of clone and mutate, because the source stays. Convert a string, `Set`, `NodeList` or iterator first. Holes become `undefined`. Typed arrays sort by number and have no `toSpliced()`.
5. Use `findLast()` and `findLastIndex()` (-1 on a miss), and check old reverse arithmetic, because the callback gets the forward index.
6. Group with `Object.groupBy()` for string or symbol keys and `Map.groupBy()` for other keys, so key types stay. The object has a `null` prototype, so test with `Object.hasOwn()` or `??`. Keep `reduce` for sums, counts, changed elements or preset empty groups.
7. Use `Promise.withResolvers()` only if resolve and reject must leave the executor. Wrap setup code, because a throw outside an executor does not reject the promise.
8. Limit time with `AbortSignal.timeout(ms)` and combine with `AbortSignal.any()`. Tell `TimeoutError` from `AbortError`. A missing or negative delay throws, and a Node process can exit first. Keep manual timers if activity resets them or the reason is custom.
9. Wrap errors with `cause`, and pass options to `super` in a subclass, to keep the origin. Keep the inner message if callers match it. Never send a cause chain to a client, because it leaks internals.
10. Parse queries with `new URL(u).searchParams` or `URLSearchParams`. Encode a real plus as `%2B`, because `+` becomes a space. `get` gives the first duplicate, `Object.fromEntries` the last, `getAll` all. Bad escapes do not throw, brackets have no meaning. Cut `#` first, and do not use it for cookies.
11. Decode chunks with 1 `TextDecoder` and `stream: true`, then 1 last `decode()` to flush, or split characters break. `fatal: true` throws `TypeError`, `ignoreBOM: true` keeps the mark, `latin1` means `windows-1252`. For `btoa`, build the 1-byte string in chunks, because decoded text makes it throw.
12. Clear or replace children with `replaceChildren()`, because it makes 1 mutation record and works with Trusted Types. A string becomes text. Text and comment nodes go too. For a `template`, call it on `content`. A live collection moves its nodes.
13. Make events with `Event` or `CustomEvent` and set `bubbles`, `cancelable` and `composed`, because they default to false. `createEvent` and `init*` are deprecated.

Example:

```js
export async function getJSON(url, { signal, ms = 8000 } = {}) {
  const timeout = AbortSignal.timeout(ms);
  const combined = signal ? AbortSignal.any([signal, timeout]) : timeout;
  try {
    const response = await fetch(url, { signal: combined });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    return await response.json();
  } catch (error) {
    if (error.name === 'TimeoutError') throw new Error(`no answer in ${ms} ms`, { cause: error });
    throw error;
  }
}
```
Fallback: test each method with `typeof` or `in`, for example `typeof AbortSignal.any === 'function'`. An isolated Node `vm` context has no `structuredClone` unless the host gives it.
Support: no Baseline data given, as of 2026-11. Check each method for your target browsers.
See also: `security/sanitize-untrusted-html`, `js/calculate-event-differentials`, `js/capture-location-agnostic-data`, `js/coordinate-global-events`, `js/sort-high-precision-timestamps`, `js/support-global-calendar-systems`

## js/calculate-event-differentials

Use when: the page shows time passed since an event or time that remains until it.
Rules:
1. Use zoned values for events in a real location, and give `zonedDateTimeISO()` the IANA zone of the event if it can differ from the user's, because clock changes depend on it.
2. Build a zoned value from separate fields by method calls (`PlainDate` to `PlainDateTime` to zoned), not joined ISO text, because joined text is easy to get wrong.
3. Set `largestUnit` for days, months or years, because the zoned default is `hour` (a day is not always 24 h). Set `smallestUnit`, for example `minute`, to remove noise.
4. Balance a raw count, such as 90 min, by `round` with `largestUnit`. Give `relativeTo` for calendar units or a clock change, because their length varies.
5. Compare with `Temporal.Duration.compare()`, with `relativeTo` if a duration has weeks, months or years, because it throws without it.
6. Test for a negative `sign` of the remaining time, because it means the event is past.
7. Show `toLocaleString()` or `Intl.DurationFormat` (`long`, `short`, `narrow`, `digital`). Use `toString()` only for machines, such as a `datetime` attribute, because it is ISO 8601.
8. For a time input use `PlainTime.toString` with `smallestUnit: 'minute'`, not a slice, because the format is then defined.
9. Do not subtract `Date` values, because they have no zone calendar arithmetic. All `Temporal` objects are immutable, so keep the result.

Example:

```js
export function remaining(event, locale) {
  const now = Temporal.Now.zonedDateTimeISO(event.timeZoneId);
  const left = now.until(event, { largestUnit: 'day', smallestUnit: 'minute' });
  return {
    past: left.sign < 0,
    text: left.toLocaleString(locale, { style: 'long' }),
    datetime: left.toString(),
  };
}

export function elapsed(event, locale) {
  const now = Temporal.Now.zonedDateTimeISO(event.timeZoneId);
  return now.since(event, { largestUnit: 'day', smallestUnit: 'minute' }).toLocaleString(locale);
}
```
Fallback: test `typeof Temporal === 'undefined'`. If true, import `temporal-polyfill` (about 15 KB compressed, bundled as its own chunk or self-hosted) before the app starts, and assign `globalThis.Temporal` from the module. Test `'DurationFormat' in Intl` separately.
Support: as of 2026-11. `Temporal`: Limited, Chrome 144, Edge 144 (2026-01), Firefox 139 (2025-05), none in Safari. `Intl.DurationFormat`: Baseline Newly available since 2025-03-04 (Chrome 129, Edge 129, Firefox 136, Safari 16.4).
See also: `js/coordinate-global-events`, `js/sort-high-precision-timestamps`

## js/capture-location-agnostic-data

Use when: a date or time must stay the same for each viewer, for example a birthday, an alarm or a card expiry.
Rules:
1. Use the type with the fewest fields: `PlainDate`, `PlainTime`, `PlainDateTime`, `PlainMonthDay` or `PlainYearMonth`. A `Date` is an instant and can show the day before in a zone west of UTC.
2. Give `calendar: 'iso8601'` when you make `PlainMonthDay` or `PlainYearMonth` from an object, and the correct calendar for other systems, so the fields are not ambiguous.
3. Convert `PlainMonthDay` with a year before arithmetic, because it has none and February changes.
4. Expect `add` with months to clamp to the last day (`overflow: 'constrain'`): 2024-01-31 plus 1 month is 2024-02-29. Use `overflow: 'reject'` to get a `RangeError`.
5. Read `year`, `month`, `day` as properties and compare with `equals()` or `compare()`, not strings or `formatToParts()`, because text depends on locale.
6. For a library that needs `Date`, attach an explicit zone, get the instant, use its epoch milliseconds. Back: instant, explicit zone, plain date. Record the zone, because another one can change the day.
7. Name zones by IANA id, because a fixed offset is wrong for part of the year.
8. Use `Instant` or `ZonedDateTime` for a real moment, such as a log or a meeting in several zones, because plain types hold no moment.

Example:

```js
export function readReminder(dateText, timeText) {
  const date = Temporal.PlainDate.from(dateText);
  const time = Temporal.PlainTime.from(timeText);
  return date.toPlainDateTime(time);
}

export function isExpired(year, month) {
  const expiry = Temporal.PlainYearMonth.from({ year, month, calendar: 'iso8601' });
  const current = Temporal.Now.plainDateISO().toPlainYearMonth();
  return Temporal.PlainYearMonth.compare(expiry, current) < 0;
}

export function toLegacyDate(plainDate, zone) {
  return new Date(plainDate.toZonedDateTime(zone).epochMilliseconds);
}

export function fromLegacyDate(date, zone) {
  return Temporal.Instant.fromEpochMilliseconds(date.getTime()).toZonedDateTimeISO(zone).toPlainDate();
}
```
Fallback: test `typeof Temporal === 'undefined'`. If true, import `temporal-polyfill` (own chunk or self-hosted) before the app starts, and assign `globalThis.Temporal`. Assign `Date.prototype.toTemporalInstant` too if the code uses it.
Support: `Temporal`: Limited as of 2026-11. Chrome 144, Edge 144 (2026-01), Firefox 139 (2025-05). None: Safari.
See also: `js/coordinate-global-events`, `js/support-global-calendar-systems`

## js/coordinate-global-events

Use when: an event at a place must show correctly in other zones and across clock changes.
Rules:
1. Store the event as a zoned date and time with the IANA zone, because a plain date-time cannot apply clock changes.
2. Parse with `disambiguation: 'reject'` to warn the user, because it throws `RangeError` for a local time that does not exist or occurs 2 times, such as 2025-03-09 02:30 in `America/New_York`.
3. Use `disambiguation: 'compatible'` (the default) to continue, because it selects a valid time without an error.
4. Convert with `withTimeZone()`, because the moment stays the same.
5. Show with `toLocaleString()` and hour and minute options, not hand padding, because the format depends on locale.

Example:

```js
export function readEvent(localText, timeZone) {
  const plain = Temporal.PlainDateTime.from(localText);
  const fields = { year: plain.year, month: plain.month, day: plain.day, hour: plain.hour, minute: plain.minute, timeZone };
  let conflict = false;
  try {
    Temporal.ZonedDateTime.from(fields, { disambiguation: 'reject' });
  } catch (error) {
    if (!(error instanceof RangeError)) throw error;
    conflict = true;
  }
  return { conflict, event: Temporal.ZonedDateTime.from(fields, { disambiguation: 'compatible' }) };
}

export const showFor = (event, viewerZone, locale) =>
  event.withTimeZone(viewerZone).toLocaleString(locale, { hour: 'numeric', minute: '2-digit' });
```
Fallback: test `typeof Temporal === 'undefined'`. If true, import `temporal-polyfill` (own chunk or self-hosted) before the app starts, and assign `globalThis.Temporal` from the module.
Support: `Temporal`: Limited as of 2026-11. Chrome 144, Edge 144 (2026-01), Firefox 139 (2025-05). None: Safari.
See also: `js/capture-location-agnostic-data`, `js/calculate-event-differentials`

## js/sort-high-precision-timestamps

Use when: a log or trace view orders events whose timestamps have microseconds or nanoseconds.
Rules:
1. Parse the source string with `Temporal.Instant.from()`, because `Date` keeps milliseconds only and events collide.
2. Keep the timestamp of the source, because `Temporal.Now.instant()` in a browser has reduced precision. For local intervals use `performance.now()` or marks.
3. Sort a copy with `Temporal.Instant.compare` and test equality with `equals()`, because operators do not order objects.
4. Order only timestamps from 1 clock, because clocks differ.
5. Get intervals by `since()` and show them with `toLocaleString()`, so that units are clear.
6. Do not use `total('nanoseconds')` for long spans, because a number is not exact after about 104 days. A subtraction of `epochNanoseconds` is exact but has no units.
7. Send with `toString()` (UTC with `Z`). For a wall clock, convert by `toZonedDateTimeISO` with an explicit zone, so that readers agree.

Example:

```js
export function timeline(records, locale) {
  const sorted = records
    .map((record) => ({ ...record, at: Temporal.Instant.from(record.timestamp) }))
    .sort((a, b) => Temporal.Instant.compare(a.at, b.at));
  return sorted.map((record, i) => ({
    ...record,
    gap: i === 0 ? '' : record.at.since(sorted[i - 1].at).toLocaleString(locale),
  }));
}
```
Fallback: test `typeof Temporal === 'undefined'`. If true, import `temporal-polyfill` (own chunk or self-hosted) before the app starts, and assign `globalThis.Temporal` from the module.
Support: `Temporal`: Limited as of 2026-11. Chrome 144, Edge 144 (2026-01), Firefox 139 (2025-05). None: Safari.
See also: `js/calculate-event-differentials`, `js/core-language-apis`

## js/support-global-calendar-systems

Use when: dates must use a calendar that is not Gregorian, for example Hebrew, Chinese, Islamic or Japanese.
Rules:
1. Test that the id is in `Intl.supportedValuesOf('calendar')` and catch an error of that call, because support differs.
2. Set the calendar with `withCalendar()` before arithmetic, because months depend on it.
3. Identify a month by `monthCode` in calendars with leap months, because the number moves in a leap year.
4. Loop to `monthsInYear` and `daysInMonth`, because the last month is not always 12 and a leap year (`inLeapYear`) can add a month.
5. Compare with `PlainDate.compare()`, not field by field, because field order differs.
6. Show with `toLocaleString()` and `-u-ca-` in the locale, and add `era` for calendars with eras, or the year is ambiguous.
7. Treat calendars that depend on observation, such as some Islamic variants, as approximations. Ask an expert or use a special library for religious or legal dates.

Example:

```js
export function hasCalendar(id) {
  try {
    return Intl.supportedValuesOf('calendar').includes(id);
  } catch {
    return false;
  }
}

export function yearMonths(isoDate, id, language) {
  const calendar = hasCalendar(id) ? id : 'iso8601';
  const date = isoDate.withCalendar(calendar);
  const months = [];
  for (let month = 1; month <= date.monthsInYear; month += 1) {
    const first = date.with({ month, day: 1 });
    months.push({ code: first.monthCode, days: first.daysInMonth });
  }
  const text = date.toLocaleString(`${language}-u-ca-${date.calendarId}`, { year: 'numeric', month: 'long', day: 'numeric', era: 'short' });
  return { text, months, fallback: calendar !== id };
}
```
Fallback: test `Intl.supportedValuesOf('calendar')`. If the calendar is absent, use ISO 8601 and tell the user or the log. Test `typeof Temporal === 'undefined'`; if true, import `temporal-polyfill` (own chunk or self-hosted) first and assign `globalThis.Temporal`.
Support: `Temporal`: Limited as of 2026-11. Chrome 144, Edge 144 (2026-01), Firefox 139 (2025-05). None: Safari. No date given for `Intl.supportedValuesOf()`.
See also: `js/capture-location-agnostic-data`
