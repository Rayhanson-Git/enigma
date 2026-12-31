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
   writing to any path listed in `.enigma-staged` (macOS `sandbox-exec`): every line that is not empty and
   not a `#` comment, the last one also when the file does not end with a line break. `/bin/ps` alone runs outside the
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
also occurs in a committed file (the files of `HEAD`) is not vault material (the vault holds files Enigma itself
installs, such as the constitution). An edit that is not committed is not public, staged or not: a rebuild
never clears a line that a commit was just refused for. Only before the first commit, when nothing is
committed yet, do the tracked files stand in.

The hook looks at what is staged (added, copied, modified, renamed) and refuses the commit, exit 1, printing one
line per finding to stderr as `commit refused: {path}: {reason}`, when:

1. `enigma.guardDir` is unset, one of the three files is missing, or `vault-hashes.txt` is empty → one line
   `commit refused: commit guard data is missing (git config enigma.guardDir)`. The guard fails closed. When
   the temporary file it reads the `deny.txt` strings from cannot be made, it refuses with the one line
   `commit refused: no temporary file could be made` and checks nothing without them.
2. a staged path contains a `deny.txt` string → reason `path names private material`;
3. a staged file's content contains a `deny.txt` string → reason `contains a private string`;
4. a staged file's SHA-256 is in `vault-hashes.txt` → reason `is a file from the vault`;
5. a line added by the commit (every `+` line after a hunk header of the staged diff, so a line that itself starts
   with `++ ` counts too), trimmed and at least 60 characters long, equals a line of `vault-lines.txt` →
   reason `a line is copied from the vault`.

Blank `deny.txt` lines are ignored. Findings never print the matched private text. No finding → exit 0, no output.
Staged content is always read as text, without diff drivers or text conversion, so a file git would call binary
is still searched. `build-guard.sh` writes each file under a temporary name and renames it when complete; a
failed build leaves the previous data in place.

## 3. Night wrapper

Configuration is a shell file named by `ENIGMA_NIGHT_CONF` (default: `night.conf` beside the scripts). It sets:

| Name | Meaning |
|---|---|
| `ENIGMA_BIN` | the installed `enigma-mcp` |
| `ENIGMA_VAULT_PATH`, `ENIGMA_STATE_DIR` | as 01. `ENIGMA_STATE_DIR` may be left unset: the scripts then derive it as the servers do (01 §4 steps 3–4), so both use one folder. A vault that cannot be resolved then → `Enigma night: cannot read the vault`, exit 2, before anything else runs |
| `NIGHT_HOME` | folder for `nightly.log` and the stamps below |
| `SNAPSHOT_ROOT` | snapshot folder: outside the vault and outside any synced folder |
| `SNAPSHOT_KEEP` | how many dated days of snapshots to keep (default 14); anything but a whole number above 0 → exit 2. Leading zeros do not change the number: `00` is zero and is refused, `014` is 14 |
| `SNAPSHOT_HOME` | folder the harness files are relative to (default `$HOME`) |
| `SNAPSHOT_FILES` | bash array of harness files to copy, relative to `SNAPSHOT_HOME` |
| `ALERT_CMD` | optional command; run with the alert text as its one argument whenever a script exits non-zero |
| `NIGHT_LOCK` | the night run's lock folder (default `/tmp/enigma-librarian.lock`) |
| `LIBRARIAN_ARGS` | bash array of extra arguments for `enigma-mcp librarian` (default `--max-moves 0`) |
| `EMBED_NIGHT` | `on` runs the embedding step (20 §5) at the end of the night run; default `on` |
| `STAGES_NIGHT` | `on` runs the stages step (20 §5) before it; default `on` |
| `ENIGMA_NIGHT_BIN` | the `enigma-night` program; default `enigma-night` in the folder of `ENIGMA_BIN`. A step that is on without an executable here → the snapshot and the sweep still run, and the night exits 6 (§3.2 step 9) |
| `EMBED_DEADLINE_MINUTES` | the step's deadline, minutes after the night run's start (default 55) |

