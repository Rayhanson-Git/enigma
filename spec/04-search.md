# 04 — Search

Hybrid retrieval behind `search_brain` and `context_bundle`: a keyword lane
(BM25L) and a vector lane (Smart Connections vectors where fresh, a local
same-model fallback elsewhere), fused by Reciprocal Rank Fusion, with a
substring lane as fallback when the keyword lane finds nothing. Everything is
recomputed per query from the current vault; only vectors are cached.

Acceptance: `search.yaml` (BM-*, SE-*, HY-*, EM-*, SC-*).

## 1. Constants

| Name | Value |
|---|---|
| Skipped folder names | `.obsidian`, `.trash`, `.git` |
| BM25 variant | BM25L, k1 = 1.5, b = 0.75, delta = 0.5 |
| Lane depth | 50 (each lane keeps at most 50 paths) |
| RRF constant k | 60 |
| Default search limit | 20 |
| Excerpt fallback length | 120 characters |
| Title-match excerpt | `(title match)` |
| Fallback vector cache | `fallback_embeddings.json` in the state dir (16 §5) |
| Smart Connections folder | `.smart-env/multi`, files `*.ajson` |
| Smart Connections key prefix | `smart_sources:` |
| Model key | `TaylorAI/bge-micro-v2` |

## 2. Note walk

walk(folder) yields `(absolute path, rel path)` pairs:

1. Base: if folder is null or empty, the vault root; otherwise folder resolved
   per 03 §2 (an escaping folder fails with the escape error). The `folder` of a
   tool call is first put into the letters it has on the disk, where that takes
   others for them too (HY-14); a folder Enigma names itself is not.
2. Recursively list every entry under base whose name matches `*.md` (case
   sensitive on POSIX, case-insensitive on Windows). Names starting with a
   dot match and dot-folders are descended into. Symbolic links to files are
   included; symbolic links to directories are not descended into. A
   directory whose name ends in `.md` is also yielded (edge case Q11). A base
   that does not exist or is not a directory yields nothing.
3. rel = the path relative to the **vault root** (not to base), components
   joined with `/`.
4. Skip the entry if any component of rel (including the file name) is
   `.obsidian`, `.trash` or `.git`. Nothing else is skipped here (for
   example `.smart-env` notes are walked).
5. Yield in path order (00 §3.3).

## 3. Candidate notes

candidates(tags, folder) → ordered list of `(rel, text)`:

- For every walked note (walk(folder)), read its text leniently (00 §3.1).
- If tags is a non-empty list, keep the note only when the set of casefolded
  tags is a subset of the casefolded str_list(parse(text)["tags"]) (03 §6).
  A scalar `tags: solo` counts as `[solo]`. Matching is case-insensitive:
  `[grid]` and `[GRID]` select the same notes; `[grid, nope]` selects none.
- A null or empty tags list applies no filter.

## 4. BM25L keyword lane

**tokenize(text)**: lowercase the text (00 §3.3), then take every maximal run
of ASCII `a-z` and `0-9` characters, in order. Example:
`Lighthouse-Grid Pipeline!` → `[lighthouse, grid, pipeline]`. Non-ASCII
letters split tokens.

**rank(corpus, query, limit)** with corpus an ordered `rel → text` map:

1. Empty corpus: `[]`.
2. Tokenize every document (in corpus order) and the query. A document's
   tokens are those of its text, followed by the tokens of its title (the
   file name without `.md`) three more times: the title says what the note
   is about, so its words weigh more.
3. N = number of documents; dl(d) = token count of d; avgdl = total tokens /
   N; df(t) = number of documents containing t; tf(t, d) = occurrences of t
   in d.
4. idf(t) = ln(N + 1) − ln(df(t) + 0.5) for every token t that occurs in the
   corpus; a query token that occurs nowhere has idf 0.
5. score(d) = sum over the query tokens q, **in order and with repeats**, of

   idf(q) × (k1 + 1) × (c + delta) / (k1 + c + delta),
   where c = tf(q, d) / (1 − b + b × dl(d) / avgdl).

   All arithmetic is 64-bit floating point. A document without q gets 0 for
   that term. The score levels off as tf grows, so a very long note cannot
   win only because it repeats a word many times. If avgdl is 0 the scores are NaN and nothing passes step 7.
6. Sort documents by score descending, stable (equal scores keep corpus
   order).
7. Keep scores strictly greater than 0; return the first limit
   `(rel, score)` pairs.

