# 35 — Search without the small model: the note lane from the passage store

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/note_lane.yaml` (NL cases).
Code: `src/lane.rs` (`note_lane`), `src/search.rs`. Switch: `note_lane` (`on`, `off`; on under `full`, off under `lite`, 22 §1).

The released 2.0 setup runs on the Google model (EmbeddingGemma 2) only: the old small model (`src/embed.rs`,
04 §5) does no work there. The owner decided this on 19 Nov 2026, after he saw the toolshed check's store arms
(30 §1, TS-18) measured on a vault copy. He accepted that the Google-only methods miss the written marks by
small margins; the marks stay in the specs as written, and the measured numbers stay in the data folder.

With `note_lane` off every answer and every file is exactly as before this section.

## 1. The note lane

Wherever search asks the small model's note lane (04 §5), a search with `note_lane` on uses the **note lane**
instead: the `meaning` lane where the router opens it (30 §2; always under `off`, `shadow` and `all`), and the
places of the candidates the passage ranking did not place (22 §2 step 4). Its name in `why` stays `meaning`.

1. **Query vector.** The vector the passage lane already got for this search from the model server (22 §2 step
   1). The note lane never embeds anything itself.
2. **Rows.** The rows of the passage store (19 §1) that the passage lane may score in a plain search: the query
   vector's model and length, a passage of a note (no key, media, document or picture-text row), not of an
   archived exchange (29 §1), of a candidate note of this search (04 §3) whose bytes now have the rows'
   `note_hash`. A note with no such row gets no place from this lane; it can still be found by its words.
3. **Scores.** A row scores the dot product of its vector and the query vector scaled to unit length; a note
   scores the **mean** of its rows' scores. Notes with a score above zero are ranked by score, then by path, and
   the lane keeps at most 50 (the small-model lane's depth).
4. **The small model is never asked.** With the switch on, no search, `context_bundle` or `similar_on_write`
   (31 §6) works out note vectors with the small model, embeds the query with it, or loads it, whatever the
   router, the scope, the filters or the search cache.
5. **No query vector, no meaning search.** When this search has no query vector (the passage lane is off or
   was not run, the model server gave none) or the store cannot be read (there is none, it is unreadable), there
   is no `meaning` lane and no place is taken from it: the search answers from its words (and the phrase lane
   by the router's rule), and the first note has one `notice`: `meaning search was not used: {reason}`. It
   stands instead of the passage lane's notice (22 §2 step 7), whose reason is the same. A media search
   that falls back (22 §5 step 4) does not run the passage lane: its reason is `the passage lane is not run
   in this search`, and this notice stands after the media notice in the same `notice`, joined by `; `.
   Search never falls back to the small model while the switch is on.

**What this means for a note.** A note written or changed since the night has no fresh row, so it has no
meaning place until the next night has read it; it is found by its words meanwhile. A system without the
Google model (no model server, no store) has no meaning search at all with this switch on.

**Measured and product alike.** The toolshed check's `mean of passages` arm calls this lane; its other two
shapes (the best and the first passage) are measured only.

## 2. Nothing works out small-model vectors for search

With `note_lane` on, the work that exists only to feed the small-model lane of search is left out; with it off
everything below runs as before.

- **The index step** (06 §4) works out no note vectors after indexing and writes no `fallback_embeddings.json`
  for it; `enigma-mcp index` does not load the small model.
- **`enigma-mcp evals`** (13 §5) does not load the small model: its searches never ask it.
- **The organizer's refresh after a move** (09 §3, 30 §2) works out no note vectors; `cache_rebuilt` still says
  that the graph was rebuilt. The organizer's own vote (09 §2) and consolidation's entity vectors (07 §2.2) are
  not search and are unchanged here (34 moves them).

## 3. Health

With `note_lane` on, the Librarian's `stale_embeddings` (08 §4) counts nothing, since no search reads the small
model's vectors: its value is the string `not applicable`, and the report's health line shows
`stale_embeddings not applicable` with no mark. With the switch off it is the count of 08 §4.

## 4. The lanes line

With `note_lane` on, the lanes line of `librarian_status` (30 §6) names the meaning lane `meaning from the
store` while `search_lane` is `shadow` or `on`, and leaves it out while `search_lane` is `off` (there is then no
query vector, §1 step 5): for example `words, meaning from the store, passages; router on; scopes chats, media,
archive`. With the switch off it is 30 §6.
