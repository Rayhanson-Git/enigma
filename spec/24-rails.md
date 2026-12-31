# 24 — Rails of release V2: guards, the small model, the seal, drawers, delegation

Author: Harvey Rayhanson (Rayhanson-Git). A section is normative once it says so and names its acceptance file.
Each part here is off until its switch (22 §1) turns it on, unless the section says otherwise.

---

## 1. The sealed cloud command

**Normative.** Acceptance: `acceptance/seal.yaml` (SL cases). Code: `src/extractor.rs`. Switch: `seal`, set by the mode (22 §1): on under `full`, off under `lite`, whose default backend is an unsealed Codex call that a sealed one without `codex_home` would refuse.

The one function that builds the extractor's command (06 §5.4) builds a sealed one when `seal` is on, for every
caller: the night, `index`, `consolidate`, and the server tools. The flag line is the one round 7 found in the
CLIs' own help and documents; it is **unproven against a real login** until the cutover canary (26 §2) runs it.

1. **An absolute program.** `claude_bin` or `codex_bin` (switches), else the program found on `PATH`; a path
   that is not absolute → a run failure (rule 7), nothing runs.
2. **Arguments.** claude: `-p --model {model} --safe-mode --restricted --strict-mcp-config --tools ""
   --no-session-persistence --output-format json`. codex: `exec --sandbox read-only --skip-git-repo-check
   --ephemeral --ignore-user-config --ignore-rules --cd {folder}`. `ENIGMA_EXTRACTOR_NO_TOOLS` is not read
   under the seal: the tools are always off. For codex that holds only for the line `agent_check` adds to
   (27 §9 step 6): the line above leaves its command tool and its connected apps in reach (probe of 21 Dec
   2026), which is why Codex was never used without a recorded pass.
3. **An empty working folder**, made for the call in the system's temporary folder and removed after it.
4. **A clean environment.** Only these are passed on, when set: `HOME`, `USER`, `LOGNAME`, `LANG`, `TMPDIR`,
   `SSL_CERT_FILE`, `SSL_CERT_DIR`, `NODE_EXTRA_CA_CERTS`, `REQUESTS_CA_BUNDLE`, `CURL_CA_BUNDLE`,
   `HTTPS_PROXY`, `HTTP_PROXY`, `NO_PROXY` (and their lower-case forms). `PATH` is `/usr/bin:/bin:/usr/sbin:/sbin`
   with the program's own folder first. On Windows these are passed on too, and also `SystemRoot`, `SystemDrive`,
   `windir`, `ComSpec`, `PATHEXT`, `TEMP`, `TMP`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `HOMEDRIVE` and
   `HOMEPATH`; `PATH` is the program's own folder, `{SystemRoot}\System32` and `{SystemRoot}` joined with `;`
   (`C:\Windows` when `SystemRoot` is unset), and a folder that cannot be joined is a run failure (rule 7). Set
   `claude_bin` to the native `claude.exe`: an npm `claude.cmd` needs `node`, which is not on that `PATH`. Added: `ENIGMA_CHILD=1`, `CLAUDE_CODE_DISABLE_CLAUDE_MDS=1`,
   `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`, and for codex `CODEX_HOME={codex_home}`. codex without `codex_home` → a
   run failure: only a home of its own keeps the owner's `AGENTS.md` out (round 7).
5. **Time.** The call may take `call_timeout` seconds (switch; default 120). At the deadline its whole process
   group is killed (POSIX: the child starts its own group; elsewhere the child alone). The time covers its output
   too: a program it started that still holds stdout or stderr after it exits ends the call at the deadline (06 §5.5).
6. **What answered.** claude's JSON reply gives the text (`result`) and the model that answered (the keys of
   `modelUsage`). Each call appends `{at, backend, asked, used, ms, outcome}` to `calls.jsonl` in the state
   folder; no prompt or reply text.
