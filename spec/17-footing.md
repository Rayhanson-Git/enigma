# 17 — Footing: build guards, nightly snapshot, night exit rules, morning check

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/footing.yaml` (CG, SN, NW, MC
cases). The staged-build rule of the binary itself is 01 §10.

Everything here is shell under `dev/`. It is not part of the binary and no Enigma command needs it (15, PL-02
still holds). `dev/night/` wraps an installed binary of any version, so it can protect an install before that
install's binary is replaced. A later release moves the night rules into the binary; until then these files are
the rule. All scripts are POSIX-only (bash, macOS and Linux) and use `python3 -I` for JSON.

---

## 1. Guarded test runner

`dev/staged-test.sh [COMMAND…]` (default command: `cargo test`), run from any folder.

1. `.enigma-staged` (01 §10) missing or unreadable at the repository root → stderr
   `staged-test: {path} is missing; refusing to run unguarded`, exit 2.
2. Local time from 04:15 up to but not including 06:30 → stderr
   `staged-test: no build work between 04:15 and 06:30`, exit 2.
3. `ENIGMA_VAULT_PATH` and `ENIGMA_STATE_DIR` are unset.
4. The command runs from the repository root under a system sandbox profile that allows everything except
   writing to any path listed in `.enigma-staged` (macOS `sandbox-exec`). `/bin/ps` alone runs outside the
   profile, because a sandbox cannot start a setuid program and the nightly runner reads the process list.
   The command's exit code is the runner's.

## 2. Commit guard

`dev/hooks/pre-commit`, enabled per clone with `git config core.hooksPath dev/hooks`. It keeps private vault
material out of history. GUARD is the folder named by `git config enigma.guardDir`; it lives outside every
git worktree and holds three files built by `dev/hooks/build-guard.sh VAULT_COPY GUARD`:

| File | Content |
|---|---|
| `deny.txt` | fixed strings that may never be committed, one per line: private path prefixes and names. Written by hand; `build-guard.sh` creates it empty and never overwrites it. |
| `vault-hashes.txt` | the SHA-256 of every file in the vault copy, one lowercase hex digest per line |
| `vault-lines.txt` | every distinct line of the vault copy's text files (`.md`, `.txt`, `.json`, `.yaml`, `.yml`, `.csv`, `.canvas`, `.html`) that is at least 60 bytes long after trimming, trimmed |

`build-guard.sh` runs inside the repository and leaves out what is already public there: a hash or line that
also occurs in a tracked file is not vault material (the vault holds files Enigma itself installs, such as the
constitution).

The hook looks at what is staged (added, copied, modified, renamed) and refuses the commit, exit 1, printing one
line per finding to stderr as `commit refused: {path}: {reason}`, when:

1. `enigma.guardDir` is unset or one of the three files is missing → one line
   `commit refused: commit guard data is missing (git config enigma.guardDir)`. The guard fails closed.
2. a staged path contains a `deny.txt` string → reason `path names private material`;
3. a staged file's content contains a `deny.txt` string → reason `contains a private string`;
4. a staged file's SHA-256 is in `vault-hashes.txt` → reason `is a file from the vault`;
5. a line added by the commit, trimmed and at least 60 characters long, equals a line of `vault-lines.txt` →
   reason `a line is copied from the vault`.

Blank `deny.txt` lines are ignored. Findings never print the matched private text. No finding → exit 0, no output.

## 3. Night wrapper

Configuration is a shell file named by `ENIGMA_NIGHT_CONF` (default: `night.conf` beside the scripts). It sets:

| Name | Meaning |
|---|---|
| `ENIGMA_BIN` | the installed `enigma-mcp` |
| `ENIGMA_VAULT_PATH`, `ENIGMA_STATE_DIR` | as 01 |
| `NIGHT_HOME` | folder for `nightly.log` and the stamps below |
| `SNAPSHOT_ROOT` | snapshot folder: outside the vault and outside any synced folder |
| `SNAPSHOT_KEEP` | how many dated days of snapshots to keep (default 14) |
| `SNAPSHOT_HOME` | folder the harness files are relative to (default `$HOME`) |
| `SNAPSHOT_FILES` | bash array of harness files to copy, relative to `SNAPSHOT_HOME` |
| `ALERT_CMD` | optional command; run with the alert text as its one argument whenever a script exits non-zero |
| `NIGHT_LOCK` | the night run's lock folder (default `/tmp/enigma-librarian.lock`) |
| `LIBRARIAN_ARGS` | bash array of extra arguments for `enigma-mcp librarian` (default `--max-moves 0`) |

Delivery of an alert belongs to whatever schedules the scripts (an agent harness, cron, launchd): a non-zero
exit and the text on stdout are the alert. `ALERT_CMD` is an extra for setups without such a scheduler.

### 3.1 Snapshot

`dev/night/snapshot.sh take` → prints the new snapshot's path.

1. SNAP = `SNAPSHOT_ROOT/{YYYY-MM-DD}_{HHMMSS}` (local time). `SNAPSHOT_ROOT` is created with mode 700 when
   missing; SNAP is built as `SNAP.partial` and renamed when complete, so a folder without that suffix is whole.
2. Copied into SNAP: the vault as `vault/`, the state folder when it exists as `state/` (without `caretaker.lock`), and each
   existing `SNAPSHOT_FILES` entry as `harness/{entry}`. Copies are copy-on-write clones where the file system
   has them (`cp -c` on APFS), so a snapshot takes no space until files change.
3. **Credential rule.** A file is a credential file when its name, lowercased, is `auth.json`,
   `.credentials.json`, `credentials.json`, `.env`, `.netrc`, `id_rsa`, `id_ed25519`, or ends in `.pem`,
   `.key`, `.p12`, `.keychain` or `.keychain-db`, or contains `token`, `secret`, `oauth` or `password`. A
   `SNAPSHOT_FILES` entry is a credential file when any component of its path is one. Such an entry, or one that
   is a folder, is not copied; `take` writes `snapshot: skipped {entry} (credential file or folder)` to stderr
   and continues. The rule covers the harness part only: the vault and the state folder are copied whole. Restoring an old login file logs the
   owner out, so none is ever copied.
4. After a successful copy, snapshots older than the newest `SNAPSHOT_KEEP` distinct dates are removed, and so
   is any leftover `*.partial`. Nothing outside `SNAPSHOT_ROOT` is ever removed.
5. Any failed copy → the partial folder is removed, stderr names the failure, exit 1.

`dev/night/snapshot.sh list` prints the whole snapshots, oldest first.

`dev/night/snapshot.sh restore SNAPSHOT KIND REL [--apply]` where KIND is `vault`, `state` or `harness`,
SNAPSHOT is a name printed by `list` or `latest`, and REL is a path inside that part.

1. REL empty, absolute, or containing a `..` component → `restore: bad path`, exit 2. KIND `harness` and REL
   naming a credential file → `restore: refusing credential file {REL}`, exit 2. Unknown snapshot or REL not in
   it → exit 2.
2. Target = REL under the vault, the state folder or `SNAPSHOT_HOME`. Without `--apply` it prints the difference
   between the snapshot copy and the target (`diff -rq` for a folder, `diff -u` for a file; `same` when none)
   and changes nothing; exit 0.
3. With `--apply`: an existing target is first moved to `SNAPSHOT_ROOT/replaced/{stamp}/{KIND}/{REL}` (nothing
   is deleted), then the snapshot copy is copied to the target. Prints `restored {target}`.

### 3.2 Night run

`dev/night/librarian-nightly.sh`. One line per event goes to stdout and to `NIGHT_HOME/nightly.log`, prefixed
`[YYYY-MM-DD HH:MM:SS] `. Steps, in order:

1. `night-started.stamp` is written (the start time, seconds since the epoch).
2. Vault not listable → exit 2.
3. **Snapshot first** (§3.1 `take`), before any lock or skip check, so a skipped night still backs up. A failed
   snapshot is a run-level failure: no sweep runs, exit 5.
4. Lock `NIGHT_LOCK` (a folder holding `pid`). Held by a live process, or lost in a race → **skipped**, exit 3.
   A process whose command line contains `enigma-mcp index ` is running → skipped, exit 3. A skip is a failure because a
   night without a sweep must be noticed.
5. The pre-run failure records (`failures` of `manifest.json`, 06 §2) are saved to
   `NIGHT_HOME/failures.pre-run.json`.
6. `ENIGMA_BIN librarian VAULT LIBRARIAN_ARGS…` runs with `ENIGMA_EXTRACTOR` defaulting to `claude` and
   `ENIGMA_EXTRACTOR_NO_TOOLS` to `1`. Its output goes to the log; its last JSON object is the result.
7. Outcome, from the result's `steps.index` counts and `errors`:

| Case | Exit | Meaning |
|---|---|---|
| the binary exits non-zero, prints no result, or `errors` is not empty | 1 | sweep error |
| otherwise, `processed` = 0 and `failed` ≥ 2 | 4 | **outage**: every note tried failed |
| anything else, including some notes failing | 0 | a failing note is reported by the morning check, not by this exit code |

   Whenever the result shows `processed` = 0 and `failed` ≥ 2 (exit 4, or exit 1 with those counts) the saved
   pre-run `failures` are put back into `manifest.json`, so an outage uses up no attempt of any note (06 §4:
   three attempts set a note aside for good).
8. `night-finished.stamp` is written as one JSON object: `{"finished": epoch seconds, "exit": n, "processed": n,
   "failed": n, "benched": n, "outage": bool}` where `benched` counts `failures` entries with 3 or more
   attempts after step 7. The same line is appended to `NIGHT_HOME/night-history.jsonl`. It is written for
   every exit of steps 6–7, and not for exits 2, 3 and 5.
9. `ALERT_CMD`, when set, runs with one line of text for every non-zero exit of this script.

A scheduler that switches a job off after repeated failures is therefore only ever fed run-level failures; one
bad note can never switch the night off.

### 3.3 Morning check

`dev/night/morning-check.sh`, scheduled after the night's deadline. It calls no model. It exits 1, printing one
line per reason and then the retry command, when:

1. `night-finished.stamp` is missing, or its `finished` time is older than `night-started.stamp`, or older than
   20 hours → `night did not finish`;
2. the stamp's `benched` is higher than the number in `NIGHT_HOME/benched.seen` (absent = 0) →
   `{n} note(s) set aside after three failed tries`. `benched.seen` is then set to the stamp's count (also when
   it is lower), so one benched note alerts exactly once;
3. the three newest lines of `NIGHT_HOME/night-history.jsonl` all have `failed` > 0 →
   `notes failed three nights running`.

The retry command printed is
`ENIGMA_VAULT_PATH=… ENIGMA_STATE_DIR=… {ENIGMA_BIN} index {vault} --retry-failures`, each value shell-quoted.
No reason → exit 0, no output. `ALERT_CMD` runs as in §3.2.

## 4. Acceptance map

| Cases | Section |
|---|---|
| CG-01…CG-07 | §2 |
| SN-01…SN-08 | §3.1 |
| NW-01…NW-08 | §3.2 |
| MC-01…MC-05 | §3.3 |
