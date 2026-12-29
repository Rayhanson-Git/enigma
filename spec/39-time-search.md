# 39 — Time search: a question that names a time

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/time.yaml` (TS and TL cases).
Code: `src/time_phrase.rs`, `src/time_search.rs`, `src/lane.rs` (`time_lane`), `src/search.rs`. Switch: `time_search`
(`on`, `off`, `boosts`; on by default, off under `lite`: 22 §1).

## 1. Reading the time phrase

**read(question, today)** gives one **window**, or nothing. A window is a first day and a last day, both inside
it, and the words it was read from. `today` is the day of the question on the user's own clock; the function reads
no clock and no file, so the same question on the same day always gives the same window. It uses no model. It
reads English.

1. **The phrases.** Weeks run Monday to Sunday. No window runs past today.

   | Phrase | First day to last day |
   |---|---|
   | `today`; `yesterday` | today; the day before |
   | `this week`, `this month`, `this year` | the first day of the week, month or year that holds today, to today |
   | `last week`, `last month`, `last year` | the whole week, month or year before that one |
   | `last weekend` | the Saturday and Sunday of last week |
   | `{N} days ago` | that one day |
   | `{N} weeks ago`, `{N} months ago` | the whole week or month that lies N before the one that holds today |
   | `in {month}` | the latest such month that has begun, whole, or to today when it is this month |
   | `{month} {year}`, with or without `in` before it and a comma or `of` between | that month, to today when it is this month; nothing when it has not begun |
   | `since Monday` | the last Monday before today, to today: on a Monday, the one a week earlier |

2. **How it may be written.** Capital letters do not matter. `{N}` is a number from 1 to 99 or a word from `one` to
   `twelve`; `a` and `an` are 1, `a couple` and `a couple of` are 2, `a few` is 3. The unit may be singular or
   plural. A `{month}` is its full English name and a `{year}` four digits. A phrase stands as words of its own: it
   is not read inside a longer word, a path, a file name or an address (`today.md`, `last-week`, `#yesterday`); an
   `'s` after it and `mid-` before a month (`in mid-March`) are allowed.
3. **An open end gives no window.** A question in which a phrase stands after `before`, `after`, `since` (but in
   `since Monday`), `until`, `till`, `up to` or `prior to`, or in front of `onward` or `onwards`, has no window; so
   has `{N} ... ago` after `more than`, `less than`, `over`, `under`, `at least` or `at most`. Words that only place
   the phrase may stand between: `the`, `very`, `about`, `around`, `roughly`, `exactly`, `just`, `back`, `sometime`,
   `early`, `mid`, `late`, and `start of`, `beginning of`, `middle of`, `end of`.
4. **Not a phrase.** Nothing is read from
   - words inside quotation marks, single, double or low, or backticks. An apostrophe opens none after a letter or
     before a number;
   - a unit that is part of a name or a larger thing: `last` or `this` with its unit before `of` (`the last week of
     term`), and `last` with its unit after `the`, `my`, `your`, `his`, `her`, `its`, `our` or `their` (`over the
     last month` is not a calendar month);
   - part of a longer number or time: `half a month ago`, `twenty one days ago`, `2 or 3 weeks ago`, `2 weeks and 3
     days ago`, and a phrase beside `{N} years ago` (`a year ago today`);
   - the end of a range: after `from ... to` or `through` and `between ... and`, and a phrase after `from` or `between`
     that such a word follows (`from Monday to today`, `between last week and Friday`);
   - a month beside another month or a second year (`in March or April 2026`, `in March 2025 or 2026`);
   - a day of a month, for the whole month would be wrong, whether the day exists or not: `in March 15`, `3 March
     2026`, `the third of March 2026`, `31 February 2026`, `since Monday the 7th`;
   - a month's name in any other place (`May I`, `march on`), and `in {month}` before `next` or `of next`;
   - any other phrase of time (`next week`, `this weekend`, `last Monday`, `a year ago`).
5. **One window.** Phrases that give the same days are one. Phrases that give different days give nothing: a wrong
   window is worse than none. A phrase that is not read (rule 4) does not count against one that is.

**Known limits.** A name is known only by the forms of rule 4: `USA Today` is read as today. `'my parents' visit last
week'` in single quotation marks ends at the apostrophe. A phrase in another language is not read.

