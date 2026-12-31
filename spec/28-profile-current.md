# 28 — Release V4: a profile that keeps itself current, and second ratings

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/focus.yaml` (FC cases).
Code: `src/focus.rs`, `src/bin/enigma-night.rs`, `src/main.rs`. The profile is 23 §2; stages are 27 §6.

## 1. Current focus

With the switch `profile_refresh` on and a profile published, the stage `focus` makes **one sealed call** a
night (it refuses without `seal`; it counts against the daily allowance, 27 §2). Its sources are only: notes of
`Claude/Sessions/` changed in the last 14 days, the open tasks of `Claude/Tasks.md`, and the lines of
`Claude/Decisions.md` dated in the last 14 days. Never `Claude/Inbox/`, never a clipped or derived note: a note is judged
by the place it really is at, so a link in `Claude/Sessions/` to a note elsewhere is left out. The task list and the
decision log are read only where they stand themselves, never through a link (FC-24).
The call's prompt holds the whole published profile, then these sources: the model must see the lines it may
replace (§2, 31 §5). It is the only model call Enigma makes that reads the published profile. It goes to
Claude, or with `agent_check` on to the recorded lane's agent (27 §9 step 7), and does not depend on `personal`; under `full` it is made only once a lane is recorded
(27 §2); a reply that is not JSON is asked for once more with the
same prompt (06 §5.7).
The reply's `focus` (at most 5 lines, at most 1,200 characters, cut at the last whole line) replaces the
profile's section `## Current focus` (from that heading to the next `## ` heading), or is appended as that
section when there is none. The heading is a line that reads `## Current focus`: the same text inside another
line is not the heading. Lines are those of 00 §3.2: a heading that follows a lone carriage return is a line of
its own and ends the section as any other does. Each entry is one line: an empty entry, or one holding a line break (any of 00 §3.2, as the section is read), is skipped, so
the reply can never add a section. A reply that gives no line to write (no `focus`, not a list of strings, or no
entry left) leaves the section as it is and is reported `focus: the reply held no focus; {n} new proposal(s)`;
its proposals are still kept. The section lives only in the gated personal profile.
The owner's own act stands: when the published profile is no longer the one the call was given (he withdrew
it, or published another, while the model answered), nothing is written (no proposal, no pinned reference of 31 §5, no profile), and the line is
`focus: the profile changed during the call; nothing was written`.

**Shrink guard.** A new build more than 20% shorter than the published one is refused and reported
`profile refresh refused: it would shrink by {n}%`. A new build over the profile's cap (8,500 characters, 23 §2)
is refused and reported `profile refresh refused: it would exceed 8500 characters`, so a published profile never
grows past the point where it is no longer shown. Every accepted build first keeps the old one as
`profile/history/personal-{YYYYMMDD-HHMMSS}.md` (with `-{n}` added when that name is taken, so a refresh and
the proposals applied the same night keep both earlier builds).

## 2. Proposals

The same reply may hold `proposals`: `{old, new, source}`, where `old` is a whole line of the profile, `new` its
replacement and `source` a vault path. `old` and `new` are each one non-empty line (no line break of 00 §3.2) and neither is a heading (it does
not start with `#`), so a proposal never adds, renames or moves a section. A proposal is kept in `profile/proposals.json` with an id, the section
(the nearest `## ` heading above `old`), the date and `status` `pending`, only when `source` exists and is not
in `Claude/Inbox/` and not derived (18 §1). The file is judged by the place it is
at, however the reply spelled its path. The switch `timebound_sections` (default `What he is building`,
`Current focus`) names the time-bound sections. The ledger is written whole (temporary file, mode 600 before its first byte, rename).
One that exists but cannot be read or parsed is not an empty one: it is left as it is, the focus stops before
its call, and the apply, `tick` and `untick` stop, each with a line naming the file. The ledger has one
writer at a time: the focus (from its second read of the ledger, after the model's call, to its end), the apply,
`tick` and `untick` each hold `profile/proposals.lock` from their read to their save and wait for one another,
so a tick or an untick made while the night works is never saved over by the night's older reading. `profile publish` and `profile withdraw` take the same turn, and the night reads the profile within its own (FC-23).

- A pending proposal in a time-bound section applies itself after **7 nights**: `old` is replaced by `new`
  (when `old` is still there), the old build is kept in `history/`, and one notice line is appended to
  `profile/notices.log`: `{date} updated "{new}" (source {source})`.
- When a proposal applies, its line and section are found again in the profile of that night: the first whole
  line equal to `old`, under its nearest `## ` heading. Only that line is replaced. A proposal that would take
  the profile over its cap stays as it is and the night reports `proposal {id} held: it would take the profile
  over 8500 characters`. A pending proposal whose line
  now stands outside the time-bound sections waits for a tick. A stored proposal that breaks the rules above never
  applies.
- `enigma-mcp profile untick ID` stops one; it never applies.
- A proposal in any other section (identity, rules) applies only after `enigma-mcp profile tick ID`.
- `enigma-mcp profile proposals` lists them; with a ledger that cannot be read or parsed it prints the error
  naming the file and exits 1, never an empty list (FC-25).

## 3. Second ratings

The keys stage writes the first family's value rating (27 §5). With the switch `second_rating` on, the stage
`ratings` asks the other family to rate the exchanges in the bottom 15% of those ratings, stored as key field
`value2`. With the Codex lane off (27 §2: no preflight pass), the stage does not run and reports
`second ratings: {n} wait (the Codex lane is off)`, so V5 falls back to the owner approving every archive list.