**Cost.** rank needs tf and df only for the query's tokens, so no other
token of a document is kept. Its work grows with the text of the corpus and
with the length of the query, never with one times the other: a document's
token is matched to the query's different tokens in one step however many
there are (up to 16 are simply looked through). What rank holds in memory
follows the same rule: per document one count for each different query token
the document has, and none for a token it does not have, so a long query over
many notes holds no more than the notes' own words. No query is cut short.
The sum of step 5 still runs over the query tokens in order and with repeats.

Examples: in `{a.md: "the lighthouse grid pipeline ingests outage data",
b.md: "an unrelated note about weather patterns"}` the query
`lighthouse pipeline` returns `[a.md]` only; `zephyr` ranks a note containing
it first; an unknown term returns `[]`.

## 5. Local vectors and the fallback cache

**cosine(a, b)** = dot / (|a| × |b|), where dot sums products over positions
present in both vectors (the shorter length) and each norm is over that
vector's full length. If either norm is 0 the result is 0.0.

**content hash**: lowercase hex SHA-256 of the UTF-8 bytes of the note text as
read leniently (newlines normalised). The text embedded is the whole note
text, frontmatter included.

**Vector cache files** (fallback cache here, entity cache in 07) share one
loader and saver; their format is in 16 §5.

- load(path): if the file cannot be stat-ed, `{}`. If this process already
  parsed this path and its (modification time in nanoseconds, size) is
  unchanged, return a copy of the remembered map. Otherwise read and parse
  it; on a read or JSON error return `{}` (and remember nothing). On success
  remember (stamp, map) and return a copy. Callers mutate their copy; an
  unsaved mutation never affects later loads.
- save(path, map): create a temp file in the same folder named
  `{file name}.` + random characters + `.tmp`, write the map as compact File
  JSON (16 §3.2), close, then atomically rename it over path. No lock retry.
  On any failure delete the temp file and surface the error (the old file is
  untouched). After success remember the new stamp and map.

**partition(note_texts)**:

1. sc = Smart Connections vectors (§6).
2. note_texts: the given ordered `rel → text` map, or, when not given, every
   walked note of the whole vault (walk(null)), read leniently, in walk
   order.
3. cache = load(`<state dir>/fallback_embeddings.json`).
4. For each rel in note_texts order: if sc has rel and it is fresh, its
   vector is used; else if cache has rel and that entry's `hash` equals the
   content hash, the cached `vec` is used; else rel is **stale**.

**note_vectors(note_texts, persist = true)**:

1. Partition.
2. If any note is stale: embed all stale texts in one batch (stale order),
   add each vector to the result (after the non-stale ones) and set
   cache[rel] = `{"hash": content hash, "vec": vector}`; then, if persist,
   save the whole cache (including entries for notes that no longer exist;
   nothing is pruned here).
3. Return the ordered `rel → vector` map: non-stale notes in note_texts order,
   then stale notes in stale order.

A second call with nothing changed embeds nothing. `persist=false` (dry
runs) embeds in memory and writes no file.

**stale_notes()**: the stale list of partition(whole vault). Read-only: never
embeds and never creates or writes the cache file.

## 6. Smart Connections reader

Reads the vectors the Smart Connections plugin stores in the vault.

1. Folder `<root>/.smart-env/multi`. Not a directory: `{}`.
2. Files directly in it whose name matches `*.ajson`, sorted by name.
3. Parse each file (memoised per path by (mtime ns, size), like §5, including
   failed parses):
   - Read leniently; split into lines; strip each line; drop lines that are
     empty after strip; from each remaining line remove all trailing `,`
     characters.
   - Join the lines with `,` and wrap in `{` … `}` (no lines: `{}`); parse as
     one JSON object. Duplicate keys: the last occurrence wins (so a later
     line for the same key supersedes earlier ones). Parse failure: the file
     contributes `{}`.
4. For each file in order, for each key in that file's object order:
   - skip keys not starting with `smart_sources:` (e.g. `smart_blocks:…`);
   - skip entries that are not objects, entries without a truthy `path`,
     and entries whose `embeddings` object lacks a truthy
     `TaylorAI/bge-micro-v2` member containing a `vec` member;
   - skip if `<root>/<path>` is not a regular file;
   - at = `last_embed.at` (missing object or member: 0); mtime_ms = the note
     file's modification time in seconds (64-bit float) × 1000;
   - result[path] = `{"vec": vec, "fresh": at >= mtime_ms}`. A later file
     overrides an earlier one for the same path.

`path` is used verbatim as the rel key. Example (one line of an `.ajson`
file):

