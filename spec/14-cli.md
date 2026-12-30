# 14 — Command line

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance:
`acceptance/sanity.yaml` (SN-01…SN-08) plus the CLI cases in indexer, librarian,
sheets, recall, evals, locking, sync and switches (MO-01…MO-05). Conventions and error kinds: 05 §0.

This file covers `enigma-mcp`. Every maintenance command is a subcommand;
without a subcommand it is the MCP server. The second program, `enigma-night`,
is described in 20, 21, 27, 36 and 37.

---

## 1. Global rules

| Topic | Rule |
|---|---|
| no subcommand | Run the stdio MCP server (01, 02). Closing stdin ends it with exit 0. |
| `--version`, `-V` | Print `enigma-mcp {VERSION}` + LF to stdout, nothing to stderr, exit 0. VERSION is the Cargo.toml package version (today `enigma-mcp 2.1.1`). Never reads the environment, loads the model, opens a vault or creates a state dir. |
| `--help`, `-h` | Print usage to stdout naming the binary and every subcommand of §2; exit 0. Each subcommand also accepts `--help`. |
| usage errors | Unknown subcommand or flag, missing or malformed argument (except the missing VAULT of `index-nightly` and `install-conventions`, which exit 1 as written in §2), or a rule below marked *usage error*: usage text on stderr ending with the line `enigma-mcp {subcommand}: error: {message}` (`enigma-mcp: error: …` at top level), nothing on stdout, exit 2. The usage text itself is not normative; the message is where this spec writes it. |
| other failures | Unless a subcommand says otherwise, an error ends the command with stderr `error: {Kind}: {message}` + LF (kind display name of 00 §5) and exit 1. |
| output | stdout and stderr are UTF-8 on every platform (also on legacy-codepage consoles); lines end with LF. JSON output is File JSON (16 §3) unless stated. |
| locks | Taken as listed in 03 §10; a busy lock is LockBusy (exit 1). |
| vault argument | A positional VAULT is used as given; a vault root that does not exist fails with the VaultError of 03 §1 (exit 1) unless the subcommand says otherwise. |

## 2. Subcommands

### index

`enigma-mcp index VAULT [--backend NAME] [--batch N] [--force] [--retry-failures] [--rebuild-only] [--changed-today]`

Always under the caretaker lock. `--rebuild-only`: rebuild graph.db from the
markdown (no LLM) and print compact File JSON `{"rebuilt": true, "db": "<db path>"}`
+ LF. Otherwise run one indexer batch (06 §4; batch default 25, embeddings
precomputed) with the extraction extractor for `--backend` (else, under `lite`,
`ENIGMA_EXTRACTOR`; under `full` with neither a flag nor a lane, no call: 27 §2) and print the counts as indented File JSON + LF. Exit 0.
`--backend` accepts any string when the arguments are parsed; the name is
checked when the extractor is created, so an unknown backend is stderr
`error: ExtractorError: Unknown backend: {name}` + LF, exit 1 (not a usage
error). With the switch `extractor_lane` set (27 §2) the lanes decide who
reads a note, so `--backend` and `ENIGMA_EXTRACTOR` choose nothing; a
`--backend` name is still checked.
A note that fails is not a command error: a missing extractor CLI
(`{backend} CLI not found on PATH`), a note that is not valid UTF-8 or cannot
be read, or any other per-note error is recorded in the manifest (06 §4,
§5.4), and the command still prints the counts and exits 0. Only the run
errors listed in 06 §4 exit 1.

### consolidate

`enigma-mcp consolidate VAULT [--backend NAME] [--apply]`

07 §5 with the consolidation extractor; `--backend` is checked as for `index`
(unknown → ExtractorError, exit 1). With `extractor_lane` recorded the lane
decides the backend, not `--backend`; a judge that may not be built (27 §2)
is `error: ExtractorError: …`, exit 1, before the store is read. Dry run by
default (no lock); `--apply` takes the caretaker lock and applies merges.
Prints the result as indented File JSON + LF; exit 0. A counted judge that
stops at a cap or a resting lane (27 §2) is not an error: the result has
`stopped` and `waiting_batches`, and the exit is 0.

### organize

`enigma-mcp organize VAULT [--dry-run]`

Organizer sweep (09 §3), applying unless `--dry-run`; the caretaker lock is
taken unless `--dry-run`. Prints the report as indented File JSON + LF; exit 0.

### librarian

`enigma-mcp librarian VAULT [--dry-run] [--max-moves N] [--auto-cleanup] [--confirm-first-run]`

1. `--max-moves` < 0 → usage error `--max-moves must be >= 0`. Without it the command has no cap of its own; the
   scheduled job of 15 passes `--max-moves 0`, as the night does (17 §3.2).
2. Not `--dry-run`, not `--confirm-first-run`, and no Librarian state file in
   the vault's state dir → usage error
   `no Librarian sweep has run on this vault yet. Run it with --dry-run, review the report, then run once by hand with --confirm-first-run --max-moves 0 before scheduling it.`
   Nothing is written (not even `Claude/Librarian.md`).
