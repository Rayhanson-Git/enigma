# 22 — The day path of release V2: switches, passage search, bounded reads

Author: Harvey Rayhanson (Rayhanson-Git). A section is normative once it says so and names its acceptance file.
Passages and anchors are 18 and 19; the night that fills the store is 20.

---

## 1. Switch file

**Normative.** Acceptance: `acceptance/switches.yaml` (SW cases). Code: `src/switches.rs`.

A key's value is the value the file holds when it is allowed; otherwise its default in the column `mode` selects;
`mode`'s own default is `full`. So with no settings file, or a damaged one with no usable good copy, every key
has its `full` default. The Default column below is `full`'s; a key whose `lite` default differs names it, and
`lite`'s defaults are the 2.0.2 values except `guards`, `drawers` and `search_cache`, which are on in both modes. A key is switched by a file, not by a restart:
many long-lived servers and the hook read their environment from several harness configurations, so an
environment variable cannot turn a part on without restarting them all. `switches.json` lives in the state
folder (16 §1). It is read on every call that uses a switch (a tool call, a hook run, a night run); nothing is
cached between calls. One search reads it once and its lanes go by that reading.

| Key | Values | Default | Turns on |
|---|---|---|---|
| `mode` | `full`, `lite` | `full` | which set of defaults is in use; see "Retired keys" below |
| `search_lane` | `on`, `off`, `shadow` | `on` (`off` under `lite`) | the passage lane of `search_brain` (§2) |
| `query_server` | `on`, `off` | `on` (`off` under `lite`) | the day path may start the shared query server (§3) |
| `pulse` | `off`, `on` | `off` | the health line at session start (23 §1) |
| `personal` | `off`, `on` | `off` | the personal profile at session start (23 §2) |
| `personal_entrypoints` | list of strings | empty | the entrypoints that may get the personal profile (23 §2) |
| `personal_require`, `personal_deny`, `personal_deny_ancestors` | list of strings | empty | more rules of who gets the personal profile (23 §2.1 rule 7) |
| `seal` | `on`, `off` | `on` (`off` under `lite`) | the sealed cloud command (24 §1) |
| `guards` | `on`, `off` | `on` (both modes) | the unreadable-note guards (24 §2) |
| `drawers` | `on`, `off` | `on` (both modes) | the kind function in the scan and in search weighting (24 §4) |
| `delegation` | `off`, `on` | `off` | server maintenance tools run `index` and `consolidate` as a child (24 §5) |
| `codex` | `off`, `on` | `off` | the Codex form of the session-start hook (25 §1) |
| `canary` | `off`, `on` | `off` | the session-start hook records what it can see (26 §2) |
| `eg2_server`, `eg2_model`, `eg2_model_sha256`, `eg2_mmproj`, `eg2_mmproj_sha256` | a non-empty string | unset | the model server, the text model, the media file and their pins that the day path (§3) and the night (20 §4) start; each, when set, wins over its variable of 19 §3.1 |
| `claude_bin`, `codex_bin`, `codex_home`, `call_timeout` | a non-empty string | unset | the sealed cloud command's programs, Codex home and time limit in seconds (24 §1) |
| `agent_check` | `off`, `on` | `off` | every night agent is used only after its own safety check (27 §9) |
| V3 keys: `extractor_lane`, `reread_snapshot`, `embed_minutes` (strings); `daily_calls`, `codex_week_calls` (whole numbers, written as strings of digits; a JSON whole number written into the file by hand is read as the same number); `search_keys`, `reread`, `keys_stage`, `captions`, `ocr`, `media_files` (off/on); `claude_models`, `codex_models` (lists) | | off or unset; under `full` `daily_calls` is 60 | 27 |
| V4 keys: `profile_refresh` (on/off, default `on`, `off` under `lite`); `second_rating` (off/on); `timebound_sections` (list) | | as named, else off or empty | 28 |
| V5 keys: `onboard_personal`, `repo_briefs` (off/on); `onboard_agents`, `repos` (lists) | | off or empty | 29 |
| V6 keys: `router` (on/off/shadow/all, default `on`, `off` under `lite`); `code_memory` (off/on) | | as named, else off | 30 |
| V7 keys: `facts`, `focus_edits`, `self_test` (on/off, default `on`, `off` under `lite`); `similar_on_write` (off/on) | | as named, else off | 31 |
| `night_home` | a path | unset | the folder that holds the night's stamps (17 §3) |
| `night_bin` | a path | unset | the `enigma-mcp` that delegation runs; unset = the server's own (24 §5). Never `enigma-night`: it has no `index` or `consolidate` |
| `search_cache` | `on`, `off` | `on` (both modes) | the per-note search cache (04 §9); keeps nothing on Windows |
| `documents` | `on`, `off` | `on` (`off` under `lite`) | PDFs and other documents are embedded at night, found by `search_brain` and read by anchor (32) |
| `picture_text` | `off`, `on` | `off` | the text inside each picture is read on this Mac at night and embedded (33); it is not `ocr`, and it opens nothing of the upload gate (27 §7) |
| `picture_notes` | `off`, `on` | `off` | a conversation's transcript note links its pictures and holds the words the upload gate read in each picture that it clears (27 §7.5, 36 §8); only with `captions` and `ocr` on and not under `lite`: otherwise the night takes the pictures out of the notes and removes what was kept |
| `spelled_words` | `on`, `off` | `on` (`off` under `lite`) | a word that was spelled out letter by letter is written as one word in transcript notes (36 §6) |
| `transcripts` | `off`, `on` | `off` | the night step that hears the vault's voice clips on this machine and writes a transcript note per conversation (36 §5); how such notes are searched does not hang on it (36 §2) |
| `time_search` | `on`, `off`, `boosts` | `on` (`off` under `lite`) | `on`: a question that names a time (`last week`, `in March`) also ranks what is dated in it (39); `boosts` moves close results by their day as well, which missed its mark and is not used (39 §4); an explicit `after` or `before` wins |
| `rerank` | `off`, `on` | `off` | a small model on this machine reads the first results of `search_brain` with the question and puts them in order (40) |
| `rerank_model`, `rerank_model_sha256` | a non-empty string | unset | the reranker's file and its pin (40 §4) |
| `speech_model` | a path | unset | the folder that holds the speech model's three files (36 §4.5, 15 §11) |
| `picture_text_min`, `picture_text_model` | a non-empty string | unset | the calibrated lowest score of a picture's text in a plain search, and the model id it was measured on; with either unset a plain search does not use picture text (33 §6) |
| `organizer_model`, `merge_model` | `propose`, `off`, `on` | `propose` (`off` under `lite`) | the organizer's vote and the choice of merge candidates on the Google model's stored vectors (34 §7): `propose` reports what the job would do and acts on nothing, `on` acts; either is not ready, and acts on nothing, without its settings or a usable store (34 §6) |
| `organizer_model_min`, `organizer_model_neighbours`, `organizer_model_shape`, `organizer_model_k`, `organizer_model_centred`, `organizer_model_id`; `merge_model_min`, `merge_model_shape`, `merge_model_k`, `merge_model_mutual`, `merge_model_id` | a non-empty string | built in under `full` (unset under `lite`): `organizer_model_min` `0.70`, `_neighbours` `3`, `_shape` `first`, `_k` `5`, `_centred` `yes`, `_id` `embeddinggemma-2-BF16:68bae29d62fb8c7d`; `merge_model_min` `0.75`, `_shape` `mean`, `_k` `2`, `_mutual` `yes`, `_id` `embeddinggemma-2-BF16:68bae29d62fb8c7d` | each job's measured settings and the model id they were measured on (34 §5); `unset` returns a key to its built-in value; the job, not the switch file, reads each as 34 §5 says, and with one unreadable the job is not ready (34 §6) |
| `note_lane` | `on`, `off` | `on` (`off` under `lite`) | search's meaning lane comes from the passage store and the small model is never asked (35) |

