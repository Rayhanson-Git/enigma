# 26 — Cutover, canaries and rollback of release V2

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/cutover.yaml` (CO cases).
Code: `dev/cutover/`, `src/hooks.rs`. The rules are 19 §5; this file is how they are carried out.

---

## 1. The swap

Run from a plain Terminal, never from an agent session: restarting the Desktop app ends the sessions it hosts.
`dev/cutover/cutover.sh CONF` reads a shell file that sets `INSTALL_DIR` (the folder of the installed
`enigma-mcp`), `NEW_MCP` (the new binary), `STATE_DIR`, `VAULT`, `BACKUP_ROOT` and the bash array
`HARNESS_FILES` (absolute paths of harness files the step may change; empty for step 1). Optional, for a release
that ships the night program (V1-V7): `NEW_NIGHT` (the new `enigma-night`), and `NIGHT_DIR` (the folder the live
night runs its scripts from) with `NEW_NIGHT_SCRIPTS` (a folder holding the new night scripts, such as a copy of
`dev/night/`).

1. **Refusals.** `CLAUDECODE` is set (an agent's shell) → exit 2. A night of this install is running (a process of
   `{INSTALL_DIR}/enigma-night`, of `{INSTALL_DIR}/enigma-mcp librarian` or `index`, or of
   `{NIGHT_DIR}/librarian-nightly.sh`), at any hour, or the process list cannot be read → exit 2. A server of
   the install is not a night and does not refuse the cutover; no hour of the clock does. `NEW_MCP` missing, or
   `{NEW_MCP} --version` failing → exit 2. `NEW_NIGHT` set but not a program, or
   `{NEW_NIGHT} --version` failing → exit 2. Only one of `NIGHT_DIR` and `NEW_NIGHT_SCRIPTS` set, either not a
   folder, `NEW_NIGHT_SCRIPTS` holding no script, or `NIGHT_DIR` not an absolute path → exit 2. `INSTALL_DIR` or
   `NIGHT_DIR` written with a `/` at its end, a `//` inside or a folder that is `.` or `..` → exit 2, and
   `stale-check.sh` refuses such an `INSTALL_DIR` the same way: the process list is matched against both as text,
   so a server or a night started under the plain spelling would not be found. (A folder whose name only begins
   with a dot is a plain spelling. A spelling through a symbolic link is not told apart by its text: the two
   folders are written as the programs are started.) The backup
   folder of step 2 already there (a second cutover in the same second) → exit 2: a backup is made once and
   never written into again, or the swapped-in build would replace the kept old one. A backup folder that cannot
   be made for another reason (a `BACKUP_ROOT` that cannot be written into) → exit 2 with `could not be made` and
   mkdir's own reason, never with the line of the same second. Nothing is changed by a refusal.
2. **Backup.** `BACKUP = BACKUP_ROOT/{YYYYMMDD-HHMMSS}`, mode 700: the installed `enigma-mcp` (and `enigma-night`
   when present), `manifest.json`, `graph.db`, `switches.json` and its last good copy `switches.good.json`
   (22 §1) of `STATE_DIR` when present,
   `VAULT/Claude/Graph/` as a whole, every `HARNESS_FILES` entry that exists, and each file of `NIGHT_DIR` that
   a new night script will replace (never the folder as a whole: it may hold logs and stamps), each under a name
   that says where it came from, plus `SHA256SUMS`, `VAULT_PATH` and `WHERE` (one `{copy}\t{original}` line per file). Copies
   are clones where the disk allows (`cp -c`). A clone that stops half way is removed before the plain copy takes
   its place, so no second copy lands inside the first (CO-21).
3. **Swap by rename.** The new binary is copied to `INSTALL_DIR/.enigma-mcp.new`, made executable, then renamed
   over `INSTALL_DIR/enigma-mcp`. The swap time is written to `BACKUP/SWAPPED_AT`. With `NEW_NIGHT`, the new
   `enigma-night` is then swapped the same way beside it (`.enigma-night.new`). With `NIGHT_DIR`, each file of
   `NEW_NIGHT_SCRIPTS` is copied with its mode to `NIGHT_DIR/.{name}.new` and renamed over `NIGHT_DIR/{name}`,
   so the night never reads half a script. `night.conf` is never copied, backed up or changed: the night's
   switches (`EMBED_NIGHT`, `STAGES_NIGHT`) stay as the owner set them; one it does not name takes the new
   scripts' default, `on` (17 §3), and the cutover says so. `switches.json` is not changed either: a setting it
   does not hold takes the default of its `mode` (22 §1).
4. **Stale gate.** Step 4 is `stale-check.sh` (§3); the cutover ends with its result and the list of agents to
   restart. Exit 0 only when no server of the old build is left.

## 2. Canaries

