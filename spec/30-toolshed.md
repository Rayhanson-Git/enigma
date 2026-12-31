# 30 — Release V6: the toolshed

Author: Harvey Rayhanson (Rayhanson-Git). A section is normative once it says so and names its acceptance file.
No tool is added, renamed or removed: everything here is a switch, an optional value of `scope`, or a field on a
result. Every part is off until `switches.json` (22 §1) turns it on.

## 1. Gates and pass bars

**Normative.** Written before anything below was measured. Harnesses: `examples/media_gate.rs`,
`examples/toolshed_check.rs`. Question sets live outside every git worktree (`eval/` in the data folder); the
harnesses print counts only. The toolshed check's arms run as Lite ships: under `mode lite`, with the
guards, the drawers and the search cache on.

- **Baseline, reproduced at the branch tip** before anything new was measured: V2's known-item check and V3's
  scoped media check give their recorded results again. Measured numbers live in the results files of the data
  folder (`eval/results-v6-*.txt`), never in this spec.
- **The media set.** Positives: per image or voice clip with a parent exchange (27 §4 step 1), at most 200 of
  each kind, the question is the first 12 words the user said in that exchange (at least 4). Negatives: the
  text questions whose target exchange is the parent of no file. Each question falls in the calibration half
  or the report half by the first byte of the SHA-256 of its id. A question made from the words around a
  picture does not test what the picture shows: that claim stays **unproven** until the owner checks a set.
