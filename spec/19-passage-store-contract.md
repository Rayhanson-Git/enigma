# 19 — Passage store, anchors and the embedding helper (contract)

Author: Harvey Rayhanson (Rayhanson-Git). A contract that fixes the shapes two releases build against, so they can be built separately and still fit. A
section is normative once it says so and names its acceptance file; the others are still draft. Kinds and passages are 18.

---

## 1. Passage store

**Normative.** Acceptance: `acceptance/store.yaml` (ST cases). Code: `src/store.rs`.

One SQLite file, `passages.db`, in the state folder (16 §1), never inside the vault or a synced folder. It is
derived data: deleting it loses nothing, and it is rebuilt from the notes with no cloud call. On POSIX the file
is created owner-only (mode 600); it holds vectors of private notes. It has three tables.

**`passages`**: one row per passage of a note or per window of a media file. Key: (`path`, `anchor`).

| Column | Meaning |
|---|---|
| `path` | vault-relative path of the note or media file |
| `anchor` | 18 §4 for a note; `m{n}` (n from 1) for the n-th window of a media file |
| `seq` | position of the row within its file, from 0 |
| `kind` | 18 §1 for a note; `image`, `audio` or `video` for a media window |
| `date` | the passage's own date (a chat exchange), else the note's date (20 §2), else null. Never a file time. |
| `note_hash` | SHA-256 (lowercase hex) of the file's raw bytes when the rows were written |
| `hash` | the window hash: what was given to the model (below) |

**`vectors`**: one row per window hash. Key: `hash`.

| Column | Meaning |
|---|---|
| `hash` | the window hash |
| `model` | model id (§3): the model file's name and the first 16 hex digits of its SHA-256 |
| `dim` | number of values in the vector |
| `vector` | unit-length 32-bit floats, little endian |

**`meta`**: `key`, `value` text pairs (the scan stamp of 20 §2 and the self-check vectors' names).

- **window_hash(model, text)** = SHA-256, lowercase hex, of `{model id}` + LF + the exact text given to the
  model. A media window's "text" is `media` LF `{image|audio|video}` LF `{SHA-256 of the file's bytes}` LF
  `{window number}` LF `{window length in seconds, 0 for an image}`, so a media row is keyed by content and
  never by path.
- **Rows are reused by `hash`.** A vector belongs to a window hash, not to a row. A window whose text did not
  change keeps its vector, whatever happened to the rest of the note; an edit to one exchange of a long chat
  embeds one window; a media file that moves keeps its vectors.
- **replace(path, note_hash, rows)** replaces a file's rows as a set, in one transaction: afterwards the file
  has exactly the given rows, in the given order. A failure leaves the old rows.
- **put_vector(hash, model, vector)** scales the vector to unit length and stores it. An empty vector, a
  vector holding a value that is not finite, and a vector of length zero are refused (`InvalidData`); nothing
  is written. Storing a hash again replaces its vector.
- **remove_missing(present)** removes the rows of every path that is not in `present`. It is called only
  after a complete walk of the vault (the same condition under which 12 reports a note as deleted), never
  after a failed or partial read. Vectors are not removed: a vector without a row costs disk space only and is
  reused when its window comes back (an undo, a restored note).
- **coverage()** gives, per `kind`, the number of rows and the number of rows whose hash has a vector.
- **Columns are only ever added.** Every statement names its columns, so a store written by a newer build,
  with columns this build does not know, opens and works.
- A `passages.db` that is not a database is an error naming the file (`InvalidData`); it is never replaced
  silently.
- The store is filled by a resumable pass (20): each run embeds what is missing and stops at its deadline.

## 2. Anchors

An anchor names a passage inside a note: `head`, `t{n}` (a chat exchange, n = the turn number written in the
note), `s{n}` (a section), each optionally followed by `.{k}` for the k-th window. A reference is
`{path}#{anchor}`.

- Search returns, per note, up to three anchors of its best passages; a note's score is its best passage's.
- `read_note` with an anchor returns that unit only (the whole exchange or packed sections, tool turns
  included), bounded in size; without an anchor it behaves as today.
- An anchor that no longer exists resolves to the nearest earlier one in the note, and the result says so.

## 3. Embedding helper

The model runs in `llama-server` as its own process; Enigma talks to it over loopback HTTP
(`POST /v1/embeddings`). Enigma never links the model.

- **One instance.** A lock file in the state folder holds the helper's pid and port. A second start attaches to
  the first. The helper listens on 127.0.0.1 only.
- **Two loads.** Queries need the text file only; the night loads the media file too. Both use the same text
  weights, so a query vector and a night vector are comparable.
- **Idle.** The helper is started with an idle timeout and unloads the model by itself; the next request
  reloads it.
- **Text shape.** Documents are sent as `title: {note name} | text: {passage}`, queries as
  `task: search result | query: {text}`; media is sent without a prefix.
- **Deadline.** The night script hands down one absolute deadline for the whole night. The helper's client
  checks it before every batch, stops cleanly when it has passed, and the next run resumes from the store.
- **Absent or slow.** When the helper cannot be started or does not answer within the query budget, search
  answers the way it does today and says that meaning search was not used. A helper crash can never take the
  MCP server down.
- **Pins.** The server binary and the model files are pinned by version and SHA-256; the helper runs offline.

## 4. Hook output budget

| Block | Cap | Where |
|---|---|---|
| open profile | 4,000 characters | plain text every session and subagent already loads |
| personal profile | 8,500 characters | printed by the session-start hook, only where Enigma can tell who is listening |
| health line | one sentence | only when the night has a problem |
| repository brief | set with its release | on first touch of a listed repository |

A block over its cap is cut at the last complete line and reports that it was cut.

## 5. Cutover rules

- All hook-side gating (Claude Code, Codex, OpenClaw-launched and Hermes sessions) is built into one binary and
  ships switched off. A switch file in the state folder turns parts on; no server restart is needed for it.
- An installed binary is replaced by rename only, from a plain terminal script that first backs up every file
  it will touch and whose rollback restores every one of them. A staged build (01 §10) is installed by that
  move and by nothing else.
- A cutover ends with a check that no server of the old build is still running.
- New night parts ship switched off and are turned on one night apart, so a bad night names its cause.