- No file: every key has its `full` default. A missing file is never put back, and the good copy below is never read
  for it: removing the file is how every key goes back to its default. No file, a damaged file without a usable
  copy, and a file of keys this build does not know give the same effective values.
- A file that cannot be read, is not JSON, or is not a JSON object is **damaged**. Without a usable good copy
  (below): every key has its default, and the problem is one line in `problems`, which ends `; the defaults are in use`.
- A key whose value is not one of its values (a list must hold strings only; a path or string must be
  non-empty; a whole number must be digits only): that key has its default, the others keep theirs, and the problem is one line in `problems`.
  The good copy is never read for it.
- A key this build does not know is kept in the file and otherwise ignored: a newer build may have added it.
  `enigma-mcp switch` names each such key in one line on stderr, `enigma-mcp switch: "{key}" is no switch of this build;
  it is kept in the file and ignored`, so that a misspelled name is seen. It is no line of `problems`, and `--restore`,
  which the night reads, does not count it (SW-31).

**Retired keys.** `search_lane`, `note_lane`, `router`, `seal`, `guards`, `drawers` and `search_cache` are set by
the mode. `enigma-mcp switch NAME VALUE` refuses each of them, whatever the value: the message is
`switch {NAME} is set by the mode (enigma-mcp mode full|lite)` on stderr, exit 2, and nothing is written.
Setting `mode`, by `enigma-mcp mode full|lite` (14 §2) or `enigma-mcp switch mode VALUE`, removes all seven from the
file and keeps every other key. One written into the file by hand is
still read as above, and a valid value of one adds no line to `problems`.