*Decided by the owner on 27 Dec 2026: what the phrases mean (rules 1 and 2, and what is one-sided in rule 3).
Rules 4 and 5 are the builder's, all on the side of no window.*

## 2. When a search uses the time

`search_brain` reads the question (§1) when `time_search` is not `off`, no `after` and no `before` is given, and the
search is one over notes alone: no `scope`, or note kinds (22 §5 step 5) without a media kind beside them, and not
`documents` alone. An explicit date always wins and behaves as if this file did not exist. The window needs the passage
lane (22 §2): where that lane is not `on` or was not used, and so under Lite, where it is off by default, the search is the
one without this file. Without a window every result is, byte for byte, the result with
the switch off. `today` is the local day; the variable `ENIGMA_TODAY` (`YYYY-MM-DD`) puts another day in its place, for
measuring on a copy, and one that is no date counts as unset.

The window is no filter. It adds a lane (§3) and, with `boosts`, moves results that are close already (§4). It leaves on
what an explicit date turns off: search keys, documents and picture text. A window in which nothing is dated adds no
lane, so with `on` it changes no result.

**What the hit says.** The first note among the hits (the one a notice goes on, 32 §6 step 3) has `window`: the words read and the days, `last week: 2026-12-07 to
2026-12-13`. A hit the lane found has `time` in its `why`, and its first anchor is the exchange, inside the window,
that placed it; its excerpt is that exchange's (22 §5 step 3), and at most two of its other anchors follow.

## 3. The time lane

**time_lane(rows, window)** ranks what is dated inside the window by meaning and spreads it over the window.

1. **Rows.** The passage rows a plain search may score (22 §2 step 3; no key, media, document or picture-text row, no
   archived exchange, only candidates' rows), of notes as the night read them, whose date lies in the window and whose
   score is above zero. An exchange has its own date; a chat's title (`head`) has the note's and is no exchange, so it
   is left out. A date of a month or a year only (`2026-03`, `2026`) lies in the
   window when all of it does; a row without a date lies in none. A transcript's row is its conversation's (36 §2.2).
2. **Slices.** The window is cut into 8 equal slices of time: day `d` of `n`, from 0, is in slice `8d / n`, whole; a month
   or a year stands at its middle day, rounded down. In
   each slice a conversation or note stands once, with its best row, best score first, then by path.
3. **Rounds.** First the best of every slice, then the second of every slice, and so on; inside a round by score, then by
   path. A note already taken is passed over. The lane holds 50.

It is fused like any lane, with weight 1 (04 §7 step 8), after the others.

## 4. The boosts

**Not used.** They missed their mark, so `on` leaves them out and only `boosts` applies them. *Measured 27 Dec 2026 on a copy
of a real vault, 66 questions that name a time, written by someone who saw no result: without this file 30 first, 47 in
the top 3 and 63 in the top 10; the lane alone 52, 65 and 66; the lane with the boosts 51, 63 and 66. Of 1,130 other
questions, 2 hold a time word of an old conversation: the lane leaves them as they are, the boosts push their answers from
place 1 to 5 and from 6 to 9. In a window some months old the recency also works against the window.* They are kept for
the reranker.

The first 50 fused notes, before documents and pictures are put between them, are ordered anew.

1. **Base.** The note at place `i` of `n`, from 0, has `1.0 - 0.9 i / (n - 1)`; a single note has 1.0.
2. **Its day.** A note's date is the window's (22 §5 step 2), read without its archived exchanges. A chat has the date of its turn nearest to the middle of the
   window. A date of a month or a year only is a period.
3. **Closeness,** `1 + 0.2 (c - 0.5)`: inside the window of `n` days `c` is `1 - x / n`, `x` being the days
   from its middle; outside it is 0. A period counts as its middle when all of it lies inside, else as outside.
4. **Recency,** `1 + 0.2 (r - 0.5)`: `r` falls evenly from 1 today to 0 after 365 days, never below 0.1. A period is
   aged from its last day, and its recency is never above 1.
5. A note without a date has 1 for both. The notes are sorted by the product of the three, equal ones in the order they
   had. They keep the row of scores the fusion gave: the first has the first score, and so on, so documents and pictures
   are placed as before (32 §6, 33 §5).
