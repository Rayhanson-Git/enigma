# 25 — Step 2: the profile reaches Codex, OpenClaw and Hermes

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/reach.yaml` (RE cases).
Code: `src/reach.rs`, `src/hooks.rs`, `dev/reach/`. Built in the step-1 binary and **not installed**: step 2 is a
harness-file change about a week after step 1, with no binary change (26).

Nothing here writes into the vault. Every block Enigma owns in a harness file sits between its own two marker
lines, so it can be found, put back and taken out without touching anything else.

---

## 1. Codex session start

`enigma-mcp hook session-start --codex` is the Codex form of the hook (switch `codex`; off → it prints
nothing). It prints the date line `Today is {YYYY-MM-DD}.`, then the health line (23 §1) when there is one, then
the personal profile only when the run is interactive: no ancestor (up to 8 levels) is a `codex` program started
with `exec` (a word `codex` or ending in `/codex`, followed later by the word `exec`), `ENIGMA_CHILD` is unset, no
`OPENCLAW*` variable is set, and `personal` is on with a published profile. Anything it cannot tell → no
profile. The budget is 23 §3. The Codex hook entry that calls it is `dev/reach/codex-hooks.example.json`; its
format is **unverified against the installed Codex**, and the owner does the trust review himself: Enigma never
writes a trust value.

## 2. Channels file

`reach.json` in the state folder lists the harness blocks and hook entries: `{"blocks": [{name, file, master,
start, end, personal, quiet_hermes}], "entries": [{name, file, marker}], "openclaw": {gate, agent, allow_files},
"hermes": {config, cron_dir}}`. An entry is a hook line Enigma added to a harness's settings (the Codex
session-start entry, the OpenClaw hook folder's `HOOK.md`); its `marker` is a text the entry holds. `file` is the harness file,
`master` the file that holds the block's text, `start`/`end` its marker lines, `personal` true for a block that carries
the personal profile. Paths are absolute. A missing or unreadable `reach.json` → the delivery check reports
`no channels file` and changes nothing.

## 3. Delivery check

`enigma-mcp reach check [--apply]`. Nothing schedules it: the night script does not run it (step 2 is not
installed), so the owner runs it by hand, and the blocks and the OpenClaw gate change only when it runs:

1. **Present.** A block is present when its file holds the start marker, then the end marker on a later line.
   The block runs from the last start marker before that end marker: the lines below a start marker whose end marker
   was lost are the owner's (RE-20).
2. **Put back.** A block that is missing, with `--apply`: the file is first copied to
   `{file}.enigma-{YYYYMMDD-HHMMSS}.bak`, then the block (start marker, master text, end marker) is appended at the
   end, through a temporary file and a rename. The report has the line `put back the Enigma block {name} in
   {file}`. A block that is present is never rewritten. A master with a line that is one of the block's own markers is
   not written, because the block could not be told apart again: it counts as a failed put-back (RE-21).
   A file that is there but cannot be read as text (not UTF-8, or no permission) is left as it is and counts as a
   failed put-back (rule 3): only a file that does not exist is started from nothing.
3. **Twice.** `reach-state.json` in the state folder counts, per block, the nights a put-back failed (the
   file could not be written, or the block is still missing after it). A count of 2 or more → exit 3 with
   `alert: the Enigma block {name} could not be put back twice`. A take-out (rule 4) that fails is counted the same
   way, and so is a block that must be out of a file that cannot be read as text, where it may still stand; its line
   is `could not take out the Enigma block {name}: {reason}` and its alert ends in `could not be taken out twice`.
   A night it works resets the count.
4. **Personal blocks** are put back only while `personal` is on and a profile is published; with `personal`
   off or the profile withdrawn they are taken out (with the same dated backup): the bytes from the start marker line through the end of the end
   marker line go, and every other byte, line endings included, stays. Hermes' personal block is
   also taken out while Hermes has a messaging platform or a scheduled job (§5).
5. **Hook entries** are checked, never written: a missing entry (its file lacks the marker) is reported as
   `the Enigma hook entry {name} is missing from {file}` and counted like a failed put-back (rule 3), because a
   settings file may hold trust values that only the owner may set. Whether Codex trusts the entry is not
   checked: Codex's trust record could not be read on this Mac (V2 status).
6. **Versions.** The report records the version line of each harness program it can run (`claude --version`,
   `codex --version`, `openclaw --version`, `hermes --version`) under `versions`.

## 4. OpenClaw

`dev/reach/openclaw/enigma-profile/` holds `HOOK.md` and `handler.js`, the one non-Rust file. On
`agent:bootstrap` the handler adds one bootstrap record (`ENIGMA-PROFILE.md`, with the profile as `content`) only
when `context.sessionKey` is exactly `agent:{agentId}:main` for the agent named in the gate file, and the gate
file says `allowed: true`. The gate file (`openclaw.gate` in `reach.json`) is written by the delivery check:
`allowed` is true only when `personal` is on, a profile is published, and the allow files (`allow_files`: JSON
files whose string values, at any depth, are sender ids) hold exactly one sender. The gate also records `allow_files` and
`read_at_ms` (the time in milliseconds, taken before the allow files are read); the handler adds nothing when
either is missing, or when an allow file cannot be read for its time or was changed at or after `read_at_ms`,
so a sender paired after the check withdraws the profile until the check is run again. The gate also records
`switches` (the path of the state folder's `switches.json`), and the handler reads that file at every bootstrap:
it adds nothing unless the file's `personal` is the string `on`, so switching `personal` off withdraws the profile
from the next session, without waiting for a check. A gate without `switches`, or a switches file that cannot be
read or parsed, gives nothing (stricter than 22 §1, which falls back to the last good copy). The gate is written through a
temporary file and a rename; when that fails the old gate file is removed (no gate → no profile) and the check
exits 3 with `alert: the OpenClaw gate …`, which says when the old file could not be removed either. Group,
scheduled, subagent and unidentified sessions have other keys and get nothing. Nothing is written into the vault.

## 5. Hermes

Hermes reads `SOUL.md`. Its personal block (a `personal` block of §2) is present only while Hermes has no
messaging platform and no scheduled job: its `config` file names none of `telegram`, `discord`, `slack`,
`whatsapp`, `signal`, `matrix`, `email` as a key with a value (the key written plain or in quotes), and its `cron_dir` holds no entry at all (hidden files such as
`.DS_Store` count too). A file that
cannot be read counts as a platform, and so do a `hermes` entry, a `config` or a `cron_dir` that `reach.json` does
not name: what was not looked at is not known to be quiet. No profile.
