# 34 — Housekeeping on the Google model: what is measured before anything moves

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/housekeeping.yaml` (HM cases).
Code: `src/housekeeping.rs` (the reader), `src/housekeeping_check.rs` and `src/housekeeping_explore.rs` (the
measurement, whose vote and candidate rule the jobs share), `src/housekeeping_jobs.rs` (settings, readiness and
the jobs' new space), `src/switches.rs`, `src/consolidate.rs`, `src/organizer.rs`, `src/librarian.rs`. Harness: `examples/housekeeping_check.rs`.
Switches: `organizer_model` and `merge_model` (`propose`, `off`, `on`; default `propose` under `full`, `off` under `lite`, 22 §1), each with the
settings of §5.

Two housekeeping jobs still compare vectors of the old small model (01 §8): the organizer's neighbour vote
(09 §2) and the choice of entity merge candidates (07 §2.3, the Librarian's consolidate step 08 §3.5). In
release 2.0 they move to the Google model, whose vectors the night already keeps in the passage store (19 §1,
20). This file fixes how, and fixes the bars a job must meet first, before anything is measured.

**Phase A** measured and acted on nothing: the switches, a reader of the store and a harness that counts.
**Phase B** (this build) wires both jobs behind their switches, `propose` by default under `full` and `off` under `lite` (§7, 22 §1). It was to wire only a job
whose bar (§8) was met on the owner's copy; the owner chose to release both on the Google model all the same
(§9, "The owner's acceptance"). With both switches off, as under `lite`, every answer and every file is
exactly what it was (HM-02).

---

## 1. The two switches

| Switch | Job | Values |
|---|---|---|
| `organizer_model` | the organizer's neighbour vote (09 §2, §3) | `off`, `propose`, `on` |
| `merge_model` | the entity vectors that choose merge candidates (07 §2.2–§2.5; `consolidate::run` and the Librarian's consolidate step) | `off`, `propose`, `on` |

One key per job: a job can be watched in `propose` while the other is `on`, and a build that wires the second
job never turns it on by itself. `off` is today's code path, untouched. What `propose` and `on` do is §7; in
phase A neither was read by any code that acts.

## 2. Where the vectors come from

`enigma-mcp` only **reads** the passage store. It never talks to the model server for housekeeping and never
writes the store; only `enigma-night` writes it (20). The reader opens `passages.db` read-only, never creates
it, and never changes a file in the state folder (HM-06): when no writer holds the store (no `-wal` file beside
it) it is opened immutable, since a plain read-only open would leave SQLite's `-wal` and `-shm` files behind.
Beside a `-wal` it is opened plain read-only, so the latest commits in the `-wal` are read; SQLite then
updates the `-shm` file, as for every reader (HM-06).

An immutable open takes no lock and sees no change. So the reader notes the length and modification time of
`passages.db` before it looks for the `-wal`, and reads them again after its last row. If either differs, a
writer came, and the read fails as `the passage store cannot be read` (§6). The reader still changes no file
(HM-06).

- **The model.** The store's model id is the one in its own stamp: the meta key `stamp` is
  `{model id}|{MAX_CHARS}|{passage rules}` (20 §2 step 5), and the model id is what stands before the last two
  `|`. No store, or a store without a stamp → no model. The day path's settings (`eg2_*`, `ENIGMA_EG2_*`) are not
  consulted: a long-lived server need not know them, and the stamp says which model wrote the vectors.
  The night stores the stamp only on a pass whose scan read every note of the walk and whose walks were
  complete, the pass that forgets what is gone (20 §2 steps 5 and 7). While a note stays unreadable, or a
  folder cannot be listed, the stamp is the earlier one, or none, and the jobs and the harness take the model
  from it alone. So a new store has vectors and no stamp, and the reason is
  `the passage store has no model stamp` (§6).
  After a change of model the stamp still names the earlier model, while the notes the night could read have
  rows, and in time vectors, of the new one. Settings recorded on the earlier model then find those notes
  incomplete (below), and coverage falls with them; with settings recorded on the new model the reason is
  `the settings were measured on another model`. This lasts until a night reads every note. A walked entry that
  can never be read (a folder whose name ends in `.md`, 04 §2) keeps it so. The night's report counts the
  unreadable files (20 §3) and has no line about the stamp.
- **Rows.** A file's rows are its rows in `passages` except those of kind `picture_text` (33 §3), in `seq`
  order, each with its vector by window hash, if any.
- **One length.** The vectors used in one comparison all have one length: the length of the first vector of
  the model met in path order. A row whose vector has another length counts as a row without a vector.
- **A note's vector** exists only when every one of its rows has a vector of the store's model and that
  length, and the SHA-256 of the file's bytes now equals the rows' `note_hash` (what the night read). Then it is:
  - **mean**: the mean of its rows' vectors, widened to f64;
  - **first**: the vector of its first row.
  Otherwise the note has none: a row without a vector is **incomplete**, changed bytes are **stale**. The note
  vector of the organizer's bar (§8.1) is the **mean**; the wired vote uses the recorded shape (§5, §7.1).
- **Streamed.** The rows are read once, ordered by path and `seq`, and only for the files asked for, keeping
  one running sum per note. Nothing is cached between calls.

## 3. Coverage

Of the files asked for, the reader counts: **covered** (a vector), **stale**, **incomplete**, **without rows**
(no row, though the night would give it one), and **outside** (no row, and the night gives it none: its kind
is not embedded (18 §1) or its split has no passage). Coverage is covered of the counted, where the counted are
all files asked for except those outside. A file that cannot be read is counted and not covered.

`COVERAGE_FLOOR` = 0.90. For the organizer the files are the filed notes (09 §1: every note in a taxonomy
folder, the neighbours of the vote); for merges they are the live entity notes (07 §1).

## 4. Entity vectors

Every entity note under `Claude/Graph/` is a note of kind `entity` and has rows in the store once the night
has embedded it; one written or changed since then has no vector until the next night (§3). Two
**stored shapes** are measured: the entity note's **first** row and the **mean** of its rows (§2), keyed by
the entity path without `.md` (07 §1). No night step embeds an entity's identity text in this phase. Such a
step is built only if neither stored shape meets the entity bar (§8.2), and then by a spec of its own, inside
the night's pass after its self-check, not with a server start of its own.

## 5. Measured settings beside the switches

A threshold measured on one model means nothing on another. So no measured value is a constant in code: each
is a setting in `switches.json` beside its switch, with the model id it was measured on (the pattern of
`picture_text_min` and `picture_text_model`, 22 §1, 33 §6).

| Setting | Holds |
|---|---|
| `organizer_model_min` | the vote share needed to move a filed or unfiled note in the new space (§8.1): a number above 0 and at most 1 |
| `organizer_model_neighbours` | the fewest neighbours a new-space vote rests on: `1`, or `3` when the measurement needed the minimum (§8.1 bar 5) |
| `organizer_model_shape` | a note's vector in the vote: `first` (its first stored passage) or `mean` (§2) |
| `organizer_model_k` | how many nearest filed notes vote: a whole number from 1 to 50 |
| `organizer_model_centred` | `yes`: each score is first lessened by the candidate's mean score over all filed notes; `no`: raw scores |
| `organizer_model_id` | the model id it was measured on |
| `merge_model_min` | the cosine needed for a candidate pair in the new space (§8.2): a number above 0 and at most 1 |
| `merge_model_shape` | `first` or `mean` (§4) |
| `merge_model_k` | how many of an entity's nearest of its type it pairs with: a whole number from 1 to `K_NEIGHBORS` (5) |
| `merge_model_mutual` | `yes`: a pair is kept only when each is among the other's `merge_model_k` nearest; `no`: either side is enough |
| `merge_model_id` | the model id they were measured on |

A job uses the new space only when its settings are present, readable (as the table says) and its recorded model
id equals the store's (§2). The switch file only checks that each is a non-empty string (22 §1); the job reads
them at the start of each run. A setting not recorded has its built-in value under `full` and is unset under `lite` (22 §1); one that is unreadable makes
the job not ready (§6), naming the setting. A recorded value that the switch file itself does not allow (anything
but a non-empty string: `0.7` typed as a JSON number without quotes, or an empty string) is not read at all. It
counts as not recorded, so under `full` the setting takes its built-in value, and the effective switches carry the
problem line `switch {name}: {value} is not allowed; it stays at its default` (22 §1). Only a recorded non-empty
string that cannot be read as the table says (`abc`, or `1.5` for a minimum) makes the job not ready. The harness prints the values to record; recording them is the
owner's act, and the only record that a bar passed.

A minimum (`organizer_model_min`, `merge_model_min`) is read as a decimal number, with or without an exponent and
with any number of decimals: `0.7`, `0.70` and `7e-1` are one value. Its range, above 0 and at most 1, is the only
check on it. Nothing compares a recorded value with what the harness printed, so a value typed wrong and still in
range (`0.07` for `0.70`) is used as given. With an organizer minimum under 1/`organizer_model_k` no vote is of low
confidence (09 §3 rows 3 and 4), since a winner's share is never less than 1/`organizer_model_k`. A lower merge
minimum can only add pairs for the judge, which still decides every merge.

## 6. Ready, not ready, unavailable

Each run of a job decides its space once, at its start, from its switch, and uses it for every comparison of that
run. Never two vector spaces in one comparison, one ranking or one cache file: the new vectors live only in
`passages.db`; `fallback_embeddings.json` and `entity_vectors.json` are written by the old model only, as
today, and the new path writes neither.

- **Off**: the switch is `off`. Today's code runs, whatever the store holds; neither the store nor the settings
  of §5 are read.
- **Unavailable**: there is no passage store, or the store holds no vector at all (other systems, where the
  model server cannot run). With the switch `off` this is today's old-model behaviour in full; with the switch
  `propose` or `on` it is not ready, below, and says so.
- **Not ready** (switch `propose` or `on`): no store; a store with no vector, or with vectors but no model stamp,
  or that cannot be read; a setting of §5 missing or unreadable; the recorded model id not the store's; or
  coverage (§3) under `COVERAGE_FLOOR`. The job proposes nothing and acts on nothing that run, writes no state of
  its own, and says why. It does **not** fall back to the old model: a night that dips would otherwise act with
  the other space. The reason is one of these fixed phrases, checked in this order: `no passage store`;
  `the passage store cannot be read`, when the store cannot be opened or the look for its stamp and for a vector
  fails; `the passage store holds no vector`; `the passage store has no model stamp`;
  `{setting} is missing or unreadable` (the first such setting in the order of §5);
  `the settings were measured on another model`. Only then are the rows read (§2): a read that fails gives
  `the passage store cannot be read` as well, and one that succeeds may give `coverage is under the floor`. So a
  store that fails only while its rows are read (one without its `passages` table) gives the missing setting or
  the other model as its reason while either holds, and `the passage store cannot be read` once the settings are
  right.
- **Ready**: everything else. The job runs in the new space.

## 7. The modes once a job is wired (phase B)

Both jobs are wired in phase B, by the owner's decision (§9, "The owner's acceptance"). With its switch:

- `off`: today's code path, untouched (§6).
- `propose`: the job runs in the new space when ready and acts on nothing: no note moves, no suggestion is
  written, no merge is applied, and no state of the old path changes. The organizer reports would-be moves under
  `would_move` (`moved` stays empty); the merge job reports would-be merges under `would_merge` (`proposed` stays
  empty). A run asked to apply (`organize`, `organize_vault` with `apply`, the Librarian's sweep,
  `consolidate --apply`, `consolidate_graph` with `apply`) ends with `message`, a plain sentence saying that the
  switch is `propose` and nothing was moved or merged: never a quiet no-op.
- `on`: the job acts in the new space when ready, under the brakes it has today (09 §3, 07 §5).

With the switch not `off`, every result of the job carries `vectors`: `mode` (`propose` or `on`), `ready`
(true or false), `reason` (only when not ready, a phrase of §6), and `covered` and `counted` (§3) once the
coverage was read. The Librarian keeps `vectors` in the step's stored summary, so `librarian_status` shows it,
and adds it to the step's report line (08 §7.1). With the switch `off` no result has the key.

### 7.1 The organizer's vote in the new space

The vote of 09 §2 with the recorded method (§5), cast by the harness's own code
(`housekeeping_explore::tally`), so that the vote measured is the vote that moves notes:

1. Each filed note with a vector (§2) in the shape `organizer_model_shape` is a neighbour; a filed note without
   one is none. Coverage (§3) is of the filed notes; the unfiled candidates at the vault's root are read beside
   them and are not counted. The filed notes fix the one length of §2 for the run, and the root candidates are
   read with that length: a root candidate whose rows have another length has no vector (step 4).
2. The candidate's vector is scored against every other neighbour by cosine (as `search::cosine`). With
   `organizer_model_centred` `yes`, each score is first lessened by the mean of the candidate's scores.
3. Scores above 0 are kept, the `organizer_model_k` highest vote, and each folder (the first segment of the
   path) sums its scores, folders plain. The winner is the folder with the highest sum, the first met on a tie;
   its share is that sum over the sum of all. A vote resting on fewer than `organizer_model_neighbours` filed
   notes has no winner.
4. The rest is 09 §3 with `organizer_model_min` in place of `VOTE_THRESHOLD`: the same skips, proposals,
   duplicate stems, sheet links, move cap, journal, undo and suggestions block. A candidate with no vector or no
   winner is skipped as `no vector or no labeled neighbors`. A candidate with no vector was not judged in that
   run: an open suggestion for it counts as still in P with its own reason (09 §3.1 step 2). So it keeps its
   place, reason and date and gets no history line, and it still expires after `SUGGESTION_TTL_DAYS`. A
   candidate with a vector and no winner was judged: its open suggestion is dropped as `no longer applies`
   (HM-28).

The new path neither reads nor writes `fallback_embeddings.json` for the vote and never asks the old model for
it. After moves with `note_lane` off, the refresh of search's own vectors (35 §2) runs as today.

### 7.2 The merge candidates in the new space

The candidate rule recorded in §5, computed by the harness's own code (`housekeeping_explore::ranked_from` and
`rule_pairs_from`), so that the rule measured is the rule that sends pairs to the judge:

1. Each live entity (07 §1) with a stored vector in the shape `merge_model_shape` (§4) takes part; coverage (§3)
   is of the live entities. One without a vector is in no pair.
2. Each entity's `K_NEIGHBORS` nearest of its type by cosine, in the order of 07 §2.3. Of these, the first
   `merge_model_k` whose cosine is at least `merge_model_min` make candidate pairs; with `merge_model_mutual`
   `yes`, a pair is kept only when each is among the other's first `merge_model_k`.
3. A pass over a slice (07 §2.6) takes the pairs from the slice's own lists; the mutual test reads the lists of
   their nearest as well, so a pass over every entity gives the pairs of the whole rule.
4. The pairs are clustered and cut at `MAX_CLUSTER` and the clusters batched (07 §2.4, §2.5) as today. The cloud
   judge, its validation and the merge (07 §3, §4) are unchanged, and so is the run (07 §5) but for what §6 and
   §7 say. The judge's backend is the recorded lane's, and under a recorded lane the judge is counted: a cap
   or a resting lane ends the pass at a batch (27 §2). Under `full` with no `extractor_lane` recorded the
   judge is built and makes no call: the pass stops at its first batch, which waits (27 §2). Under `lite`, with
   `merge_model` `propose` or `on` and no `extractor_lane` recorded the judge is not built: `consolidate` and `consolidate_graph` fail with that error
   before the store is read, and the Librarian's step (§7.3) fails with it when it has a slice to check.

A run with no live entity has nothing to compare and returns as today. The new path neither reads nor writes
`entity_vectors.json` and never asks the old model.

### 7.3 The Librarian's consolidate step in the new space

With `merge_model` `propose` or `on`, step 3.5 of 08 runs as written there, but for its slice (below), with the
rule of §7.2 for `candidate_clusters`, and keeps its own state: the block `consolidation.google` of the
Librarian's state, with its own `checked_hash`, `cursor`, `last_pass`, `backstop_last_advance`, the `model`,
`mode` and `rule` it was made with, and `pending_proposals` (`on`) or `would_merge` (`propose`). `rule` is one
string, the candidate rule as the job read it (§5): the minimum as a number in its shortest form, the shape, k,
and `yes` or `no` for mutual, with one space between, for example `0.9 mean 2 yes`. So `0.90` and `0.9` are one
rule. A block made with another model, mode or rule is begun again, and a block stored without `rule` counts as
made with another rule, since the rule its checks were made under is not known. A setting of the rule recorded
anew therefore sends every cluster to the judge again, a slice a sweep, as a change of mode does.
The top-level keys of `consolidation` and `entity_vectors.json` are not read or written by this path.

The slice (08 §3.5 step 5) is chosen among the live entities that have a vector in this run (§7.2 step 1), and
only those are written to `checked_hash` (step 8), but for the entities of a batch that a counted judge left
waiting (27 §2). An entity without a vector would be compared with nothing, so
it is neither in the slice nor recorded as checked. It is compared on the first ready pass after the night has
embedded it. The sweep runs before the night's embedding (20 §5), so a new or edited entity is compared one
night late at the earliest. A slice entity is compared only with the entities that have a vector that night: a
duplicate whose own note changed since the embedding is not compared with it then, and waits for the backstop
or for a full `consolidate` run (07 §5). A mention line that the sweep's own index step adds (05 §2.9) changes
the entity note too, so an entity named in a note indexed that night has no vector for that night's step.

- Not ready: `{ran: false, reason: <the phrase of §6>, proposed: [], skipped_batches: 0, vectors}`; no judge is
  asked and no state changes.
- Ready: the step's result as 08 §3.5 with `vectors`; in `propose` its merges are under `would_merge` and
  `proposed` is empty. The Librarian never merges (08 §3.5), in either mode.
- Cleanup's pruning (08 §3.4 step 3) also prunes `consolidation.google`'s `checked_hash`, only while
  `merge_model` is not `off`, so `pruned_cache_keys` is today's with the switch off.
- The health count `pending_proposals` (08 §4) reads the stored `consolidation.google.pending_proposals` instead
  of `consolidation.pending_proposals` while `merge_model` is not `off`.

### 7.4 The small model in the released setup

The released setup runs on the Google model only: `note_lane` `on` (35) and `organizer_model` and `merge_model`
not `off`. Then no path of `organize_vault`, the organizer, `consolidate`, `consolidate_graph`, the index step
or the Librarian's sweep asks the small model, ready or not, and the commands do not load it:
`enigma-mcp organize` when `note_lane` is on and `organizer_model` is not `off`, `enigma-mcp consolidate` when
`merge_model` is not `off` (and so `consolidate_graph`, which runs it as a child under `delegation`), and
`enigma-mcp librarian` when all three hold. Otherwise each loads it at its start as today, so a missing model
fails the command before any note moves. The server loads it only on a first call that asks it. With
`organizer_model` `on` and `note_lane` off, the refresh of §7.1 needs it after a move. So an applying organizer
run asks it, with no text, before it first tries to move a note: there too a missing model fails the call
before any note moves. A run that tries no move does not ask it (HM-29).

## 8. The bars

**Written before anything was measured.** Nothing in this file was measured on a real vault; the owner's side
runs the harness (§10) on a copy, and measured numbers live outside the repository. Both spaces are always
judged on the **common set**: the items that have a vector in both spaces, so a space cannot pass by lacking
vectors. Coverage is a bar of its own. A bar with nothing to judge is **not measured**, and a bar that is not
measured is not met.

### 8.1 Organizer

Leave-one-out over the **filed candidates** of the common set: each is classified (09 §2) against every
other filed note of the common set, and its own folder (the first segment of its path) is the truth. The old
space is `search::note_vectors` with the small model, not persisted; the new space is the mean note vector
(§2). Old is judged at `VOTE_THRESHOLD` (0.7), tested as the sweep tests it (`share >= 0.7` is confident).

Counts at a threshold T: **agree** (the winner is its own folder, whatever the share), **confident right**
(share ≥ T and agree), **confident wrong** (share ≥ T, a winner, not its own folder: the filed notes an
applying sweep would move out of their folder), **low** (share < T and not agree), **none** (no winner),
**few** (confident votes resting on fewer than 3 neighbours).

Fewer than 30 filed candidates judged in the common set → the organizer bar is **not measured** and the organizer
is not wired, as the entity bar is below its 30 positive pairs (§8.2 bar 1): a handful of votes cannot show the
bars below.

1. **Coverage** of filed notes in the new space ≥ 0.90.
2. **Agreement**: agree(new) ≥ agree(old).
3. **Safety**: confident wrong(new, T) ≤ confident wrong(old, 0.7).
4. **Use**: confident right(new, T) ≥ 0.9 × confident right(old, 0.7), in whole counts:
   10 × right(new) ≥ 9 × right(old).
5. **Neighbours**: few(new, T) = 0. Where it is not 0, the new-space vote takes a minimum of 3 neighbours (a
   vote on fewer has no winner), and bars 2 to 4 at that T are judged with that minimum; it is then part of
   the wired vote, recorded as `organizer_model_neighbours` `3` (§5).

T is the smallest value in 0.70, 0.71, … 0.95 at which bars 2 to 5 hold. None, or bar 1 not met → the
organizer is not wired.

### 8.2 Entities

No person labels pairs, and no name is printed. **Positive pairs** come from what the graph itself records as
the same thing: two live entity notes (07 §1) of the same type where one note's casefolded file stem is a
casefolded alias of the other, or that alias's `safe_filename` form, as `find_entity_note` matches a name (05
§2.5). The graph made such a pair when a name became one note's alias after another note had been created under
it (05 §2.7). Two notes that only share an alias are not a pair: the graph never matched one with the other, and
two people may well share a short name. Merge stubs (07 §4) are not used: a merge overwrote the duplicate's aliases
and summary, so nothing of it is left to compare. Known bias, not the same in both spaces: the shared name is in
both identity texts of the old space, while the store holds a note's body under its own name as title (19 §3.3)
and no frontmatter, so an alias reaches the new space only where the body repeats it. Positives are easier
than an unknown duplicate for the old space more than for the new; the floor below is set with that in mind.

The old space is `consolidate::compute_entity_vectors` with the small model, not persisted; the new spaces are
the two stored shapes (§4). Each space is blocked over the common set as a full pass would block it (slice =
all, 07 §2.3–§2.5) at a threshold T: **pairs**, **clusters** (of two or more), **components above
`MAX_CLUSTER`** (before they are cut), **batches** (cloud calls of a full pass), and **found** (positives that
are candidate pairs). Old is judged at `SIM_THRESHOLD` (0.85).

**Sampled by rank, not by threshold**: besides, for each space, the harness counts the positives that are
**within reach**: one side among the other's `K_NEIGHBORS` nearest of its type, at no threshold at all.

1. **Enough positives**: at least 30 positive pairs in the common set. Fewer → the entity bar is **not
   measured** and the merge job is not wired.
2. **Coverage** of live entities in the new space ≥ 0.90.
3. **Recall**: found(new, T) ≥ found(old, 0.85) and found(new, T) ≥ 0.60 × positives.
4. **Volume**: batches(new, T) ≤ 1.5 × batches(old, 0.85), in whole counts 2 × new ≤ 3 × old; and components
   above `MAX_CLUSTER`, new ≤ old.

For each shape, T is the largest value in 0.50, 0.51, … 0.99 at which bar 3 holds; bar 4 is then judged at
that T (a smaller T only adds pairs). A shape passes when bars 1 to 4 hold. Of the passing shapes, the one with
fewer batches at its T wins; a tie goes to `first`. None passes → the merge job is not wired.

## 9. What ships

Both jobs are wired in phase B (§7), each behind its switch (`propose` under `full`, `off` under `lite`), and each acting only with the
settings of §5 recorded by the owner from the harness's lines (§10): the organizer's vote with the method of
§7.1, the merge candidates with the rule of §7.2. The released 2.0 setup runs on the Google model only, with
`note_lane` on and both switches set (§7.4); the old small model does no housekeeping work there. A job whose
settings are not recorded, or were recorded on another model, is not ready and acts on nothing (§6); it never
falls back to the old model while its switch is set. With its switch off a job stays on the old model, exactly
as before.

### The owner's acceptance

On 19 November 2026 the owner saw the measurements taken with the harness on his copy. The organizer missed the
bars of §8.1 by small margins, and the merge candidates missed the bars of §8.2 on volume. He chose to release
2.0 with the Google model only, both jobs included, with the methods he chose from the measurements and recorded
as settings. The bars of §8 stay as written, unchanged, for any later measurement. The measured results are in
the owner's status file, not in this repository.

## 10. The harness

`examples/housekeeping_check.rs`, run on a copy of the vault (with `.smart-env`, so the old baseline is
today's, 04 §5) and a copy of its state folder after a completed night. It loads the small model; it never
starts or asks the model server. It prints counts and times only: never a name, a path, a folder or a line
of text, and a failure only as a fixed sentence. It writes nothing into either copy: a store copied beside a
`-wal` file is read from a private copy of `passages.db` and its `-wal` in the system's temporary folder,
removed afterwards, since reading through a `-wal` rewrites the `-shm` file beside it (§2). A STATE that a
staged build refuses (01 §10) is never read, copied or opened, with or without a `-wal` beside the store: each
check prints only `the state folder is refused as a live path`.
Each check ends, for its chosen method, with the settings to record, one line each in the order of §5:
`settings to record: enigma-mcp switch {setting} {value}`, the threshold with two decimals and the model id
the store's. A value that is a plain word is printed as it stands: ASCII letters, digits and `.`, `_`, `:`, `+`,
`-`, not starting with `-`. Any other value (the id of a model file with a space in its name) is printed in single
quotes, a `'` inside it as `'\''`, and after `--` when it starts with `-`, so that the line can be run in a shell
as it stands. `notes` and `entities` print them when their verdict is met, for their own method (the mean, the 10
nearest, raw scores, folders plain; each entity's `K_NEIGHBORS` nearest at the threshold, not mutual). The
explore commands print them for the calibration half's best method whether or not it meets the bars, since the
owner may choose it all the same (§9). Given the owner's chosen method instead,
`notes-explore VAULT STATE SHAPE K CENTRED MIN NEIGHBOURS` (for example `first 5 yes 0.74 1`) and
`entities-explore VAULT STATE SHAPE K MIN MUTUAL` (for example `mean 2 0.83 yes`), with the names and values of §5,
they also count that method on both halves (lines starting `chosen, calibration half:` and `chosen, report half:`)
and print its settings to record in place of the best method's. A method the jobs do not read (a shape other than first or mean, folders
weighted, a rule with no minimum cosine) gives one line `settings to record: none; …` saying why.
Recording them, with these exact commands, is the owner's act. A verdict speaks of the bar only: a bar not met or not
measured says so, and whether a job runs on the Google model is the owner's choice of §9.

A run stopped before it could remove its copy (an interrupt or a kill) leaves it behind, so each check first
removes the leftovers of earlier runs: folders of the temporary folder named `enigma-housekeeping-<pid>-…`,
owned by this user, whose process has ended. A running check's copy, a link and anything else are kept.

- `housekeeping_check notes VAULT STATE`: the store's model; coverage of filed notes (§3 counts); the
  milliseconds of the store read; the old row at 0.7; the new rows for every T of §8.1, with and without the
  minimum of 3 neighbours; the coverage bar; the verdict with the chosen T and the settings to record.
- `housekeeping_check entities VAULT STATE`: the store's model; live entities and coverage; positive pairs in
  the common set; the old row at 0.85 and, per shape, the rows for every T of §8.2; positives within
  reach per space; each shape's T and its volume bar; the positives and coverage bars; the verdict with the
  winning shape and the settings to record.

## 11. Acceptance map

| Cases | Section |
|---|---|
| HM-01 | §1, §5, 22 §1 |
| HM-02 | §6: with the switches off, today's results and files |
| HM-03…HM-07 | §2, §3, §4 |
| HM-08 | the threshold parameter of 07 §2.3, §2.4 |
| HM-09 | §8.2 (positive pairs) |
| HM-10, HM-11 | §8.1, §8.2 (how a bar is judged from its counts) |
| HM-12 | §10 |
| HM-13 | §8.1, §8.2 (the counts themselves) |
| HM-14, HM-15 | §10 (the explore commands) |
| HM-16 | §5, §6 (the settings as a job reads them, and the store's reasons) |
| HM-17…HM-19 | §6, §7, §7.1 (the organizer: not ready, propose, on) |
| HM-28 | §7.1 step 4 (an open suggestion whose note was not judged) |
| HM-20 | §7.1 (the product's vote is the harness's) |
| HM-21 | §6, §7, §7.2 (the merge job: not ready, propose, on) |
| HM-22 | §7.2 (the product's candidate rule is the harness's, whole and by slice) |
| HM-23 | §7.3 (the Librarian's own state for the new space) |
| HM-27 | §7.3 (an entity without a vector is neither in the slice nor recorded as checked) |
| HM-24 | §7, 08 §6, §7.1 (summary, status and report lines) |
| HM-25 | §7.4 (the small model is never asked or loaded in the released setup) |
| HM-29 | §7.4 (with `note_lane` off the organizer asks the small model before its first move) |
| HM-26 | §10 (the settings to record) |
| HM-30 | §10 (a value that is not a plain word is printed as one shell word) |

The bars themselves are measured by the harness on the owner's side; HM-10 and HM-11 check only how a verdict is
reached from counts, and HM-13 how the counts are taken from votes and candidate pairs. No case holds a number
measured on a real vault.