Delivery of an alert belongs to whatever schedules the scripts (an agent harness, cron, launchd): a non-zero
exit and the text on stdout are the alert. `ALERT_CMD` is an extra for setups without such a scheduler.

### 3.1 Snapshot

`dev/night/snapshot.sh take` → prints the new snapshot's path.

0. A `SNAPSHOT_FILES` entry that is empty, a full path, or has a `..` part → exit 2 with a line that names it; nothing is made.
   A `SNAPSHOT_ROOT` that lies inside the vault or the state folder, or holds either, links followed →
   `snapshot: the snapshot folder must lie outside the vault and the state folder`, exit 2; nothing is made.
1. SNAP = `SNAPSHOT_ROOT/{YYYY-MM-DD}_{HHMMSS}` (local time). `SNAPSHOT_ROOT` is created with mode 700 when
   missing; SNAP is built as `SNAP.partial` and renamed when complete, so a folder without that suffix is whole.
2. Copied into SNAP (the vault, the state folder and each entry followed when they are links themselves): the vault as `vault/`, the state folder when it exists as `state/` (without `caretaker.lock`), and each
   existing `SNAPSHOT_FILES` entry as `harness/{entry}`. Copies are copy-on-write clones where the file system
   has them (`cp -c` on APFS), so a snapshot takes no space until files change.
3. **Credential rule.** A file is a credential file when its name, lowercased, is `auth.json`,
   `.credentials.json`, `credentials.json`, `.env`, `.netrc`, `id_rsa`, `id_ed25519`, or ends in `.pem`,
   `.key`, `.p12`, `.keychain` or `.keychain-db`, or contains `token`, `secret`, `oauth` or `password`. A
   `SNAPSHOT_FILES` entry is a credential file when any component of its path is one, and so is an entry that is a
   link when any component of the path it leads to is one, counted from the home folder, or the whole path when it
   leads outside. Such an entry, or one that
   is a folder, is not copied; `take` writes `snapshot: skipped {entry} (credential file or folder)` to stderr
   and continues. The rule covers the harness part only: the vault and the state folder are copied whole. Restoring an old login file logs the
   owner out, so none is ever copied.
4. After a successful copy, snapshots older than the newest `SNAPSHOT_KEEP` distinct dates are removed, and so
   is any leftover `*.partial`, except one whose name starts with the date of today or yesterday: another snapshot
   may still be filling it. Nothing outside `SNAPSHOT_ROOT` is ever removed.
5. Any failed copy → the partial folder is removed, stderr names the failure, exit 1.

`dev/night/snapshot.sh list` prints the whole snapshots, oldest first.

`dev/night/snapshot.sh pin SNAPSHOT` (a name printed by `list`, or `latest`) writes an empty file `PINNED`
into that snapshot and prints `pinned {name}`; unknown snapshot → `pin: no snapshot {name}`, exit 2. A pinned
snapshot is never removed by step 4, whatever its age: it is the net under something that cannot be redone,
such as the attachment sort (21). Deleting the file `PINNED` by hand un-pins it.

`dev/night/snapshot.sh restore SNAPSHOT KIND REL [--apply]` where KIND is `vault`, `state` or `harness`,
SNAPSHOT is a name printed by `list` or `latest`, and REL is a path inside that part.

1. REL empty, absolute, or containing a `..` component → `restore: bad path`, exit 2. KIND `harness` and REL
   naming a credential file → `restore: refusing credential file {REL}`, exit 2. KIND `harness` and REL a
   folder → `restore: harness files are restored one at a time`, exit 2: a snapshot holds only the listed
   files, so putting a folder back would replace an agent's whole settings folder with those few. Unknown
   snapshot or REL not in it → exit 2. REL behind a link in the snapshot is not in it; behind a link in the vault or
   the state folder → `restore: {REL} lies behind a link in the {KIND} folder; nothing was changed`, exit 2.