**One writer at a time.** `enigma-mcp switch NAME VALUE`, `mode` and `--restore` hold an exclusive OS lock on
`switches.lock` in the state folder from their first read of the file to their last write, and wait for it: two at
once would each write back the other's old value (SW-30).

**The last good copy.** `switches.good.json` in the state folder holds the bytes of the last file that
`enigma-mcp switch NAME VALUE` wrote. That command, and `enigma-mcp mode`, which sets through it, are its only writers: after the rename of `switches.json` has
succeeded it writes the same bytes there (a temporary file in the same folder, mode 600, then a rename). A copy
that cannot be written does not undo the set: the reason is one line on stderr and the command ends as it
would have. The copy is **usable** when it is there and is a JSON object.

- A damaged `switches.json` with a usable copy: the keys are read from the copy, each checked as above, and
  the first line of `problems` is `{path of switches.json}: damaged; the last good copy (switches.good.json)
  is in use`. Its `extractor_lane` is not taken: the owner may have written his no (27 §2) into the file that cannot
  be read, so while the file is damaged, with or without a copy, no cloud call is made, as after a recorded no. No
  line says so beside the one above.
- A read never writes. No server, hook or night step puts the file back; only `switch --restore` does.
- The copy is as old as the last set. What was written into `switches.json` by hand is not in it until the
  next `switch NAME VALUE`.

**`enigma-mcp switch [--vault V] [NAME VALUE | --restore]`.** The state folder is found as in 01 §4 (`ENIGMA_STATE_DIR`,
else derived from `--vault` or `ENIGMA_VAULT_PATH`). Without NAME it prints the effective switches as one JSON
object with a `problems` list and changes nothing. With NAME and VALUE it checks them (a list is written as
comma-separated items, an empty VALUE is the empty list; `unset` removes a path key), then writes the file
with every other key exactly as it was: a temporary file in the same folder, mode 600, then a rename. It
prints the new effective switches. An unknown NAME or a VALUE that is not allowed → a message on stderr, exit
2, and the file is unchanged. A damaged file is never set, with or without a good copy: the message names
`--restore`, exit 2, and nothing is changed.

**`--restore`** puts the last good copy back. It sets no key and prints no switches; with NAME it is a usage
error (14 §1).