```text
"smart_sources:Daily.md": {"path": "Daily.md", "embeddings": {"TaylorAI/bge-micro-v2": {"vec": [0.1, 0.2, 0.3]}}, "last_embed": {"at": 1783000000000}},
```

## 7. Hybrid search

Release V2 adds an optional third lane, the passage lane, on under `full` and off under `lite` (22 §1, §2). With it off, this section is the
whole of `hybrid`.

hybrid(query, tags = null, folder = null, limit = 20) → list of
`{path, excerpt}`:

1. C = candidates(tags, folder) (§3). If C is empty return `[]`.
2. corpus = C as an ordered `rel → text` map; candidate set = its keys.
3. Keyword lane K = the rels of rank(corpus, query, 50).
4. Vectors V = note_vectors(note_texts, persist = true) where note_texts is
   corpus when there is no filter (tags null or empty and folder null or
   empty), and not given otherwise — a filtered search therefore reads and
   may embed the **whole vault** (edge case Q8).
5. q = the embedding of query (always computed, even for an empty query).
6. Vector lane S: for each `(rel, vec)` of V in V's order with rel in the
   candidate set, score cosine(vec, q); sort by score descending (stable);
   keep scores strictly greater than 0; first 50 rels.
7. Lanes = [K, S]; if K is empty, append the substring lane (below).
8. fused = RRF(lanes) with every score of a rel that starts with
   `Claude/Graph/` multiplied by 0.5 before sorting (an entity note is
   generated from other notes, so the note someone wrote comes first), then
   take `fused[:limit]` with slice semantics:
   limit ≥ 0 keeps the first limit items; a negative limit drops |limit|
   items from the end (edge case Q7).
9. Return `{"path": rel, "excerpt": excerpt(text, rel, query)}` for each.

**RRF(lanes)**: for each lane in order, for each item at 1-based rank r,
add 1 / (60 + r) to the item's score (64-bit float, accumulated in lane
order). Items are kept in first-seen order; the result is sorted by score
descending, stable on first-seen order.

**Substring lane** (only when K is empty): ql = lowercase(query); iterate the
corpus entries sorted by rel (plain code-point string order, not path order);
include rel if ql occurs in lowercase(stem), or in lowercase(line) for any line
of the full text (frontmatter included); stop after 50.

**excerpt(text, rel, query)**:

1. ql = lowercase(query); stem = the last `/`-component of rel minus its
   last 3 characters.
2. If ql occurs in lowercase(stem): `(title match)`.
3. Otherwise, for the lines of body(text) (03 §6): the first line whose
   lowercase contains ql, stripped.
4. Otherwise the first line of body(text) that is non-empty after strip,
   stripped, truncated to its first 120 characters.
5. Otherwise `""`.

An empty query therefore yields `(title match)` for every hit.

Examples (fixture mini vault, 00 and acceptance README):

| Query | Result |
|---|---|
| `ingestion pipeline` | first hit `{"path": "Projects/Lighthouse Grid.md", "excerpt": "Grid outage ingestion pipeline with a queue-free architecture."}` |
| `e` with tags `[grid]` | exactly `[Projects/Lighthouse Grid.md]` (no BM25 token, substring lane) |
| `port` over `aaa.md "an important announcement was made"` and `zzz.md "the port of hamburg is busy"` | zzz.md present, aaa.md absent (BM25 has hits, so no substring lane) |
| `weekly` on `Claude/Sessions/Weekly Review.md` | excerpt `(title match)` |
| unrelated query on `---\ntags: [x]\n---\n\n# Title Line\n\nReal content here.\n` | excerpt `# Title Line` |
| frontmatter-only note | excerpt `""` |

## 8. Cost notes (informative)

Each query re-reads candidate notes, re-tokenizes and re-ranks; vectors are
re-read from the memoised caches and only stale notes are embedded. A vault
of a few thousand notes is the design target. With `search_cache` on (§9)
that work is done once per note and again only for a note whose file changed.

## 9. Per-note search cache

**Normative.** Acceptance: `acceptance/search_cache.yaml` (SC cases). Code:
`src/note_cache.rs`, `src/search.rs`. Switch: `search_cache` (22 §1), on in both
modes. With the switch off nothing of this section runs.

A search reads, tokenizes and hashes every candidate note. With the switch on,
the server process keeps that work per note and repeats it only for a note
whose file changed.