2. Target = REL under the vault, the state folder or `SNAPSHOT_HOME`. A target of KIND `harness` that is a link is the file it leads to, so the link stays (a link that leads nowhere gives way to the copy and is kept); one that leads to a credential file, and a snapshot that holds only the link,
   are refused as 37 §2.1 point 3 says. Without `--apply` it prints the difference
   between the snapshot copy and the target (`diff -rq` for a folder, `diff -u` for a file; `same` when none)
   and changes nothing; exit 0.
3. With `--apply`: the snapshot copy is first copied beside the target under a hidden temporary name. A copy
   that fails → `restore: cannot copy {REL} from {SNAPSHOT}; nothing was changed`, exit 1, and the target is
   what it was. Then an existing target is moved to `SNAPSHOT_ROOT/replaced/{stamp}-{pid}/{KIND}/{REL}` (nothing
   is deleted) and the copy takes its place by rename. Prints `restored {target}`.

### 3.2 Night run

`dev/night/librarian-nightly.sh`. One line per event goes to stdout and to `NIGHT_HOME/nightly.log`, prefixed
`[YYYY-MM-DD HH:MM:SS] `. Steps, in order:

1. `night-started.stamp` is written (the start time, seconds since the epoch). The run keeps its own start time
   too: a later run that rewrites the stamp, even one that then skips, never moves this run's deadlines.
2. Vault not listable → exit 2.
3. **Snapshot first** (§3.1 `take`), before any lock or skip check, so a skipped night still backs up. A failed
   snapshot is a run-level failure: no sweep runs, exit 5.
4. Lock `NIGHT_LOCK` (a folder holding `pid`). Held by a live process, or lost in a race → **skipped**, exit 3.
   A run that cannot write its own `pid` (a full disk) removes the lock again and is skipped too, exit 3: a lock
   without a pid would let a second night work beside it.
   A lock left by a process that no longer runs is taken over. A lock folder with no `pid` yet is one another
   run is making, and counts as held until it is a minute old; after that it is abandoned and taken over. At the
   end a run removes the lock only while its `pid` is the run's own. The lock is removed as its `pid` file and then
   the empty folder, never with what is in it: a folder that holds anything but `pid` is not a lock, the night
   is skipped (exit 3, `NIGHT_LOCK is not a lock folder`) and nothing in it is touched.
   A process whose command line contains `enigma-mcp index ` is running → skipped, exit 3. A skip is a failure because a
   night without a sweep must be noticed.
5. The pre-run failure records (`failures` of `manifest.json`, 06 §2) are saved to
   `NIGHT_HOME/failures.pre-run.json`, replacing any older copy. When they cannot be saved, no attempt is ever
   put back in step 7.
6. **The settings file first.** `ENIGMA_BIN switch --restore` runs once, with no input (22 §1). Only its stdout
   is read, as a whole, and it is never written to the log. It is a **finding** when it is exactly one of:

| stdout | Finding |
|---|---|
| `switches.json was damaged; the last good copy was put back` | `the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again` |
| `switches.json is damaged and there is no good copy to put back; the defaults are in use` | `the settings file is damaged and there is no good copy to put back; the defaults are in use` |
| `switches.json is damaged and could not be put back; the last good copy is in use` | `the settings file is damaged and could not be put back; the last good copy is in use` |
| `switches.json is not damaged; nothing was changed`, then the line `settings not allowed: {n}`, n a whole number above 0 | `{n} setting(s) in the settings file are not allowed and stay at their default` |

   A finding is one line of the log, and the night goes on: the sweep reads the settings as they now are.
   Any other stdout, whatever the exit code, is no finding: nothing is logged, and the night is byte for byte
   what it is without this check. So an installed binary that does not know `--restore` runs the night as
   before.
   Then `ENIGMA_BIN librarian VAULT LIBRARIAN_ARGS…` runs with `ENIGMA_EXTRACTOR` defaulting to `claude` and
   `ENIGMA_EXTRACTOR_NO_TOOLS` to `1`, which only `lite` reads (27 §2). Its output goes to the log; its last JSON object is the result.
7. Outcome, from the result's `steps.index` counts and `errors`:

| Case | Exit | Meaning |
|---|---|---|
| the binary exits non-zero, prints no result, or `errors` is not empty | 1 | sweep error |
| otherwise, an **outage** (below) | 4 | every note tried failed for a reason outside the notes |
| anything else, including some notes failing | 0 | a failing note is reported by the morning check, not by this exit code |
| exit 0 so far, and step 6 has a finding | 6 | the settings file needs attention: the alert is `Enigma night: {finding}`. The stamp of step 8 keeps the sweep's exit 0. It is decided before the stages step (20 §5) and step 9, whose own exit 6 never replaces this text. When one of them needs attention on that night (20 §5), the exit stays 6 and the alert is this text followed by `; the stages step also needs attention (see nightly.log)` or by `; the embedding step also needs attention (see nightly.log)`; when both do, by both, in the order the steps run |
| exit 0 so far, and the embedding step (step 9) reports a health failure | 6 | the embedding step needs attention; it reports each cause once (20 §4), so on a night that exits 6 by the row above, that row's alert names it |

   **Outage**, the same rule as 06 §4 step 10, read from the manifest so it also works with a binary that has
   no such rule: `processed` = 0, two or more notes have more attempts than in the pre-run records, and none
   of their error texts starts with an error kind and a colon (`IoError: …`, `DecodeError: …`: the mark of a
   fault in the note itself). For exactly those notes the pre-run record is put back (a note that had none
   loses its record), so an outage uses up no attempt; every other record is left as it is. A result that
   cannot be read at all (a missing interpreter included) is a sweep error, exit 1.
8. `night-finished.stamp` is written as one JSON object: `{"finished": epoch seconds, "exit": n, "processed": n,
   "failed": n, "benched": n, "outage": bool}` where `benched` counts `failures` entries with 3 or more
   attempts after step 7. The same line is appended to `NIGHT_HOME/night-history.jsonl`. It is written for
   every exit of steps 6–7, and not for exits 2, 3 and 5.
9. With `EMBED_NIGHT=on` and `ENIGMA_NIGHT_BIN` not an executable: the log says `embedding step: ENIGMA_NIGHT_BIN
   is not a program`, the step is not run, and a night that would exit 0 exits 6. A broken optional step never
   stops the backup or the sweep. Otherwise, with `EMBED_NIGHT=on`: the embedding step (20 §5) runs now, after the stamp, the history line and the
   sweep's result line are written, as `ENIGMA_NIGHT_BIN embed VAULT --state-dir STATE --deadline D` where D
   is the start time of step 1 plus `EMBED_DEADLINE_MINUTES`. Its output goes to `nightly.log`, followed by
   a line `embedding step rc={n}`, and then `ENIGMA_NIGHT_BIN stop VAULT --state-dir STATE` is run, whatever
   the step's exit, with one exception: after exit 3 another embedding run holds the lock (20 §4), the model
   server is that run's, and `stop` is not run. When steps 6–7 gave exit 0 and the step exits 10 to 14, this script exits 6;
   no other exit of the step changes this script's exit code. When steps 6–7 gave exit 6 for a finding of
   step 6, the exit stays 6: a step that is not a program, or that exits 10 to 14, then adds its clause to
   that alert (step 7). When they gave exit 1 or 4, the step changes neither the exit nor the alert, whatever
   step 6 found.
10. `ALERT_CMD`, when set, runs with one line of text for every non-zero exit of this script.

A scheduler that switches a job off after repeated failures is therefore only ever fed run-level failures; one
bad note can never switch the night off.

### 3.3 Morning check

`dev/night/morning-check.sh`, scheduled after the night's deadline. It calls no model. It exits 1, printing one
line per reason and then the retry command, when:

1. `night-finished.stamp` is missing or unreadable (empty, cut short, not a JSON object; the night writes it
   through a temporary file and a rename), or its `finished` time is older than `night-started.stamp`, or older than
   20 hours → `night did not finish`;
2. the stamp's `benched` is higher than the number in `NIGHT_HOME/benched.seen` (absent = 0) →
   `{n} note(s) set aside after three failed tries`. `benched.seen` is then set to the stamp's count (also when
   it is lower), so one benched note alerts exactly once;