7. **A run failure is not a note's failure.** A program that cannot start or is missing, a failing exit whose
   last non-empty stderr line speaks of logging in, signing in, authentication, a 401 or 403, an API key, a
   credit balance (a usage limit is its own kind since V3, 27 §2), or a claude JSON reply with `is_error` and such a
   text in its `result` (on any exit code, also a failing one), is the error kind `RunFailure`. Only that last stderr
   line and the `result` of claude's own `is_error` reply are read, never other output, a reply without `is_error`,
   or the note: a note that mentions a login must not stop every night's batch. The indexer
   then stops its batch, records **no** attempt for that note, saves what it finished, and fails the run, so
   the night reports it (17 §3.2). A reply that is merely bad or slow stays a note's failure (06 §4).
8. **Inline media stays home.** In the text of a sealed call, the payload of an inline `data:` URI whose type
   is `image/…`, `audio/…` or `video/…` in base64 (in any letter case, with or without parameters such as
   `;name=…` before `;base64`) is replaced by `[inline media removed]`; the
   `data:{type};base64,` before it stays, and so does every other `data:` URI and all other text. A payload
   wrapped over lines is taken with its further lines (runs of 40 or more base64 letters with no space, indented or
   not), also when it starts only on a line after the comma. The
   note itself is never changed. A call that is not sealed sends the text as before.

## 2. Read guards

**Normative.** Acceptance: `acceptance/guards.yaml` (GD cases). Code: `src/guards.rs`. Switch: `guards`, on in both modes (22 §1).

The vault lives in iCloud. A note may be unreadable (permissions, a disk error) or not downloaded (a dataless
file, or an iCloud placeholder `.{name}.icloud` in place of `{name}`). Today one such note stops a search or a
task list, uses up a note's three tries in the indexer, and a folder that cannot be listed makes every note in
it look deleted. With `guards` on, by day and in the night's own program:

1. **Skip, do not fail.** A note whose file is dataless (macOS: the `SF_DATALESS` flag), or whose read fails, is
   skipped by search candidates (04 §3), by the vectors of the whole vault (04 §5, GD-12), task lists (02 §5.16), the session part of recall (11 §3) and the graph
   rebuild (05 §3.2), and counted. The tool still answers. `search_brain` adds `notice` to its first hit
   (its first note when a document stands above it, 32 §6 step 3; an item of its own when there is no hit, 22 §2 step 7), `list_tasks` adds a last item `{"notice": …}`, and `recall_bundle` adds `health`, each saying
   `{n} note(s) could not be read and were skipped; nothing was counted as deleted`.
2. **Never changed.** In the indexer's scan (06 §3) such a note gets the hash `-`, and a note with that hash is
   never pending: it uses no attempt and is not read by a model. `index --force` leaves it out too.
3. **Never deleted.** A note whose placeholder exists, or that is skipped by rule 1, counts as present for
   12 §2 (deleted notes). A walk that meets a folder it cannot list, or any other walk error, makes
   `deleted_notes` an error naming the folder: cleanup retracts nothing that night, and the sweep reports it.
   The health check `manifest_drift` (08 §4) holds the same error that night, in place of its two lists: a note
   in a folder that could not be listed is not shown as deleted.
4. **Session start.** The hook counts the unreadable notes among the places it reads (11 §4) and, with `pulse`
   on, gives the health line of 23 §1 for them.