- **Bar 1, media in plain search (exit test 1).** Calibrate on the calibration half, report on the other: with
  no `scope`, the right picture's conversation comes back in the top 10 with `media` for at least **44%** of the
  image questions (V3's scoped rate: captions were never built, so there is no caption baseline), at most **5%**
  of the negative questions get any picture, and the known items lose nothing in the top 10. Missed → the
  threshold stays unset, the claim is dropped and reported.
- **Bar 2, the router (exit test 2).** In one warm process, three arms over every set: V5 as built, every lane
  open, and the router. The router ships only if, on every set, its top-10 and first-place counts are at least
  those of every lane open and its mean time a query is at most 5% above it. The result is written into the
  release status either way and recorded with `/decide` at the release, with the owner's yes.
- **Bar 2b, the one revision of the router** (written after bar 2's result, before measuring this). The router
  also opens `phrase` when that lane is selective: it holds at most **5** notes. The reason holds for any set:
  the phrase lane lists notes in path order, not by rank, so it says something only when it is short. It ships
  only if, on every set and on the reworded variant (every question of 5 or more words with its middle word
  removed), its top-10 and first-place counts are at least those of every lane open and its time a query is at
  most 5% above it; its time against V5 is reported too. A miss is reported plainly; there is no third rule.
- **Bar 3, keyword ranking by passage.** Kept only if known-item first places rise, no set loses a top-10 hit,
  and a query costs at most 25 ms more.

## 2. The router

**Normative.** Acceptance: `acceptance/toolshed.yaml` (TS cases). Code: `src/search.rs`. Switch: `router`
(`on`, `off`, `shadow`, `all`): `on` under `full`, `off` under `lite` (22 §1); `shadow` and `all` are measurement values, written into the file by hand.

With no `scope`, search fuses lanes (04 §7, 22 §2). The lanes, by name:

| Lane | What it ranks |
|---|---|
| `words` | the keyword lane (04 §4) |
| `meaning` | the small model's note lane (04 §5); with `note_lane` on, the note lane from the passage store (35) |
| `passages` | the passage lane (22 §2) |
| `keys` | the keys lane (27 §5): the passage lane's notes by their keys, at a lower weight; only with `search_keys` on and `passages` used |
| `phrase` | the substring lane (04 §7) |
| `time` | the time lane (39 §3): what is dated in the time a question names; in every mode of the router, only with `time_search` on, such a time and `passages` used |

- **`off`.** Today's lanes: `words`, `meaning`, `passages` when used, `keys` with it (27 §5), `phrase` only when `words` is empty.
- **`on`.** The router opens a lane only where it applies: `words` always; `passages` when used, and `keys` with it (27 §5); `meaning` only
  when `passages` was not used (the passage lane already holds a note's small-model place when the night has
  not read it, 22 §2 step 4); `phrase` when `words` is empty or the phrase lane holds at most 5 notes (bar 2b;
  the first rule opened it only when `words` was empty). Archive, media and code open only with
  their `scope`.
- **`all`.** Every lane open, `phrase` included: the second arm of the comparison in §1, never a release setting.
- **Why.** With any mode but `off`, each hit has `why`: the names of the fused lanes that placed it, in the order
  of the table. With `shadow` the hits and their order are exactly `off`'s.
- **The small model is asked only where a place of its lane is used.** Under `on` with the passage lane used,
  `meaning` is not fused, so the small-model lane is worked out only when the passage lane takes a place from
  it (22 §2 step 4): when some candidate of the search is not a fresh note among the passage lane's first 50.
  When every candidate is one, the search does no small-model work at all: no note vectors (04 §5: no hash of
  every note, no walk of the whole vault for a narrowed search, no write of `fallback_embeddings.json`), no
  query embedding, and the model is not loaded for it. So a search over more than 50 candidates, or over one
  note the night has not read as it is now, still asks the small model. Every hit, its place, `why`, excerpt,
  anchors and facts are what they were when it was always asked. In every other case (`off`, `shadow`, `all`;
  `on` with the passage lane not used) the small model is asked as before.
- **A lane that was not asked reports nothing.** The notice `meaning search with the small model was not used:
  {reason}` (24 §3) is given only by a search that asked the small model and got no answer: under `on`, a
  search whose passage lane needed no place from it has no such notice, whatever state the model is in.
- **Nobody waits for a search to fill the vector cache.** The organizer (09 §3) and the index step (06) work
  out the note vectors they need themselves and write the cache (with `note_lane` on, only for their own use: 35 §2); `stale_embeddings` (08 §4) only counts, and
  consolidation keeps its own cache of entity vectors (07 §2.2).

**Results** (vault copy, `examples/toolshed_check.rs`; numbers in `eval/results-v6-router-*.txt`):

- **The first rule missed bar 2.** It placed more notes first than V5 on four of the five copied-line sets and
  was faster, but every lane open placed more first on four sets, and on the copied-title set it was one first
  place behind both. Every lane differs from V5 only by `phrase`; this rule differs from V5 only by leaving out
  `meaning`.
- **On the reworded variant** every lane open gave exactly V5's counts and the first rule was ahead of both on
  every set: every lane's lead came from questions copied word for word.
- **The revision (bar 2b) missed by one first place**, on the copied-title set, where it is also one behind V5.
  On every other set, copied or reworded, it is at least every lane open; its time is within 5% of every lane
  open and slower than V5. By the bar's own words the router does not ship; the owner decides at the release,
  with `/decide`.

## 3. Media in plain search

**Measured, not built** (vault copy, real model server, `examples/media_gate.rs`; numbers in
`eval/results-v6-media.txt`). Bar 1 was missed both ways it was tried:

- **A threshold on a picture's own score.** Text questions score higher against some picture than the right
  pictures score against their own questions, so any threshold that keeps negatives under the bar returns
  almost no right picture.
- **The exchange plain search already found.** Returning a picture when a found exchange is its parent stays
  below the bar for right pictures and far above it for negatives.

So no `pictures` lane is built and no `media_threshold` switch exists: a plain question does not bring back
pictures, and pictures are found on purpose with `scope=media` or another media kind (22 §5, 27 §4). The roadmap's route to finding a
picture by what it shows is captions (27 §7), which wait for the owner's yeses.

**Another route, not this one again:** 33 reads the words inside each picture on the Mac and compares a plain
question with that text. Neither arm above is rebuilt there, bar 1 stands as written (33 §6 repeats it as P1),
and until its bars are met a plain question still brings back no picture.

## 4. Keyword ranking by passage

**Measured, not kept** (vault copy, `examples/toolshed_check.rs`, with the router of §2 on; numbers in
`eval/results-v6-router-v1.txt`). The `words` lane ranked a chat by its best exchange instead of the whole note.
Known-chat first places rose, but two sets lost a top-10 hit and voice-clip conversations lost many first
places. Bar 3 asks that no set loses a top-10 hit, so the switch and its code were removed.

## 5. Code memory

**Normative.** Acceptance: `acceptance/toolshed.yaml`. Code: `src/code.rs`. Switches: `code_memory`, `repos`
(29 §3).

Memory about code lives in Enigma's state, never in the vault or a repository.

- **Links.** The night (`enigma-night stages`) writes `code/links.json` in the state folder. For each listed
  repository it reads the tracked files (`git ls-files`, read only). A note of kind `chat`, `session` or `note`
  mentions a file when the note names the repository (its folder name as a whole word, any case) and holds the
  file's repository path, bare, after the repository's absolute path, or after `{name}/`. Each mention records
  the repository, the file, the note, the anchor of the unit that holds it (22 §4; `head` for a note without
  units). Mentions in archived exchanges stay in the file and are left out at read time, so a tick restores
  them whole.
- **Lessons.** A mention followed by `:{a}` or `:{a}-{b}` cites lines. The first night that sees the citation
  records the SHA-256 of those lines; a later night that finds other lines there marks the lesson `stale`. A
  mention whose file was linked before and is no longer tracked (deleted or renamed) stays, marked `stale`, with
  its first hash. The recorded hash is kept while the citation stays in the note.
- **Nothing is lost to a bad night.** A repository whose `git ls-files` fails (or that is missing) keeps its
  earlier mentions unchanged, and the stage line names it. A note that cannot be read tonight (unreadable or not
  downloaded) keeps its earlier mentions and never stops the stage. A `code/links.json` that exists but cannot
  be read or parsed is left as it is: the stage writes nothing and its line is
  `code memory: refused: code/links.json cannot be read; nothing changed. Move it away and the next night builds it anew`
  (TS-19).
- **`scope=code`.** With `code_memory` on, the candidates are the notes with mentions, searched like
  `scope=chats`; each hit has `code`: its mentions without repeats, stale lessons first, then lessons, then plain mentions,
  at most 5, as `{repo, file, lines?, stale?}`. With the
  switch off, `scope=code` is an error exactly like any other scope that is not allowed.

## 6. The lanes line

**Normative.** Acceptance: `acceptance/toolshed.yaml`. Code: `src/guards.rs`, `src/search.rs`.

While the router is not `off`, `librarian_status` gains `lanes`: one line naming the search lanes that are on
(names of §2's table; documents count inside `passages`, shown as `passages with documents` (32 §6), and so
does picture text once its threshold is recorded, shown as `passages with picture text` or after the documents,
`passages with documents and picture text` (33 §5); `keys` is named after `passages` while `search_keys` is on
(27 §5), and `time` after them while `time_search` is not `off` (39); `phrase` is named under `all`,
where it is always open), the router's mode and the scopes, for example `words, meaning, passages; router on; scopes chats, media,
archive, code`. The kinds of 22 §5 step 5 are not named there: they are always accepted. With `note_lane` on, the meaning lane is named as 35 §4 says. Nothing is added to the session-start hook.

## 7. Measured, not built

- **Symbol index (exit test 5): not run, not built.** The Mac's `ctags` is BSD ctags, which has no Rust support;
  universal-ctags would need a download, which waits for the owner's yes. Without a recorded win over plain text
  search no symbol index is built.
- **Per-prompt push (exit test 6): not passed, not built.** `examples/push_replay.rs` samples past prompts from
  top-level Claude Code session transcripts (read only, counts only) and scores each against the passage store.
  At thresholds taken from the known questions it would fire on a large share of everything typed, and a fresh
  hook process was over the 150 ms bar at the 95th percentile. How many pushes would be right needs the owner's
  labels and was not measured. Numbers in `eval/results-v6-push.txt`.
- **Usage counts.** How often search is called comes from `search_lane.jsonl` (one line a search with the passage
  lane on or in shadow) and how many sessions touch a listed repository from the brief stamps (`briefs/seen/`,
  29 §3). Neither exists on the live install, because no V2 or later part is live, so there are no counts yet.