| `switches.json` | What is changed | stdout, one line | Exit |
|---|---|---|---|
| damaged, with a usable copy | the damaged bytes are kept beside it as `switches.damaged-{YYYYMMDD-HHMMSS}.json` (local time, mode 600); then the copy's bytes are put in place, byte for byte: a temporary file, mode 600, a rename. A copy under which notes would be sent to a cloud agent (it names a lane that is no `none`, or it is `lite` and names none, 27 §2) is put back with `extractor_lane` as `none` and every other key as it was | `switches.json was damaged; the last good copy was put back` | 0 |
| a JSON object, or missing | nothing | `switches.json is not damaged; nothing was changed` | 0 |
| damaged, without a usable copy | nothing | `switches.json is damaged and there is no good copy to put back; the defaults are in use` | 1 |
| damaged, with a usable copy that cannot be put back: the damaged bytes cannot be read, so they cannot be kept, or a file cannot be written | `switches.json` is left as it is | `switches.json is damaged and could not be put back; the last good copy is in use` | 1 |

In the second row, when the file holds n > 0 values that are not allowed, one more line follows:
`settings not allowed: {n}`. These lines are what the night reads (17 §3.2 step 6). When the copy came back with
`none`, one line on stderr says so and names the command that records a lane again (LN-43): the night, whose own
finding says it too (17 §3.2 step 6), restores before
its sweep, so without this a no in a file with one wrong comma would send every new note that same night. In the last row the
reason is one line on stderr as well, and every read goes on taking the keys from the copy. A damaged file
whose bytes cannot be read cannot be kept, so it is never replaced: nothing is changed. When the kept file
was written and the copy then could not be put in place, the kept file stays.

## 2. Passage lane

**Normative.** Acceptance: `acceptance/lane.yaml` (PL cases). Code: `src/lane.rs`, `src/search.rs`.

With `search_lane` off, `search_brain` and `context_bundle` are exactly 04 §7. With `shadow` or `on`, one more
lane is computed beside today's keyword and note lanes, from the passage store the night fills (19 §1, 20):

1. **Query vector.** The query is embedded by the model server (§3) within 4 seconds. No vector → the lane is
   not used, with the reason.
2. **Rows.** Every row of `passages.db` in the state folder whose kind is not `image`, `audio` or `video`,
   with its vector. A key row (27 §5) never scores in this lane: the key rows are a lane of their own. A row of kind `document` scores only in a search that may return documents (32 §6). It never makes the lane used: that is decided by the other rows, as if the store held no document. A row of kind `picture_text` (33 §3) is no note's row: it never makes the lane used, and it scores only in a search that may use picture text (33 §5), where it gives its picture's conversation a place and takes none of the lane's. A row whose vector was made by another model than the one that embedded the query, or
   whose length differs from the query vector's, is refused: it never scores. No store, an unreadable store,
   or no usable row → the lane is not used, with the reason. The reason names the model only when the store
   holds no row of the query's model and length; when such rows exist but none may score in this search (the
   date window, the scope or archived exchanges leave none), the reason says that instead.
3. **Scores.** A row scores the dot product of its vector and the query vector scaled to unit length. A note
   scores its best row; its **anchors** are the anchors of its best rows, at most 3, best first. A unit gives
   one anchor, that of its best row: its other windows name the same unit (§4) and are not
   listed again. With `search_keys` on, a unit's key rows count for the anchors as further windows of it do,
   and for nothing else in this lane (27 §5). Notes are ranked by score, then by path.
4. **Live check.** Only the notes among this search's candidates (04 §3: they exist now and pass the tag and
   folder filters) are kept: a note deleted since the night is never returned. A candidate is **fresh** when
   the SHA-256 of its bytes now equals its rows' `note_hash`. A candidate that is not fresh (changed since the
   night, or new) takes in this lane the place it has in this search's small-model lane, so a note written
   today is never pushed down; a fresh note takes the place of its passage score. The two are merged by
   place, a passage place first when both give the same place. Only fresh notes keep anchors. The lane keeps
   its first 50 notes. A document (32 §6) takes none of these places: the notes, their places, their
   anchors and which of them are fresh are exactly what they are in a search that returns no document.
   With `note_lane` on, the note lane of 35 stands where the small-model lane stands here.