With the switch `canary` on, each session-start hook run writes `canary/session-start-{epoch}-{pid}.json` in the
state folder (mode 600): the time, the payload's `source`, the values of `CLAUDE_CODE_ENTRYPOINT`,
`CLAUDE_CODE_CHILD_SESSION`, `CLAUDE_CODE_SESSION_ATTENDED` and `CLAUDECODE`, the **names** (never the values)
of every other environment variable, the first word of each ancestor's command line (23 §2.1 rule 6), and the
gate's answer (23 §2.1: `allowed`, or the first rule that said no). The hook's output is unchanged. These
files are what sets `personal_entrypoints`: each installed Claude Code copy, the Desktop Code tab, an
OpenClaw-launched session and a headless run are started once with the canary on, and the owner reads the
values. The sealed flag line (24 §1) gets its own canary: one sealed call per installed `claude` with a planted
marker in a `CLAUDE.md` of the working folder's parents and in the user instruction file, run by hand.

## 3. Stale gate

`dev/cutover/stale-check.sh CONF` lists every process whose command line holds `INSTALL_DIR/enigma-mcp` as a word (the first, or the second after an interpreter),
whatever spaces the install folder's name holds,
and that started before `SWAPPED_AT` of the newest backup or in that same second (such a start cannot be told
from one before the rename, so it counts as old): the servers still running the old build. It prints
their count and parent program names and exits 1 while there is any, 0 when there is none. Start times are read
in the C locale, whatever the Terminal's language. A listed process that still runs but whose start time cannot
be read counts as old and is named with `start time unreadable`: the gate never passes on what it cannot tell.
For the same reason, a process list that cannot be read (`ps` fails or prints nothing) makes the gate exit 1
with `the process list could not be read`, never with the line that no old server runs.

## 4. Rollback

`dev/cutover/rollback.sh BACKUP` puts the files of a cutover's backup back. It checks `SHA256SUMS`. It refuses (exit 2, nothing changed) while a night of the
install runs or when the process list cannot be read, by the test of §1 step 1 (CO-19): a round of notes that is being
read ends by writing its own manifest, and over the restored one that would mark notes as read whose mentions the
rollback has just taken out. A server that is indexing at that moment (`index_brain`) is not seen, so agents are
closed first. Then it puts every file of `WHERE` back where it came from (a binary by copy to `.enigma-mcp.new` and
rename; a folder file by file), and checks that each original now has the copy's bytes (the settings are the one exception, below). Each file it overwrites is
first kept in `BACKUP/replaced-{stamp}/`. It deletes nothing: an entity note made after the cutover stays, and so does
a file the cutover added where none was (a first `enigma-night`, a night script the old set did not have). The kept
`enigma-night` and night scripts come back like every other file of `WHERE`, and so does the switch file's last good
copy. When the vault holds `Claude/Transcripts`, one line names that folder (CO-18): a program older than 2.1 knows no
transcript notes (36), so its next night would read them as ordinary notes and send them to the cloud agent. A backup
that does not name the vault gets a general line instead, which says what to look for. So does one whose vault is no
longer at its place when the rollback starts (CO-23). The line comes before the first file is put back. It
prints a reminder to restart
the agents, because servers started on the new build keep running it until then. The stale gate of §3 does not find
those servers: it looks for servers older than the cutover, and the reminder says so.

**Looked at before the first change** (CO-22). Every file that is put back must be in the backup, those of the graph
folder included, and what stands in its place now must be a file that can be read, or nothing. The nearest folder that
exists on the way to it must be one that can be written to. The same goes for both settings files. `osascript`, which reads the settings, must answer. Otherwise exit 2 and nothing is changed.

**A no to cloud calls outlives the way back** (CO-20). It is held when the present `switches.json` names a lane that is
none of `claude`, `codex` and `both`, or cannot be read as a JSON object (22 §1: it may have held the no); when it is
gone, its last good copy is asked the same. It does not matter whether the no is older than the cutover. Then `switches.json` and `switches.good.json` are both written, before any other
file, with `extractor_lane` as `none`, `daily_calls` as `0` and every other key as the cutover's settings have it
(without readable ones, as the present settings have it). The lane alone would not do: a 2.0 night's focus and keys
stages ask the day's cap and never the lane. With both, a 2.0 program sends nothing, and its night ends with an error
until they are set. One line says so and names the two commands. The backup itself is not changed.

When a no is held and the backup has no `switches.json`, a line before the first change warns that a 1.x program reads
no settings file, so the no does not hold there, and that its scheduled jobs are to be taken out and its agents closed. A backup that names no state folder gets both a line that
says to record the no again and this warning.

When files were replaced, one line names `BACKUP/replaced-{stamp}/` with their number. It says that settings and entity
notes are the ones of the cutover, and that notes changed since then are read again: the restored manifest does not know
them.