3. the three newest lines of `NIGHT_HOME/night-history.jsonl` all have `failed` > 0 →
   `notes failed three nights running`.

The retry command printed is
`ENIGMA_VAULT_PATH=… ENIGMA_STATE_DIR=… {ENIGMA_BIN} index {vault} --retry-failures`, each value shell-quoted.
No reason → exit 0, no output. `ALERT_CMD` runs as in §3.2.

### 3.4 Windows

`dev/night/night-windows.cmd VAULT` is the night on Windows: a `cmd.exe` script that needs no PowerShell, started by
Task Scheduler, for example with
`schtasks /Create /TN "Enigma night" /SC DAILY /ST 03:30 /TR "\"C:\path\night-windows.cmd\" \"D:\Vault\""`.
It is checked out with CRLF line ends. `ENIGMA_BIN` is the full path of `enigma-mcp.exe`, from the environment or
from the `set` line at the script's top; `ENIGMA_NIGHT_BIN` defaults to `enigma-night.exe` in the same folder, and
`NIGHT_HOME` to the script's folder. One trailing `\` of VAULT is dropped; a vault at the root of a drive is not
supported. No VAULT, a VAULT that is not a folder, or no `ENIGMA_BIN` → one line in the log, exit 2, nothing run.
Otherwise, with `ENIGMA_VAULT_PATH` set to VAULT and `ENIGMA_EXTRACTOR` and `ENIGMA_EXTRACTOR_NO_TOOLS` defaulting to
`claude` and `1` as in §3.2 step 6, it runs these steps in order, each one whatever the earlier ones gave:

1. `ENIGMA_BIN switch --restore`, with no input;
2. `ENIGMA_BIN librarian VAULT --max-moves 0`;
3. `ENIGMA_NIGHT_BIN stages VAULT --attended --minutes 20`;
4. `ENIGMA_NIGHT_BIN embed VAULT --attended --minutes 45`;
5. `ENIGMA_NIGHT_BIN stop VAULT`, unless step 4's program ran and exited 3: another embedding run then holds the
   lock and the model server is that run's. (`cmd.exe` also gives 3 when the program's folder does not exist;
   the script tells the two apart by whether the program is there, and tries `stop` as before when it is not.)

The state folder is `ENIGMA_STATE_DIR` when set, else the one derived from the vault (01 §4); the model settings
come from the settings file (19 §3.1). All output goes to `NIGHT_HOME\nightly.log`, after a line
`[{date} {time}] night start` and before `[{date} {time}] night done rc={n}`, date and time as `cmd.exe` prints them.
The script exits with the exit code of the first step that failed, 0 when none did, and Task Scheduler shows it as
the task's last result. Steps 1 and 2 fail on any exit but 0; step 3 on any but 0 and 3 (another run holds the
stages, §3.2); step 4 on 10 to 14 only (§3.2 step 9); step 5 never. A program that cannot be started fails its step
with `cmd.exe`'s 9009, or 3 when its folder does not exist.

It has none of the other parts of §3.1 and §3.2: no snapshot, no night lock and no indexer check, no failure
records put back after an outage, no stamps or history, no finding of step 6 and no exit 6, no `ALERT_CMD`. Back the
vault up some other way. The first `librarian` refuses (exit 2) until the Librarian has run once by hand with
`--confirm-first-run` (14 §2). Under `lite` steps 3 and 4 run no embedding and no stage, print `lite: nothing to do` and exit 0 (20 §5; the stages step first takes pictures' words out of the transcript notes, if any were written under `full`: 27 §6).

## 4. Acceptance map

| Cases | Section |
|---|---|
| CG-01…CG-11 | §2 |
| SN-01…SN-14 | §3.1 |
| NW-01…NW-10 | §3.2 |
| NW-16…NW-21 | §3.2 step 6 |
| NW-22…NW-26 | §3.2 step 7, 20 §5 |
| MC-01…MC-05 | §3.3 |
| WN-01…WN-02 (in `sync.yaml`) | §3.4 |
