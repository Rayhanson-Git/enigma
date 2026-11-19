# 24 — Rails of release V2: guards, the small model, the seal, drawers, delegation

Author: Harvey Rayhanson (Rayhanson-Git). A section is normative once it says so and names its acceptance file.
Each part here is off until its switch (22 §1) turns it on, unless the section says otherwise.

---

## 2. Read guards

**Normative.** Acceptance: `acceptance/guards.yaml` (GD cases). Code: `src/guards.rs`. Switch: `guards`.

The vault lives in iCloud. A note may be unreadable (permissions, a disk error) or not downloaded (a dataless
file, or an iCloud placeholder `.{name}.icloud` in place of `{name}`). Today one such note stops a search or a
task list, uses up a note's three tries in the indexer, and a folder that cannot be listed makes every note in
it look deleted. With `guards` on:

1. **Skip, do not fail.** A note whose file is dataless (macOS: the `SF_DATALESS` flag), or whose read fails, is
   skipped by search candidates (04 §3), task lists (02 §5.16), the session part of recall (11 §3) and the graph
   rebuild (05 §3.2), and counted. The tool still answers. `search_brain` adds `notice` to its first hit,
   `list_tasks` adds a last item `{"notice": …}`, and `recall_bundle` adds `health`, each saying
   `{n} note(s) could not be read and were skipped; nothing was counted as deleted`.
2. **Never changed.** In the indexer's scan (06 §3) such a note gets the hash `-`, and a note with that hash is
   never pending: it uses no attempt and is not read by a model.
3. **Never deleted.** A note whose placeholder exists, or that is skipped by rule 1, counts as present for
   12 §2 (deleted notes). A walk that meets a folder it cannot list, or any other walk error, makes
   `deleted_notes` an error naming the folder: cleanup retracts nothing that night, and the sweep reports it.
4. **Session start.** The hook counts the unreadable notes among the places it reads (11 §4) and, with `pulse`
   on, gives the health line of 23 §1 for them.
5. **A short status.** `librarian_status` returns at most 2,048 bytes: `last_sweep`, `summary`, the numbers and
   flags of `health`, the names of the steps with `errors`, and the count of pending proposals. The full state
   stays in `librarian_state.json`.

## 3. The small model, loaded late

**Normative.** Acceptance: `acceptance/server.yaml` (SV-19, SV-21). Code: `src/embed.rs`, `src/main.rs`,
`src/search.rs`. Not switched: it changes no answer while the model is there.

Seventeen servers each loaded the small model at start, and a missing model made every server exit, so every
Enigma tool disappeared from every agent. Now:

1. The server starts without loading the model; the first call that embeds loads it once (01 §8).
2. The model's CPU threads are capped at 2 (`RAYON_NUM_THREADS`, set by the server when it is unset).
3. A model that cannot be loaded leaves the server running. `search_brain` and `context_bundle` answer from the
   keyword lane (and the passage lane when it is on) and the first hit has `notice`:
   `meaning search with the small model was not used: {reason}`. The loading is tried again on a later call.
