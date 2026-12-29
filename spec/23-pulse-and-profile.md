# 23 — Session start: the pulse and the personal profile

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/pulse.yaml` (PU cases).
Code: `src/pulse.rs`, `src/profile.rs`, `src/hooks.rs`. Switches are 22 §1; the hook is 15 §3.

The session-start hook keeps its name and its settings entry, so turning these parts on changes no harness file.
With `pulse` and `personal` off, its output is exactly 15 §3.

---

## 1. Health line (the pulse)

With `pulse` on, the hook first prints at most one sentence when something is wrong, and nothing on a healthy
day. It reads the night's stamps in `night_home` (17 §3.2): `night-started.stamp` (seconds since the epoch) and
`night-finished.stamp` (JSON with `finished` and `exit`). The first rule that holds gives the problem:

| # | Rule | Problem |
|---|---|---|
| 1 | `night_home` is unset | none: the hook cannot tell |
| 2 | no finished stamp, or one that cannot be read | `has no record of a finished night` |
| 3 | the night started after it last finished, more than 2 hours ago | `started at {HH:MM on YYYY-MM-DD} and did not finish` |
| 4 | the last finish is more than 26 hours old | `has not finished since {YYYY-MM-DD}` |
| 5 | the last finish has an exit other than 0 | `ended with a problem on {YYYY-MM-DD} (exit {n})` |

The line is: `Enigma health: the nightly memory run {problem}; memory may be out of date (log: {night_home}/nightly.log).`
Times are local. When the night is fine and the read guards (24 §2) skipped notes in this hook's own reads, the
line is `Enigma health: {n} note(s) could not be read and were skipped; nothing was counted as deleted.`
A problem of the switch file (22 §1) adds nothing here; `enigma-mcp switch` reports it.

## 2. Personal profile

The personal tier (19 §4: at most 8,500 characters) is plain text written by the owner. It lives in the state
folder as `profile/personal.md` (mode 600), never in the vault, so it is never indexed, extracted or synced.

- **`enigma-mcp profile publish FILE`** prints how many characters FILE has, where it will be shown, and that
  the nightly focus call (28 §1) reads it while `profile_refresh` is on. It says so whatever the switches are,
  because that one can be turned on later. Then it reads one line from stdin. Only the line `publish`
  publishes; anything else changes nothing, exit 1. A file over 8,500 characters or not UTF-8 → refused, exit 2,
  before the question. A profile already published is first moved to
  `profile/replaced/personal-{YYYYMMDD-HHMMSS}.md`. The new one is written through a temporary file and a
  rename. The temporary file is written first and the published profile is copied to `replaced/`, not moved,
  so a publication that cannot be written leaves the profile published as it was.
- **`enigma-mcp profile withdraw`** moves the published profile to `profile/withdrawn/personal-{stamp}.md`
  (nothing is deleted) and prints where; with none published it says so, exit 0.
- **`enigma-mcp profile show`** prints `{published, characters, path}` and changes nothing.

### 2.1 Who gets it

The hook prints the profile only when **every** rule holds; anything it cannot tell counts as no, and the session
gets the health line only.

1. `personal` is on and a profile is published, with at most 8,500 characters.
2. `ENIGMA_CHILD` is unset or empty: Enigma's own child processes (24 §1, §5) never get it.
3. No environment variable whose name starts with `OPENCLAW` is set: a session OpenClaw launched may be a
   group chat or a scheduled job.
4. The payload's `source` is `startup`, `clear` or `compact`: a fresh context. `resume`, `fork`, a missing or
   another source → no.
5. `CLAUDE_CODE_ENTRYPOINT` is one of the switch `personal_entrypoints`, which is empty until the canary
   (26 §2) has shown each installed copy's values. The variable is undocumented and inherited.
6. Not headless: no ancestor process of the hook, up to 8 levels, is a `claude` program (a word of its command
   line is `claude` or ends in `/claude`) started with `-p` or `--print`. A headless run started inside an
   interactive session inherits its entrypoint, so rule 5 alone cannot tell. Only a complete walk counts: one
   that reads each ancestor's parent and command line until it reaches the first process (pid 1) or 8 levels.
   If the process list cannot be run, fails, or gives a line it cannot read at any level, or the hook's parent
   has already gone (its parent is the first process), the gate cannot tell → no.

7. **Rules from the canary.** The switches `personal_require` and `personal_deny` hold items `NAME` or
   `NAME=VALUE`: every `require` item must hold (the variable is set, or set to that value) and no `deny` item
   may; for a `deny` item without a value, a variable that is set and empty is set. The switch `personal_deny_ancestors` holds program names: an ancestor whose first or second word is that name
   or ends in `/{name}` says no: the second word is the program an interpreter runs (`/bin/bash /x/launcher`,
   `node worker`), and an argument in that place can only withhold the profile, never show it. They let the owner act on what the canaries show (26 §2), for example a Desktop
   session started by a scheduled task, without another binary swap. All three are empty by default.

The block is the profile text followed by the line `[enigma: end of personal profile]`.

## 3. Budget and order

**19 §4 is normative with this section.** The hook prints, in this order, separated by one blank line: the
health line, the recall block (15 §3), the personal profile. Together they stay within **9,500 characters**
(Unicode characters, not bytes), under the 10,000 a harness shows inline:

- the health line is never cut;
- the profile is printed whole or not at all (it is at most 8,500, so beside one health line it always fits);
- a repository brief (29 §3) comes after the profile and is cut to what the health line and the profile leave
  (at most 1,200; left out under 200);
- the recall block gets what is left; over that it is cut at its last complete line and ends with the line
  `[enigma: recall cut to fit]`; with less than 200 characters left it is left out.