3. Run the sweep (08 §5) under the caretaker lock unless `--dry-run`;
   `--auto-cleanup` forces auto-cleanup on, otherwise `ENIGMA_AUTO_CLEANUP`
   decides.
4. `--dry-run`: print the report section (08 §7.1, stamped with the time of
   printing; its last line ends with LF), then one more LF, so a blank line
   separates it from the JSON. Then, in both modes, print the result as
   indented File JSON + LF.
5. Exit 1 when the result's errors map is non-empty, else 0.

### cleanup

`enigma-mcp cleanup VAULT [--apply-repairs [--force]] [--apply-retirements [--paths P …]]`

12 §9. Report-only by default; `--apply-repairs` wins over
`--apply-retirements`; `--force` lifts the mass-deletion guard; `--paths` with no
values retires nothing. Exit 0.

### sheets

`enigma-mcp sheets VAULT --check`

`--check` is required (usage error without it). Prints the 10 §9 report as
indented File JSON with non-ASCII characters written literally (16 §3.5) + LF. Exit 0 when
clean, 1 otherwise. A duplicate sheet name is SheetError (exit 1).

### search

`enigma-mcp search --vault V QUERY [--limit N]`: one call of the tool `search_brain`, printed as the tool returns it
(38 §3). `--limit` is 5 when it is not given. Exit 0; exit 1 with the tool's error line when the tool fails.

### recall

`enigma-mcp recall --vault V [--context] [--project P] [--budget N]`

11 §5. `--vault` is required and `--budget` must be an integer (default 2000);
only those argument errors exit 2. With `--context` prints the context block
with no trailing newline; without it prints nothing. Every runtime error
(including a missing vault) is swallowed: empty stdout, exit 0.

### evals

`enigma-mcp evals [--vault V] [--golden G] [--live] [--json] [--no-history] [--init-live]`

13. `--live` / `--init-live` use `ENIGMA_VAULT_PATH` and `Claude/Evals.md` (taking
precedence over `--vault` / `--golden`); without the variable →
`--live/--init-live require ENIGMA_VAULT_PATH`. Defaults: the fixture vault
and golden set (13 §1). `--init-live` prints `created: {path}` or
`already exists: {path}` + LF, exit 0. Otherwise prints the table + LF (or the
JSON + LF with `--json`), appends history unless `--no-history` (a failure is
the 13 §6.3 warning), exit 0. EvalConfigError or VaultError → stderr
`error: {message}` + LF, exit 2.

### index-nightly

`enigma-mcp index-nightly VAULT [STATE_DIR]` — 15 §9. No VAULT argument → stderr
`usage: enigma-mcp index-nightly <vault> [state-dir]` + LF, nothing on stdout,
exit 1 (not a usage error). Otherwise exits 0, 1 or 2 as stated there.

### install-conventions

`enigma-mcp install-conventions VAULT` — 15 §2. No argument → stderr
`Usage: enigma-mcp install-conventions <vault-path>` + LF, nothing on stdout,
exit 1 (not a usage error); missing vault → exit 1.

### mcp-sync

`enigma-mcp mcp-sync [--check] [--vault V] [--manifest M] [--config C]` — 15 §6.
Exits 0, 1 (check found work, a registration failed, an unreadable config or
manifest, a manifest that is not JSON or has no `servers` list, or claude
could not be started), 2 (abort or usage) or 3 (claude CLI missing).

### skill-sync

`enigma-mcp skill-sync [--check] [--force] [--dest D]` — 15 §8. Exit 1 only for
`--check` with pending work.

### hook-sync

`enigma-mcp hook-sync [--check] [--install]` — 15 §5. Exit 0, 1 (check found
missing or drift, or malformed hook data refused with `error: InvalidData: …`)
or 2 (usage or SyncError).

### hook

`enigma-mcp hook session-start` and `enigma-mcp hook stop-nudge` — 15 §3 and §4;
`enigma-mcp hook first-touch` — 29 §3; `hook session-start --codex` — 25 §1.
All read stdin and always exit 0, whatever the input (usage errors in the
subcommand name still exit 2).

### schedule

`enigma-mcp schedule (install|uninstall|print) --job (index|librarian|night) [VAULT] [--force] [--dry-run] [--at HH:MM] [-- NIGHT_ARGS]`
— 15 §9.2, and 37 §4 for `night`, the only job that takes `--at` and NIGHT_ARGS. Exit 0; 1 for a missing vault or a failed `launchctl bootstrap`;
2 for usage errors and refusals (the other job installed, a different plist
without `--force`).

### provision

`enigma-mcp provision VAULT [--check]` — 15 §7.5. Exit 0. Without `--check` a
missing vault → `error: Vault root does not exist: {vault}`, exit 2; `--check`
never checks the vault and reports every plugin missing.

### reach

`enigma-mcp reach check [--apply]` — 25 §3. Exit 0; 3 with an alert (a block could not be put back twice, an entry missing twice, the OpenClaw gate not written); 1 for other
errors. `enigma-mcp hook session-start --codex` is the Codex form of the hook (25 §1).

### archive

`enigma-mcp archive VAULT [--apply]` — 29 §1. Exit 0; 2 when the list would pass 10%.

