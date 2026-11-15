# 19 — Passage store, anchors and the embedding helper (contract)

Author: Harvey Rayhanson (Rayhanson-Git). **Draft contract. Nothing here is built.** It fixes the shapes the next
two releases build against, so they can be built separately and still fit. It becomes normative, section by
section, when that section's acceptance file is added together with its code. Kinds and passages are 18.

---

## 1. Passage store

One SQLite file, `passages.db`, in the state folder (16 §1), never inside the vault or a synced folder. It is
derived data: deleting it loses nothing, and it is rebuilt from the notes.

| Column | Meaning |
|---|---|
| `path` | vault-relative note path |
| `anchor` | 18 §4 |
| `kind` | 18 §1 |
| `date` | the passage's own date (a chat exchange), else the note's |
| `hash` | SHA-256 of `{model id}` + LF + the exact text given to the model |
| `model` | model id, including file precision and window size |
| `vector` | unit-length 32-bit floats, little endian |

- **Rows are reused by `hash`.** A window whose text did not change keeps its vector, whatever happened to the
  rest of the note; an edit to one exchange of a long chat embeds one window.
- A note's rows are replaced as a set when its passages change; rows of notes that no longer exist are removed
  by the same pass that would report them as deleted (12), never by a failed or partial read.
- Media files get one row per window (an image; a 1 frame per second video window; a 16 kHz mono audio window)
  with `anchor` `m{n}`. Text passages and media share the one vector space.
- The store is filled by a resumable pass: each run embeds what is missing and stops at its deadline (§3).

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