1. **Same answers.** With the switch on, `search_brain`, `context_bundle` and
   the similar-notes line of a write (31 §6) return exactly what they return
   with it off: the same hits in the same order with the same excerpts,
   anchors, `why`, `facts`, `code` and notices, and the same errors, for every
   mix of tags, folder, scope, date window, router mode and archive list, on
   the first call and on every later one. BM25L scores are the same 64-bit
   values: the formula of §4, summed over the query tokens in the same order,
   with the same N, avgdl and df, and the same stable order of ties.
2. **What is kept**, per note, in the memory of the process only; nothing is
   written to disk:
   - its text, as §3 reads it;
   - its token counts of §4 step 2 (text and weighted title) as
     (word number, count) pairs sorted by word number, over one list of words
     shared by all kept notes; they are counted the first time the note is
     ranked;
   - its content hash (§5), worked out the first time it is needed.
3. **When a kept note answers.** A note's file is known by its modified time
   in nanoseconds and its size and, where the system has them, its change
   time, device and inode. The kept text is given out only while all of these
   are the same; otherwise the note is read again exactly as without the
   cache. A note is kept only when both its modified time and its change
   time lie at least 2 seconds before the moment it was read: a file clock
   may tick only once a second or two, and a change of the same size in the
   tick of the last one would leave every one of these the same. A note
   changed more recently, or dated ahead of the clock, is read on each
   search until it has been left alone that long; the read that finds it so
   replaces what was kept for it. Until then the text kept before the change
   stays in memory, counted in the 64 MB of rule 6, and is never given out.
   A note whose bytes are not on this
   machine (24 §2) is never answered from the cache: it goes through the read
   of 24 §2 with its skip and its count, or without the guards through the
   plain read and its error. A read that fails keeps nothing. On a system
   that gives a file no change time, device and inode (Windows), a note
   rewritten to the same size with its modified time put back could not be
   told from the old one: there no note is kept at all, every note is read
   as without the cache, and the switch changes nothing.
4. **Whose counts.** Token counts and the hash are used for a (path, text)
   pair only when the text handed in is byte for byte the kept text of that
   path. Any other text (a note read without its archived exchanges, 29 §1;
   an archived exchange of `scope=archive`) is tokenized and hashed as
   without the cache.
5. **Phrase lane.** The lane's rule is unchanged (§7, 30 §2). Before a kept
   note is searched line by line, its words decide whether a line could hold
   the lowercased query at all. For each maximal run of `a-z0-9` in it: a run
   with another character on both sides must be one of the note's tokens; a
   run that starts the query must end a token, a run that ends it must begin
   one, and a query that is one run must lie inside a token. A run that more
   than 32 listed words could complete decides nothing. A note that fails is
   not searched line by line; its title is still tested. The lane's result is
   the same.
6. **Leaving and bounds.**
   - After a walk of the whole vault, the kept notes that were not walked are
     dropped. A walk of one folder drops nothing; a search narrowed to a
     folder still walks the whole vault for its vectors (§7), and that walk
     drops them. A search that asks for no vectors (30 §2) walks its folder
     only and drops nothing.
   - At most 64 MB of note text is kept; a note that does not fit is read
     each time, as without the cache.
   - The list of words is counted each time it has doubled (never below
     50,000 words): when fewer than half of its words are still in a kept
     note, everything kept is dropped and the next search keeps it again.
   - When the cache has not been used for 15 minutes, everything kept is
     dropped, so a server that sits idle gives the memory back. A use is a
     note kept, a kept note given out (to a search or to a tool of rule 7)
     or a search's counts taken, so a search that ranks nothing, or a
     server that only lists tasks, does not lose the notes under it. One
     thread of the process looks once a minute; it ends when it has dropped
     what was kept, and the next use of the cache starts it again.
   - One process keeps the notes of at most 4 vaults; one more drops the
     others.
7. **Other tools.** With the switch on, `list_tasks`, `query_notes`,
   `get_backlinks` and `recall_bundle` take a walked note's kept text when
   rule 3 allows it and read the note as before when it does not; they keep
   nothing themselves. `organize_vault` reads the whole vault through rules 3
   and 4 once a search of the same process has kept notes; a process that
   never searched (a night run) keeps none. Their results are the same.
8. **Many calls at once.** Tool calls may run at the same time. What is kept
   changes under one lock that is never held while a model embeds. A kept
   note never changes once made, and a search takes its notes and its word
   numbers under one hold of the lock, so it finishes with what it started
   with even when the cache is emptied meanwhile. The phrase lane decides
   which notes their words rule out (rule 5) inside one hold too: a note
   whose words another search counts meanwhile is never tested against a
   list of words taken before that.