### shed

`enigma-mcp shed VAULT [--retract --expect FILE | --undo] [--apply]` — 24 §4. Exit 0; 2 when the retraction's
list is not the expected one, or for a bad flag combination; 1 for other errors.

### profile

`enigma-mcp profile (publish FILE|withdraw|show|proposals|tick ID|untick ID)` — 23 §2, 28 §2. Exit 0; 1 when publish was not confirmed or the
proposals cannot be read; 2 for a
file that is too long or not UTF-8, or publish without FILE.

### switch

`enigma-mcp switch [--vault V] [NAME VALUE | --restore]` — 22 §1. Exit 0; 2 for an
unknown switch, a value that is not allowed, a key the mode sets (22 §1 "Retired keys"),
a name without a value, a set on a damaged file, or `--restore` with a name (a usage error);
1 when `--restore` finds a damaged file and puts nothing back.

### mode

`enigma-mcp mode [--vault V] [full|lite]` — 22 §1; acceptance `acceptance/switches.yaml` MO-01…MO-05.
With no value it prints the mode in effect, `full` or `lite`, + LF, writes nothing and exits 0. With a value it
sets the switch `mode` as `enigma-mcp switch mode VALUE` does (the seven retired keys leave the file, every other
key stays, the good copy is written) and prints what changed, exit 0. Servers need no restart: the file is read on
every call. With `--vault` each `enigma-mcp switch` command in the printed lines carries it, `--vault {V}`, as an
absolute path and one shell word (on Windows in double quotes when it holds a space), so that a pasted line writes to the same vault's settings (MO-05).
A value other than `full` or `lite` is a usage error (exit 2). A set the switch file refuses (a
damaged file) prints `enigma-mcp mode: {reason}` on stderr, nothing on stdout, and exits 2 with nothing written.

`enigma-mcp mode lite` prints, where `{was}` is the mode before the command:
```
mode: lite (was {was})
search: words and the small model; the passage store is kept and not used
night: enigma-night embed and stages do nothing in lite
organizer and merge: the small model's vote and candidates; the Librarian's applying run moves notes, as before there were modes
cloud: with no lane or cap, waiting notes go to codex (or ENIGMA_EXTRACTOR) unsealed with no daily limit;
  enigma-mcp switch extractor_lane claude and daily_calls N limit it
next: the small model (34 MB), fetched and checked into the Hugging Face cache: enigma-mcp fetch small
```
`enigma-mcp mode full` prints:
```
mode: full (was {was})
search: words, passages and meaning from the store; until the store is built each search says why meaning was not used
next: enigma-mcp switch eg2_model PATH; enigma-mcp switch eg2_model_sha256 HEX; then enigma-night embed VAULT --attended
cloud: sealed; no lane is recorded: notes wait (enigma-mcp switch extractor_lane claude); at most {N} calls a day
```
`{N}` is the effective `daily_calls`: 60 unless one was set (27 §2). The `cloud` lines, two under `lite` and one
under `full`, are printed only when the switch `extractor_lane` is unset.

## 3. Exit code summary

| Code | Meaning |
|---|---|
| 0 | success (also: recall and hook on any runtime failure; index-nightly skips) |
| 1 | failure: an error, a librarian sweep with errors, sheets not clean, a check that found pending work, mcp-sync registration failure or read error, malformed hook data, an index-nightly round that failed, or whose lock's pid could not be written, a schedule install whose launchctl bootstrap failed, a `switch --restore` that put nothing back for a damaged file |
| 2 | usage error; schedule refusal; EvalConfigError; provision (without `--check`) on a missing vault; hook-sync SyncError; mcp-sync abort; unreadable vault in index-nightly |
| 3 | mcp-sync could not find or start the claude CLI |

## 4. Sanity case

`enigma-mcp --version` with no environment at all prints exactly
`enigma-mcp 2.1.1` + LF and exits 0 (SN-01, SN-04). It is the first check of
every build and replaces the reference's import smoke test; the handshake and
smoke call of SN-05/SN-06 replace its probe script.

### fetch

`enigma-mcp fetch [--vault V] [--to DIR] [--check] [NAME…]` — 15 §11; acceptance `acceptance/models.yaml`. It
fetches the model files of the compiled-in table (`embed`, `media`, `speech`, `small`) into `{state}/models` or DIR (`small` into the Hugging Face cache or DIR), each accepted
only when its size and SHA-256 are the table's, and prints one line per file and the `switch` lines that put a
file to use. It sets no switch. Exit 0 when every file is there and checked, 1 when one is not, 2 for an
unknown name.

### agent-check

`enigma-mcp agent-check [--vault V] [NAME]` — 27 §9; acceptance `acceptance/agents.yaml`. It runs the safety check
of the named night agent, or without a name of every agent of the recorded `extractor_lane`, and prints one line
per agent: `agents: {name} passed its safety check`, or the line of a fail or of a check that could not be made
(27 §9 steps 4 and 5). Exit 0 when every one passed, else 1; 2 with no name and no recorded lane. Each check is
one counted cloud call.