5. **Fusion.** `on`: the lanes are fused as in 04 §7 (keyword, small model, passages, and the substring lane
   when the keyword lane is empty), with the same weights; with `search_keys` on, the keys lane is fused with
   them at its own, lower weight (27 §5). `shadow`: the lane is computed and logged, and the
   result is exactly today's. No document stands in a fused lane: the notes are fused alone and a document
   is put between them afterwards, by a place of its own (32 §6 step 3), so a note's fused score never
   depends on the documents that match.
6. **Result.** Each hit stays `{path, excerpt}`. A hit with anchors also has `anchors`, and its excerpt is
   taken from its best anchor's passage (18 §4: what the user and the assistant said, nothing else): the first
   line of the passage that holds the query, ignoring case, else the passage's first 200 characters.
7. **Fallback.** `on` and the lane was not used: the result is today's, and the first hit also has
   `notice`: `meaning search over passages was not used: {reason}`. **A result with no hit** has no first
   hit to carry a notice: it is then one item that holds `notice` and nothing else, `[{"notice": "…"}]`.
   This holds for every notice a search can carry (this one, the media notice of §5 step 4, the small
   model's of 24 §3 rule 3, the note lane's of 35 §1 step 5 and the guards' of 24 §2 rule 1), joined with
   `; ` in the order they have on a first hit. A search with no hit and nothing to say stays the empty list.
   So does a search with no note to look in (an empty vault, or a folder, scope, tag or date window that
   leaves no candidate): no lane ran, so it has no lane notice; the guards' notice (24 §2 rule 1) still
   applies to it.
8. **Log.** Each search with the lane `shadow` or `on` appends one JSON line to `search_lane.jsonl` in the
   state folder: `{at, mode, used, reason, ms, hits}` (`hits`: how many notes the lane kept, documents not
   counted; `ms`: the lane's own time). The query text is never logged. This is the record of how many searches the lane answered.

## 3. Shared query server

**Normative.** Acceptance: `acceptance/query_server.yaml` (QS cases). Code: `src/helper.rs` (`query_or_start`).

Queries are embedded by the same `llama-server` (19 §3) the night uses, with the same text model file, so a
query vector and a night vector are comparable. Its settings for the day path, as for the night (20 §4), are the
`eg2_*` switches (§1), else the variables of 19 §3.1; neither → the day path never starts one.

1. **Off.** With `query_server` off a query only attaches to a recorded server (19 §3.6).
2. **Attach first.** With it on, a query first attaches. When no live server is recorded (no `helper.lock`, or
   its process is not the recorded server), the query starts a text-load server (19 §3.2) in the background
   and waits for it within its own budget (4 seconds, §2 step 1). Not ready in time → the lane is not used
   (`the model server is starting`); the start goes on, so a later search attaches.
3. **Never two starts.** A query's start holds `helper.start.lock` in the state folder (an OS lock it never
   waits for) and checks again, inside the lock, that no live server is recorded. A query that cannot take the
   lock waits for the recorded server like any other. Every other start (19 §3.2: the night's) waits for that
   lock until its deadline and holds it while it starts, so a query's start under way is never stopped by it
   and never runs beside it: the night then attaches to that server or replaces it.
4. **The night first.** While the night's `embed.lock` is held (20 §2 step 1), no query starts a server (`the
   night is using the model`). A search only looks at that lock (a shared one, given up at once), so two searches never
   take each other for the night.
5. **A query never stops a server.** A recorded server that is alive but loading, busy or slow is waited for
   until the budget ends, then the lane is not used. Only the night's own start (19 §3.2), which may need the
   full load, replaces a running text server; so two copies of the model are never loaded together.
6. **A failed start is not repeated at once.** After a start fails (a `pin` or `start` fault), queries of the
   same process do not start again for 10 minutes and give the fault as the reason. A pin is computed once per
   process while the file's time and size stay the same: the text model is half a gigabyte.
7. **Load.** The server runs one request at a time (`-np 1`); others wait in its queue within their budgets, so
   at most one request runs and a search never waits longer than its budget. The model unloads after the idle
   seconds (19 §3.1); the server stays, and the next night's start replaces it.

## 4. Bounded reads

**Normative.** Acceptance: `acceptance/bounded_read.yaml` (BR cases). Code: `src/reader.rs`, `src/passages.rs`.

`read_note` gains two optional arguments, `anchor` and `offset`; no tool is added.

- **No anchor, no offset:** the whole note, exactly as 02 §5.10. A long note read by path is never cut.
- **A reference.** A `path` that names no file but holds `#` is read as `{path}#{anchor}` (19 §2), split at the
  last `#`, when no `anchor` is given.
- **The unit of an anchor** is the raw text of the note that the anchor's passage came from (18 §4), every line
  of it, tool turns and records included: for `head` the body before the first turn heading; for `t{n}` the
  exchange from its first turn heading up to the next exchange; for `s{n}` the sections packed into that
  passage. A window suffix `.{k}` names the same unit. A repeated anchor `t{n}~{m}` names its own exchange.
- **A missing anchor** resolves to the nearest earlier unit of the same letter (the largest number below the
  one asked for), else to the first unit, and the reply starts with the line
  `[anchor {asked} is not in this note; showing {shown}]`. In a note that has no units (a generated note, an empty one) and in a text file
  that is no note the reply starts with `[anchor {asked} is not in this note; showing the whole note]` and the note
  follows, within the same bounds (BR-10).
- **Bounds.** With an anchor or an offset the reply is at most 8,000 characters of text, counted in Unicode
  characters from `offset` (default 0) into the unit, or into the whole note when there is no anchor. When more
  follows, the text is cut at its last line end when that keeps at least half of it, else at 8,000, and the
  reply ends with the line `[truncated: {n} more characters; next offset {k}]`, where k is the offset to pass
  next. An offset at or past the end gives an empty text and no such line.

## 5. Hints

**Normative.** Acceptance: `acceptance/hints.yaml` (HN cases). Code: `src/search.rs`, `src/lane.rs`.

`search_brain` gains three optional arguments: `scope` (`chats` or `media`; since 2.1 the kinds of step 5),
`after` and `before` (dates `YYYY-MM-DD`, both ends included). No tool is added. Without them, search is §2 and
04 §7 unchanged (with `time_search` on, a question that names a time adds a lane: 39). A `scope` that step 5 does not allow, or a date of another shape, is an error naming the
argument.

1. **`scope=chats`.** The candidates (04 §3) are the notes of kind `chat` (18 §1).
2. **Date window.** A candidate is kept when one of its dates lies in the window. A chat's dates are those of
   its turn headings (18 §2), read from the note as it is now; another note's date is its note date (20 §2); a
   note without a date is left out. Dates are compared by their first 10 characters. A chat is judged with
   its archived exchanges (29 §1), so it can be kept for the date of one that is not shown. In the passage lane a row outside the window does not
   score, so every anchor lies in the window.
3. **`scope=media`.** Pictures, voice clips and video are found by their own vectors, and only through the
   passage lane (`search_lane` on and the lane used). Only rows of kind `image`, `audio` or `video` score
   (§2 steps 1-3). Each media file found is replaced by its parents: the chats among the candidates that link
   it (21 §2), each with the anchor of its unit (§4) that holds the first such link. The units are numbered on
   the chat whole, and a link in an archived exchange gives no anchor (29 §1; HN-17). With a date window only a
   link in a unit inside the window counts (a unit's date is that of its first turn heading; the head has none),
   so every anchor lies in the window as in step 2. A chat scores its best
   file; its anchors are those of its best files, at most 3; its hit also has `media`, the kind of its best
   file; its excerpt is that of §2 step 6 with every link target left out: the text between `](` and its matching `)`,
   to the end of the line when the excerpt's length cut the target off, and the name in an embed `![[…]]`. A file no chat links is left out.
   **A media file's own path is not returned** while `media_files` is off: a file may hold something that must
   not travel, and the conversation is what an agent can read. With it on, 27 §4 step 3 says which hit names its file. A plain search that finds a picture by the words inside it (33 §5)
   follows the same rule: the conversation, `media`, never the file.
4. **Media without the lane.** `scope=media` with the lane off, in shadow or not usable → the chats that
   `scope=chats` finds with `search_lane` off: the passage lane is not run for this search, even when it
   could place notes, so no hit has anchors or `passages` in `why`. The first hit has `notice`:
   `media search was not used: {reason}`. With `note_lane` off nothing about meaning search stands beside
   it. With `note_lane` on a search whose passage lane is not run has no query vector: it has no `meaning`
   lane and answers from its words (35 §1 step 5), and that step's notice follows in the same `notice`,
   after `; `: `media search was not used: {reason}; meaning search was not used: the passage lane is not
   run in this search`.
5. **Search by kind (2.1).** `scope` also takes the kinds below, one or several joined by commas (spaces
   around a value are ignored; a value named twice counts once; an empty value, as in `""` or `chats,`, is the
   error below). The schema does not change.

   | value | finds |
   |---|---|
   | `chats` | notes of kind `chat` (18 §1), and their transcript notes, whose hits are the chat's (36 §2) |
   | `notes` | notes of kind `note` |
   | `sessions` | notes of kind `session` |
   | `entities` | notes of kind `entity` (the graph's notes) |
   | `documents` | documents (32) |
   | `pictures` | chats that link an image, as step 3 |
   | `clips` | chats that link a voice clip or other sound, as step 3 |
   | `videos` | chats that link a video, as step 3 |
   | `media` | `pictures`, `clips` and `videos` together (step 3) |

   `archive` and `code` are views, not kinds (29 §1, 30 §5): each stands alone and is written exactly, with no
   space around it, and naming one with another value is the error below, which says they stand alone. Notes of kind `instruction` or `derived`, and the store's `key` and `picture_text`
   rows, have no value; a search without `scope` still finds them as before. An unknown value is the error naming
   `scope`, listing the values (`code` among them only while code memory is on).
6. **One value of the four kept scopes** (`chats`, `media`, `archive`, `code`) is answered exactly as in steps 1
   to 4, 29 §1 and 30 §5.
7. **Note kinds and documents.** The candidates are the notes of the named note kinds; documents come in only when
   `documents` is named, and then as in a search without `scope` (32 §6, the `documents` setting on). A document
   has no date, so with `after` or `before` no document is returned. `documents` alone searches documents only;
   when they cannot be searched (the `documents` setting off, the passage lane not `on`, a date window or a tag
   filter) the
   result is one item holding only `notice`: `documents were not searched: {reason}`.
8. **Media kinds.** As step 3, with the candidate files only those of the named media kinds (a file still scores by
   its own vector or by its exchange); a hit's `media` is one of them. Without the passage lane, as step 4.
9. **Both families at once.** A list with a note kind or `documents` and a media kind is searched as two searches
   (step 7 and step 8), and the two lists are merged by place: the first hit of the family of the first value, the
   first of the other, the second of the first, and so on; a note already in the list keeps its first place and
   is the copy found first, as it stands (so `chats,pictures` gives a chat both found without `media`, and
   `pictures,chats` gives it with `media`); then the limit on the merged list (a negative limit too). Each search is
   cut to the same limit first, so with `media_files` on several files of one chat can use up the media kinds' places. A `notice` from step 8 stays on its hit, also when the hit kept is the other family's copy (two
   notices are joined by `; `, a part both hold said once), and when the limit cuts its hit (it is then an item
   of its own); an item holding only a notice is not a hit: it comes after
   the merged hits.
