# 37 — The night in the program

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/night_program.yaml` (NP cases).
Code: `src/night.rs`.

The night of 17 §3 is a set of shell scripts with a Python helper: it runs where bash and Python are, and it is
set up by editing a file. This file moves the night into the program, piece by piece, so that it can be
scheduled on macOS, Linux and Windows from an installed copy with no file edited by hand (the first run,
roadmap item 2). The scripts of 17 §3 stay as they are and keep their own cases; where this file says "as 17",
the program does what the script does, and a case compares the two.

## 1. The night's records

What the night writes down about itself, and what the morning check reads, is the same in the program as in
the scripts: the same files in NIGHT_HOME, the same fields, so a night run by one and checked by the other
agrees.

1. **The sweep's result** (17 §3.2 step 7). From the sweep's whole output, without its control characters
   (U+0000 to U+0008, U+000B, U+000C, U+000E to U+001F): the JSON value that starts at the output's first
   character when that is `{`, else at the last line that is exactly `{`, else at the start. It must be an
   object whose `steps` is an object. `index` is `steps.index`, or nothing when that is null, false, zero or
   empty. The result is `processed` and `failed` of `index` as whole numbers (0 when the key is missing; a
   number is cut to its whole part, a text of digits is read, true is 1), and whether `errors` holds anything.
   Anything else, a key that is null included, is **unparsed**: the night then counts no note as processed and
   one error.
2. **The pre-run failure records** (17 §3.2 step 5): the `failures` of `manifest.json`, an object, empty when
   the manifest or the key is missing. A manifest that cannot be read saves nothing.
3. **An outage** (17 §3.2 step 7). With no pre-run file there is none. A record's tries are its `attempts`, 1
   when it has none or is not an object, 0 when there is no record. The notes **tried** in this run are those
   with more tries now than before. It is an outage when two or more were tried and no tried note's error (its
   `error`, or the record itself when it is not an object) starts with `VaultError`, `NoteExists`, `LockBusy`,
   `ProtectedLink`, `SheetError`, `InvalidArgument`, `DecodeError`, `InvalidData`, `IoError`, `NotFound` or
   `Internal` and then `: `. Then the manifest is read again and written back through a temporary file and a
   rename with every tried note's record replaced by its pre-run record, or removed when it had none; every
   other record and every other key stays as it is. A file that cannot be read as JSON is no outage and
   changes nothing.
4. **The stamp** (17 §3.2 step 8): `night-finished.stamp`, one line
   `{"finished": N, "exit": N, "processed": N, "failed": N, "benched": N, "outage": B}` with those spaces,
   written through a temporary file and a rename, and the same line appended to `night-history.jsonl`.
   `benched` counts the `failures` records that are objects with 3 or more `attempts` (1 when it has none).
5. **The morning check's reasons** (17 §3.3), in this order, each at most once:
   - `night did not finish`: the finished stamp is missing, is not a JSON object, has a `finished` time before
     the time in `night-started.stamp` (0 when that file is missing or holds no number), or one more than 20
     hours old;
   - `{n} note(s) set aside after three failed tries`: only with a finished stamp; n is its `benched` minus the
     number in `benched.seen` (0 when missing or no number), when above 0. `benched.seen` is then written with
     the stamp's `benched`, also when that is lower;
   - `notes failed three nights running`: the last three lines of `night-history.jsonl` are three JSON objects
     and each has `failed` above 0. A line that is no JSON makes this reason impossible that morning.

   No reason: the check passes.

## 2. The snapshot

The backup the night takes before anything else (17 §3.1), as commands of `enigma-night`:

- `enigma-night snapshot take VAULT [--state-dir DIR] [--root ROOT] [--keep N] [--home HOME] [--file ENTRY]…`
- `enigma-night snapshot list [--root ROOT]`
- `enigma-night snapshot pin NAME [--root ROOT]`

They do what `dev/night/snapshot.sh take`, `list` and `pin` do, with what `night.conf` named given as
arguments, so that nothing is edited by hand:

| `night.conf` | Argument | Without it |
|---|---|---|
| `ENIGMA_VAULT_PATH` | VAULT | required |
| `ENIGMA_STATE_DIR` | `--state-dir` | the state folder of 01 §4 |
| `SNAPSHOT_ROOT` | `--root` | `{HOME}/.enigma-snapshots` |
| `SNAPSHOT_KEEP` | `--keep` | 14 |
| `SNAPSHOT_HOME` | `--home` | HOME (01 §2) |
| `SNAPSHOT_FILES` | `--file`, once for each entry | `.claude/settings.json`, `.claude/CLAUDE.md`, `.codex/AGENTS.md`, `.codex/hooks.json`, `.codex/config.toml` |

The names, the `.partial` folder, the credential rule, the lines on standard output and standard error and the
exit codes are those of 17 §3.1: `take` prints the new snapshot's path, a skipped entry is
`snapshot: skipped {entry} (credential file or folder)`, a failed copy removes the partial folder and exits 1.
The program differs from the script in these points, each on purpose:

1. **The fetched models are not copied.** The folder `models` of the state folder is left out, as
   `caretaker.lock` is: the fetch (15 §11) puts gigabytes there, and it can fetch them again.
2. **Refused before anything is written** (exit 2): `--keep 0` →
   `snapshot: --keep must be a whole number above 0`; a ROOT that lies inside the vault or the state folder,
   or that holds either → `snapshot: the snapshot folder must lie outside the vault and the state folder` (all three as
   full paths, their links followed); an ENTRY that is empty, a full path, or has a `..` part →
   `snapshot: --file must be a path under the home folder, such as .claude/settings.json: {entry}`. Joined to a folder a
   full path is itself, so the copy would empty the very file it is to save. The script refuses such a ROOT with the
   same words. `schedule install --job night` (§4) refuses `--keep 0` and such an ENTRY with the same words.
3. **Links.** VAULT and DIR themselves are followed: a snapshot of a vault named through a link holds the vault. So
   is an ENTRY, the script's too: an agent's settings file is often a link into a dotfiles folder, and the snapshot holds what it
   leads to (nothing, with the `skipped` line, when that is a credential file by the same rule, its folders included; the same line with the reason when the
   ENTRY cannot be reached, and the snapshot goes on). A symbolic link in the vault or the state folder is copied as a link and never followed (on Windows it is left out). The
   pruning looks only at the entries of ROOT whose name is a snapshot's (`{YYYY-MM-DD}_{HHMMSS}`) or ends in
   `.partial` (those of today and yesterday are left, 17 §3.1 step 4); one of them that is a link is removed as a link, and what it points to is never touched.
4. **Copying.** Files are copied with the system's own file copy, which clones a file where the file system
   can (APFS, Btrfs, XFS, ReFS), so there a snapshot takes no space until files change. Elsewhere (NTFS, ext4)
   every kept snapshot is a full copy: `--keep` days cost that many times the vault's size. A file and a folder keep
   their permissions, in the snapshot and when they are put back (§2.1); the owner may always write in a copied folder.
5. Where the system has no file modes (Windows), ROOT is created as any folder is.
6. **The name.** The finished copy gets its name by a rename that is tried again on a lock error (03 §5.1). When it
   cannot be given, the partial folder is removed and the exit is 1.

### 2.1 Putting a copy back

`enigma-night snapshot restore VAULT SNAPSHOT KIND REL [--state-dir DIR] [--root ROOT] [--home HOME] [--apply]`
puts one file or folder of a snapshot back, as 17 §3.1's `restore` does: SNAPSHOT is a name printed by `list`,
or `latest`; KIND is `vault`, `state` or `harness`; REL is a path inside that part; the target is REL under the
vault, the state folder or HOME. Without `--apply` nothing is changed. The refusals, their lines on standard
error and their exit codes are the script's: `restore: bad path` (REL empty, absolute, or with a `..` part),
`restore: KIND is vault, state or harness`, `restore: refusing credential file {REL}`,
`restore: no snapshot {SNAPSHOT}`, `restore: {REL} is not in {SNAPSHOT}/{KIND}`,
`restore: harness files are restored one at a time`; exit 2 each. One more, the program's own: KIND `state`
with a vault that cannot be read and no `--state-dir` → `restore: the state folder is not known; name it with
--state-dir`, exit 2. On Windows REL may be written with either
slash, and so may a settings file that `take` is given; the credential rule reads both.

1. **The preview** (no `--apply`), exit 0. For a folder the program compares the two trees itself and prints
   what `diff -rq` prints: `Files {a} and {b} differ` for a file that is in both with other bytes,
   `Only in {folder}: {name}` for an entry that is in one of them; entries in the order of their names; `same`
   when there is no such line. A link is compared as a link, by what it points to. For a file: `same`, or the
   two lines `differs: {target}` and `snapshot copy: {file in the snapshot}`, or, when there is no target,
   `absent: {target}` and the `snapshot copy:` line. The script prints the lines that differ (`diff -u`); the
   program names the snapshot's file instead, so that any tool can compare the two.
2. **With `--apply`**: as the script. The snapshot's copy is first made beside the target under the hidden
   name `.{name}.enigma-restore.{pid}`; a copy that fails → `restore: cannot copy {REL} from {SNAPSHOT};
   nothing was changed`, exit 1. A target that exists is then moved to
   `ROOT/replaced/{YYYY-MM-DD}_{HHMMSS}-{pid}/{KIND}/{REL}`, so nothing is deleted; when that fails →
   `restore: cannot keep the present {REL}; nothing was changed`, exit 1. Then the copy takes the target's
   place by rename, and the line is `restored {target}`. When that rename fails the kept target is moved
   back and the line is `restore: cannot put {REL} in place; nothing was changed`, exit 1 (the script exits 1
   without a line). A move falls back to a copy and a removal where the two places are on different volumes, and
   only there: any other move that fails has moved nothing and removes nothing. Where a removal then fails, or the
   kept target cannot be moved back, the line does not say that nothing was changed; after the `;` it ends in
   `part or all of the present {REL} is missing there; the whole of it is {place under replaced}`.
3. **A linked settings file** (KIND `harness`) is put back where the link leads, so the link stays. A snapshot that holds
   only the link (one taken before 2.1) → `restore: {REL} is only a link in {SNAPSHOT}; there is no copy to put back`, exit 2.
   One that leads to a credential file now → the credential refusal, exit 2. Where a folder stands by now, a link to
   one included → `restore: {REL} is a folder now; nothing was changed`, exit 2. The script says the same.
4. **A link on the way.** A linked folder is kept as a link, so what lies behind it was never copied: a REL behind a
   link in the snapshot → `restore: {REL} is not in {SNAPSHOT}/{KIND}`, exit 2. For KIND `vault` and `state`, a REL behind
   a link in the target's folder → `restore: {REL} lies behind a link in the {KIND} folder; nothing was changed`, exit 2.
   REL itself may be a link. The script of 17 §3.1 refuses both with the same words.
5. **The answers about pictures.** For KIND `state` and REL `gate` or `gate/looks.tsv`, where the present
   `gate/looks.tsv` is not the snapshot's, the preview and a finished restore also write one line to standard error:
   `restore: {REL} holds your answers about pictures: with the ones of {SNAPSHOT}, a no given since no longer holds;
   what is replaced is kept in {ROOT/replaced}` (27 §7.4). Standard output and the exit code stay. The script does not
   say it.

## 3. The night run and the morning check

- `enigma-night run VAULT [--state-dir DIR] [--bin ENIGMA_MCP] [--home DIR] [--lock PATH] [--root ROOT] [--keep N]
  [--snapshot-home HOME] [--file ENTRY]… [--alert PROGRAM] [--max-moves N] [--no-stages] [--no-embed] [--minutes N]
  [--hear-minutes N] [--no-hear]` (the last two are §5)
- `enigma-night morning VAULT [--state-dir DIR] [--bin ENIGMA_MCP] [--home DIR] [--alert PROGRAM]`

`run` is the night of 17 §3.2 and `morning` the check of 17 §3.3: the same steps in the same order, the same
lines in `nightly.log` and on standard output, the same stamps, the same exit codes 0 to 6 and the same alert
texts. What `night.conf` named is given as arguments:

| `night.conf` | Argument | Without it |
|---|---|---|
| `ENIGMA_VAULT_PATH`, `ENIGMA_STATE_DIR` | VAULT, `--state-dir` | the state folder of 01 §4; one that cannot be made, named or derived, keeps its name, so every step fails on it and none takes another folder, and one line on standard error says why |
| `ENIGMA_BIN` | `--bin` | `enigma-mcp` in the folder of the running `enigma-night` |
| `NIGHT_HOME` | `--home` | the folder `night` in the state folder |
| `NIGHT_LOCK` | `--lock` | `/tmp/enigma-librarian.lock`, the scripts' own, so that a night of the scripts and a night of the program shut each other out; on Windows `enigma-librarian.lock` in the system's temporary folder, which outlives a restart: there a lock whose pid belongs to a program made after the pid was written is a dead night's |
| `SNAPSHOT_ROOT`, `SNAPSHOT_KEEP`, `SNAPSHOT_HOME`, `SNAPSHOT_FILES` | `--root`, `--keep`, `--snapshot-home`, `--file` | as §2 |
| `ALERT_CMD` | `--alert`, a program, run with the alert's text as its one argument | no alert program. One that does not start is a line in `nightly.log`, with the reason |
| `LIBRARIAN_ARGS` | `--max-moves` | 0 |
| `EMBED_NIGHT`, `STAGES_NIGHT` | `--no-embed`, `--no-stages` | both steps run |
| `EMBED_DEADLINE_MINUTES` | `--minutes` | 55 |
| `ENIGMA_NIGHT_BIN` | the environment variable of that name | the running program itself |

1. **Each step is a child process**, as in the scripts: `ENIGMA_MCP switch --restore`, `ENIGMA_MCP librarian
   VAULT --max-moves N` (with `ENIGMA_VAULT_PATH` and `ENIGMA_STATE_DIR` set, and `ENIGMA_EXTRACTOR` and
   `ENIGMA_EXTRACTOR_NO_TOOLS` defaulting to `claude` and `1` when they are not set or empty), then `stages`, `embed` and `stop` of the night
   program. So a step's memory is given back before the next one starts.
2. **The snapshot** is §2's, taken inside the program before the lock; its lines for standard error go to the
   log.
3. **The index check** (17 §3.2 step 4) reads the system's process list. The environment variable
   `ENIGMA_NIGHT_INDEX_RUNNING` set to `yes` or `no` answers instead; it is for tests, which must not depend on
   what else the machine runs.
4. **A step that a signal ended** counts with the exit code a shell shows for it, 128 plus the signal's number.
5. **The morning check's retry line** quotes each value as 15 §6.3 does. It is written for a Unix shell on every system: on Windows the two variables are set by hand first.
6. The snapshot's `restore` is §2.1, the hearing step §5 and the scheduler's entry §4.

## 4. Scheduling the night

`enigma-mcp schedule install|uninstall|print --job night VAULT [--at HH:MM] [--force] [--dry-run] [-- ARGS…]` puts
the night of §3 and its morning check into the system's own scheduler, on macOS, Linux and Windows. It is the
third job of 15 §9.2; `index` and `librarian` stay as they are, macOS only, and take neither `--at` nor ARGS
(usage error, exit 2).

- `--at` is the night's time of day (default `03:30`). Anything but two digits, a colon and two digits, within
  a day, is a usage error, exit 2. The morning check runs 95 minutes later. It reads the stamp the night writes
  right after its sweep (§1.5), before the steps, so it does not wait for longer steps or for the hearing
  step.
- ARGS are arguments of `enigma-night run` (§3): what `night.conf` named goes here, so no file is edited by
  hand. They are read with `run`'s own parser; one it refuses is refused here with its message, exit 2. A
  folder or program among them must be a full path (`{option} must be a full path: a scheduled job does not
  start in your folder`, exit 2).
- NIGHT is `enigma-night` in the folder of the running `enigma-mcp`; when it is not there:
  `{NIGHT} is not there; the night job needs enigma-night beside enigma-mcp`, exit 2. VAULT is the vault
  resolved as in 01 §3.
- A word with a control character in it (the vault, NIGHT, HOME, an argument), or with U+FFFE or U+FFFF, is
  refused, exit 2: `a path with a line break or another control character cannot be scheduled`. So is a
  vault, NIGHT or HOME whose path is not valid UTF-8.

The night's entry runs `NIGHT run VAULT ARGS…`. The morning check's runs `NIGHT morning VAULT` and, of ARGS,
`--state-dir`, `--bin`, `--home` and `--alert` with their values, in that order.

| System | What is written | Loaded with | Unloaded with |
|---|---|---|---|
| macOS | `{HOME}/Library/LaunchAgents/com.enigma.night.plist` and `com.enigma.morning.plist`: the entry's words, the `PATH` of the other jobs (15 §9.1), `StartCalendarInterval`, both outputs to `{HOME}/.enigma-mcp/night-task.log` | `LAUNCHCTL bootstrap DOMAIN {plist}`, each | `LAUNCHCTL bootout DOMAIN/{label}`, each |
| Linux | `{HOME}/.config/systemd/user/enigma-night.service` and `.timer`, `enigma-morning.service` and `.timer`: a oneshot service with `PATH` set to `{HOME}/.local/bin:/usr/local/bin:/usr/bin:/bin`, and a timer `OnCalendar=*-*-* HH:MM:00` wanted by `timers.target`; the night's timer alone has `Persistent=true`, so a night missed while the machine was off runs at the next start, and no check runs beside it | `SYSTEMCTL --user daemon-reload`, then `SYSTEMCTL --user enable --now enigma-night.timer enigma-morning.timer` | `SYSTEMCTL --user disable --now enigma-night.timer enigma-morning.timer` |
| Windows | nothing: the entries live in Task Scheduler | `SCHTASKS /Create /TN "Enigma night" /SC DAILY /ST HH:MM /TR {command} /F`, and the same for `Enigma morning check` | `SCHTASKS /Delete /TN {name} /F`, each |

LAUNCHCTL and DOMAIN are those of 15 §9.2; SYSTEMCTL is `ENIGMA_SYSTEMCTL` when set, else `systemctl`; SCHTASKS
is `ENIGMA_SCHTASKS` when set, else `schtasks`. The system is the one the program was built for; the
environment variable `ENIGMA_SCHEDULE_AS` set to `macos`, `linux` or `windows` names another, for tests, which
drive all three behind a stand-in.

Quoting: in a plist a word is XML-escaped (`&`, `<`, `>`). In a service file each word of `ExecStart` stands
in double quotes with `\` and `"` escaped by a backslash, `%` doubled and `$` doubled; the `PATH` line the same
without the `$`. The Windows command is `"NIGHT" run "VAULT"` and then each argument, in double quotes when it
is empty or holds a space, and a backslash before a closing quote doubled; a vault, NIGHT or argument with a double quote or a percent sign in it, or a command longer than
261 characters (Task Scheduler's limit), is refused, exit 2. The percent sign is refused because Task
Scheduler may read `%NAME%` as a variable and has no way to write a plain one.

**install** (and `print`, which is `install --dry-run`), in order, after the checks above:

1. On macOS the warning of 15 §9.2 for a vault in a folder macOS protects, naming NIGHT. On every system,
   when the state folder (`--state-dir` among ARGS, else the derived one) holds no sweep yet, the first-run
   warning of 15 §9.2 with `the night's sweep` in place of `the scheduled sweep`.
2. On macOS, `com.enigma.index` or `com.enigma.librarian` installed → refused (exit 2):
   `com.enigma.{job} is already installed ({plist}); the night job includes the sweep. Remove it first with:
   enigma-mcp schedule uninstall --job {job}`. And `install --job index` or `--job librarian` with the night
   installed → `com.enigma.night is already installed ({plist}); it includes the sweep. Remove it first with:
   enigma-mcp schedule uninstall --job night`.
3. Every file exists with exactly its text and `--force` is absent → `already installed: {first file}`, exit 0,
   nothing written or run. A file exists with another text and `--force` is absent → exit 2,
   `{file} exists and differs from what this command would install; re-run with --force to replace it`.
4. `--dry-run`: each file's text, then `# would write {file}`; then one `# would run: {command}` line for each
   command. Nothing is written or run.
5. Otherwise: when a file existed, the unload commands run first and their failure is ignored. The files are
   written (on macOS `{HOME}/.enigma-mcp` is made for the log), then the load commands run. A file that
   cannot be written, or a load command that fails, undoes the install: the unload commands run (their
   failure ignored), the files are removed, and the line is `error: {command} failed {why}; the night is not
   scheduled: fix that, then install again`, exit 1. So no half-made install is ever called installed. A
   file that is there but cannot be read is an error, exit 1, before anything is written. Then one line `installed: {file}` for each file and
   `scheduled: the night at HH:MM, the morning check at HH:MM`. On Linux one more line:
   `note: a user timer runs while you are logged in; for nights while logged out, run: loginctl enable-linger`.
   On Windows there is no file to compare, so every install runs the create commands, which replace a task
   of the same name.

**uninstall**: no file (macOS, Linux) → `not installed: night`, exit 0. Otherwise the unload commands run (a
failure is a warning), the files are removed with one line `removed: {file}` each, and on Linux
`SYSTEMCTL --user daemon-reload` runs afterwards; a file that cannot be removed is an error line and exit 1
after the rest is done. On Windows the delete commands always run; Task Scheduler answers alike for a task that is not
there and one it does not let go of, so after a failed delete the task is asked for (`SCHTASKS /Query /TN {task}`), and
one that is still there gives `error: {command} failed {why}; the task is still scheduled`, exit 1 after the rest is
done. `--dry-run`
prints `# would run:` and `# would remove` lines and changes nothing.

No test and no build step runs the real `launchctl`, `systemctl` or `schtasks`; the entries have not been
loaded by a real scheduler yet. Known limits: on macOS a night missed while the machine slept runs at wake
together with its check, which then reports once that the night did not finish; on Windows a night or a check
missed while the machine slept or was off is not made up, and nobody is told; a Windows shell that sets a `HOME` other
than `USERPROFILE` (MSYS2, Cygwin) derives another state folder (01 §4) than the scheduled night, which has no `HOME`:
run the first commands in PowerShell; the Linux files go to
`{HOME}/.config/systemd/user` also where `XDG_CONFIG_HOME` names another folder; a tool the night needs
outside the `PATH` above is found only through its own setting, which the entry does not carry.

## 5. The hearing step in the night

`enigma-night run` takes two more arguments, `--hear-minutes N` (default 30) and `--no-hear`.

1. **Where it stands.** After the embedding step and its `stop`, the night runs
   `NIGHT transcribe VAULT --state-dir STATE --deadline D` (36 §5) as a child process. It is the last step: by
   then this night's model server is stopped, so the speech model has the memory, and the sweep's stamp is
   written, so the step can never change the night's result. D is N minutes after the moment the step
   starts; the steps before it keep their own deadline.
2. **Its lines.** The step's output goes to `nightly.log`, then `hearing step rc={rc}`. The step stops by
   itself at its deadline and exits 0 (36 §5 step 4), so a backlog larger than one night's cap is no fault.
   Ended by its guard (75) or killed (128 or more, as when the system takes its memory back), it leaves the
   night's result alone too, as the embedding step does: every clip heard so far is kept and the rest waits.
   Windows gives a step that was ended from outside an exit code like any other, so there it counts as needing
   attention; the clips heard are kept all the same.
   Any other exit code is `the hearing step needs attention`, as for the other steps (§3): exit 6 where the
   night was clean so far, and no change to an exit code the night already had. The step itself exits 2 for
   a names file that is no list of names and for a kept file it cannot read (36 §5.6, §7.1): its owner made
   that file, nothing is heard until it is put right, and the night's attention is how he learns of it. The
   step's line in `nightly.log` names the file and the line's number, never a name. With a night program that is not a program:
   `hearing step: ENIGMA_NIGHT_BIN is not a program`, and the same attention.
3. **When it hears.** That is the setting `transcripts` (36 §5 step 1), off by default: until it is on the
   step prints `transcripts: switched off` and ends. `--no-hear` leaves the step out altogether. The scripts
   have no such step, so the side-by-side cases of §3 run with `--no-hear`.
4. **What it writes is read the next night.** The transcript notes are written after this night's sweep and
   embedding, so the next night indexes and embeds them. (A note the stages wrote, 36 §8.5, is written before this
   night's embedding and is embedded by it.)
5. **Scheduling.** The morning check of §4 keeps its time: it reads the sweep's stamp, written before this
   step, so a night that is still hearing clips at 05:05 is a finished night to it.