5. **A short status.** `librarian_status` returns at most 2,048 bytes: `last_sweep`, `steps` (the step summary
   of 08 §6, with each job's `vectors`, 34 §7), the numbers and flags of `health`, the names of the steps with
   `errors`, and the count of pending proposals. The full state stays in `librarian_state.json`.

## 3. The small model, loaded late

**Normative.** Acceptance: `acceptance/server.yaml` (SV-19, SV-24). Code: `src/embed.rs`, `src/main.rs`,
`src/search.rs`. Not switched: it changes no answer while the model is there. The small model is `lite`'s (22 §1); under `full` the note lane stands in its place (35).

Every server loaded the small model at start, and a missing model made every server exit, so every Enigma
tool disappeared from every agent. Now:

1. The server starts without loading the model; the first call that embeds loads it once (01 §8).
2. The model's CPU threads are capped at 2 (`RAYON_NUM_THREADS`, set by the server when it is unset).
3. A model that cannot be loaded leaves the server running. `search_brain` and `context_bundle` answer from the
   keyword lane (and the passage lane when it is on) and the first hit has `notice`:
   `meaning search with the small model was not used: {reason}` (on the first note when a document stands
   above it, 32 §6 step 3). The loading is tried again on a later call.
   A search that never asked the small model (30 §2) has no such notice. A media search that falls back
   (22 §5 step 4) has none either, even when it asked the small model: its first hit has the media notice
   instead.

## 4. Drawers: the kind function in the scan and in search

**Normative.** Acceptance: `acceptance/drawers.yaml` (DR cases). Code: `src/shed.rs`, `src/indexer.rs`,
`src/search.rs`, `src/cleanup.rs`, `src/librarian.rs`. Switch: `drawers`, on in both modes (22 §1).

Three hard-coded lists decide today what the indexer reads (the `Claude/Graph/` prefix, the caretaker notes, the
ignored `copilot` folder) and one decides what search counts half (the `Claude/Graph/` prefix). With `drawers`
on, the kind (18 §1) decides instead; the ignored folder stays, as an ignore and not a kind:

1. **Scan.** The indexer's scan (06 §3) holds a note when its kind is `chat`, `session` or `note` and its first
   folder is not ignored. Generated notes (`derived`), instruction files and entities never feed extraction.
2. **Present is not scanned.** For deleted notes (12 §2) a note is present when it exists, whatever its kind:
   a tracked note that is no longer scanned is not deleted. Only the attended retraction (rule 5) lets go of it.
3. **Search weight.** A hit whose kind is `entity`, `derived` or `instruction` counts half (04 §7).
4. **`enigma-mcp shed VAULT`** prints `{drawers: {kind: count}, files, reclassified}`: every file of the walk
   (notes and other files, 20 §2) in exactly one drawer, and the notes the manifest tracks whose kind is no
   longer scanned. The drawer `transcript` (36) is listed only when the vault holds such a note.
5. **The attended retraction.** `enigma-mcp shed VAULT --retract --expect FILE [--apply]`. FILE holds the
   expected paths, one per line. Without `--apply` it prints the list and whether it equals FILE. With
   `--apply`, under the caretaker lock: the list must equal FILE exactly (as sets), else nothing changes and the
   exit is 2. Then `manifest.json`, `graph.db` and the folder `Claude/Graph/` are copied to
   `shed-undo/.partial-{YYYYMMDD-HHMMSS}/` in the state folder and the folder is renamed to
   `shed-undo/{YYYYMMDD-HHMMSS}/` once every copy is made (a failed copy stops the run and its `.partial-` folder
   stays, unused); then every mention of each listed note is removed from the
   entity notes (12 §3), the notes leave the manifest, and the graph cache is rebuilt.
6. **Undo.** `enigma-mcp shed VAULT --undo [--apply]` takes the newest copy (never a `.partial-` one). Without `--apply` it lists the
   files that differ. With `--apply` it takes the caretaker lock before it chooses the copy and compares (busy →
   nothing happens), so no file changes between its comparison and its restoring; it first copies the present versions of those files to
   `shed-undo/{stamp}/replaced/` (`replaced-2/`, `replaced-3/` and so on for a further undo of the same copy, DR-11), then puts the copy's `manifest.json`, `graph.db` and every entity note that
   differs back. Nothing is deleted: an entity note made after the copy stays.

## 5. Delegation

**Normative.** Acceptance: `acceptance/delegation.yaml` (DL cases). Code: `src/server.rs`. Switch: `delegation`.

With `delegation` on, the two server tools that call a cloud model, `index_brain` and `consolidate_graph`, do not
extract inside the server. They run the program named by the switch `night_bin` (else the server's own
executable; a program that takes `enigma-mcp`'s `index` and `consolidate`, which `enigma-night` does not) as a child:
`{program} index {vault} --changed-today` (27 §3; `--force` instead when forced) or `{program} consolidate {vault} [--apply]`, with
`ENIGMA_VAULT_PATH`, `ENIGMA_STATE_DIR` and `ENIGMA_CHILD=1`, stdin empty, for at most 20 minutes. The child
takes the caretaker lock and, with `seal` on, makes only sealed calls (§1). Its JSON output is the tool's
result; any other exit is the tool error `delegated {command} failed: {its last stderr line}`. The refusals of
`ENIGMA_NO_TOOL_APPLY` still apply first. `organize_vault` and `undo_move` stay in the server: they call no
cloud model.
