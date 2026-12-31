# 19 — Passage store, anchors and the embedding helper (contract)

Author: Harvey Rayhanson (Rayhanson-Git). A contract that fixes the shapes two releases build against, so they can be built separately and still fit. A
section is normative once it says so and names its acceptance file; the others are still draft. Kinds and passages are 18.

---

## 1. Passage store

**Normative.** Acceptance: `acceptance/store.yaml` (ST cases). Code: `src/store.rs`.

One SQLite file, `passages.db`, in the state folder (16 §1), never inside the vault or a synced folder. It is
derived data: deleting it loses nothing, and it is rebuilt from the notes with no cloud call. On POSIX the file
is created owner-only (mode 600); it holds vectors of private notes, the text of documents (32 §4) and the text read
inside pictures (33 §3). SQLite
keeps two files beside it while it is open, `passages.db-wal` and `passages.db-shm`, and gives them the mode
the store file has at that moment: so the file exists with mode 600 before SQLite first writes, and a `-wal`
or `-shm` file found with another mode is set to 600 at every open. It has these tables (and `keys`, 27 §5).

**`passages`**: one row per passage of a note or per window of a media file. Key: (`path`, `anchor`).

| Column | Meaning |
|---|---|
| `path` | vault-relative path of the note, media file or document |
| `anchor` | 18 §4 for a note; `m{n}` (n from 1) for the n-th window of a media file; `d{n}` for the n-th unit of a document (32 §3); `x{n}` for the n-th unit of the text read inside a picture (33 §3) |
| `seq` | position of the row within its file, from 0 |
| `kind` | 18 §1 for a note; `image`, `audio` or `video` for a media window; `document` for a document's unit; `picture_text` for a unit of a picture's text |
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

**`meta`**: `key`, `value` text pairs (the scan stamp of 20 §2, the documents stamp of 32 §5, the picture text
stamp of 33 §4).

**`document_text`**: one row per unit of a document (32). Key: (`path`, `anchor`).

| Column | Meaning |
|---|---|
| `path`, `anchor` | those of the unit's row in `passages` |
| `text` | the unit's text as it was given to the model, without the title |
| `cut` | 1 when the document's text was cut at the cap (32 §2), else 0 |

A unit of a picture's text (33 §3) keeps its text in this table too, with `cut` 0.

**`picture_read`**: one row per picture whose text was read (33 §3). Key: `path`.

| Column | Meaning |
|---|---|
| `path` | vault-relative path of the picture |
| `note_hash` | SHA-256 of the picture's bytes when it was read |
| `units` | the number of text units it gave; 0 for a picture without text |

- **window_hash(model, text)** = SHA-256, lowercase hex, of `{model id}` + LF + the exact text given to the
  model. A media window's "text" is `media` LF `{image|audio|video}` LF `{SHA-256 of the file's bytes}` LF
  `{window number}` LF `{window size in seconds (20 §1), 0 for an image}`, so a media row is keyed by content and
  never by path.
- **Rows are reused by `hash`.** A vector belongs to a window hash, not to a row. A window whose text did not
  change keeps its vector, whatever happened to the rest of the note; an edit to one exchange of a long chat
  embeds one window; a media file that moves keeps its vectors.
- **A picture's text rows are a set of their own** (33 §3). The rows of kind `picture_text` stand under the
  picture's path beside its media rows, and nothing below that speaks of "a file's rows" means them:
  `replace` neither removes nor returns them, the rows, the missing rows, the `note_hash` and the twin of a
  path are those of its other rows, and `files()` does not count them. They are written by
  `put_picture_text`, removed by `forget_picture_text` and `remove_picture_text` (33 §3), and leave with
  their path in `remove_missing`, which also forgets what was read of a picture that left.
- **replace(path, note_hash, rows)** replaces a file's rows as a set, in one transaction: afterwards the file
  has exactly the given rows, in the given order. A failure leaves the old rows.
- **replace_document(path, note_hash, rows, texts, cut)** does the same for a document and writes, in the same
  transaction, one `document_text` row per row: afterwards the document has exactly these rows and these texts.
  With no rows it has neither. `replace` and `remove_missing` remove a path's texts with its rows, and
  **remove_documents()** removes the rows and texts of every document (32 §5: a changed stamp, or the switch
  off); the text of a picture's unit stays.
- **What is removed is overwritten.** The store's connection runs with SQLite's `secure_delete` on, so the
  bytes of a removed row (a document's text among them) do not stay in the file's free space. **Known
  limit:** while another connection holds the store open (a day server), `passages.db-wal` can still hold
  an older image of a page until SQLite writes over that part of it or the last connection closes; ST-13
  reads the file after it closed. What the disk itself may still hold of an older copy is out of this
  code's reach. So is a nightly snapshot of the state folder (17 §3.1): it holds the store as it was when
  the snapshot was taken, and a text removed since then is still in it (32 §4).
- **put_vector(hash, model, vector)** scales the vector to unit length and stores it. An empty vector, a
  vector holding a value that is not finite, and a vector of length zero are refused (`InvalidData`); nothing
  is written. Storing a hash again replaces its vector.
- **remove_missing(present)** removes the rows of every path that is not in `present`. It is called only
  after a complete walk of the vault (the same condition under which 12 reports a note as deleted), never
  after a failed or partial read. Vectors are not removed: a vector without a row costs disk space only and is
  reused when its window comes back (an undo, a restored note).
- **files()** gives, per path, the number of rows and the number of rows whose hash has no vector yet.
- **Columns are only ever added.** Every statement names its columns, so a store written by a newer build,
  with columns this build does not know, opens and works.
- A `passages.db` that is not a database is an error naming the file (`InvalidData`); it is never replaced
  silently.
- The store is filled by a resumable pass (20): each run embeds what is missing and stops at its deadline.

## 2. Anchors

**Normative** from release V2; the reading rules are 22 §4.

An anchor names a passage inside a note: `head`, `t{n}` (a chat exchange, n = the turn number written in the
note), `s{n}` (a section), each optionally followed by `.{k}` for the k-th window. A reference is
`{path}#{anchor}`.

- Search returns, per note, up to three anchors of its best passages; a note's score is its best passage's.
- `read_note` with an anchor returns that unit only (the whole exchange or packed sections, tool turns
  included), bounded in size; without an anchor it behaves as today.
- An anchor that no longer exists resolves to the nearest earlier one in the note, and the result says so.

## 3. Embedding helper

**Normative.** Acceptance: `acceptance/helper.yaml` (EH cases). Code: `src/helper.rs`.

The model runs in `llama-server` (llama.cpp) as its own process; Enigma talks to it over loopback HTTP
(`POST /v1/embeddings`). Enigma never links the model, so a model crash cannot take an Enigma process down.
On macOS and Linux the command line of step 2 is read with `ps`; where that program is missing the process is unchecked
(§3.4). On Windows the same steps run with the system's own means: the server starts in a process group of its own with
no console window (§3.2 step 3); liveness is the process's own state, asked of the system, and a pid names one
process together with its creation time; the command line of step 2 is read once per process while it lives,
through CIM, within 2 seconds (or the query's budget when that is shorter), and compared without letter case,
quotes or `.exe` on both sides. A live recorded process whose command line could not be read in that time is
**unchecked**: it is never signalled and its lock is kept (§3.4), a start reads it again until it can be checked
and starts nothing beside it (step 2), and a query sends nothing (§3.6). Stopping (§3.4) and the guard (§3.5) have Windows sentences of their own.
The read of the command line waits for its reader no longer than that limit: a process the read left behind can
hold the pipe open, and the read then counts as not done in time.
The client goes to `127.0.0.1` directly: a proxy named in the environment (`ALL_PROXY`, `HTTP_PROXY`,
`HTTPS_PROXY`) is not used and no redirect is followed, so the text to embed never leaves for another host.

A failure is a **fault** with a message: `pin`, `start`, `server` or `deadline`. A **deadline** is an absolute
wall-clock time, handed down by whoever started the work (the night script, 20 §4).

### 3.1 Settings

| Variable | Meaning |
|---|---|
| `ENIGMA_EG2_SERVER` | the `llama-server` binary. Default: `llama-server`, found on `PATH`. |
| `ENIGMA_EG2_MODEL` | the text model file. Required. |
| `ENIGMA_EG2_MODEL_SHA256` | its pin: the SHA-256 the file must have. Required. |
| `ENIGMA_EG2_MMPROJ` | the media file (vision and audio parts). Needed for a full load. |
| `ENIGMA_EG2_MMPROJ_SHA256` | its pin. |
| `ENIGMA_EG2_IDLE_SECONDS` | seconds of idleness after which the server unloads the model. Default 300. |

Each setting is read from its switch first (22 §1: `eg2_server`, `eg2_model`, `eg2_model_sha256`, `eg2_mmproj`,
`eg2_mmproj_sha256`), when the switch file holds it, and from the variable otherwise; `ENIGMA_EG2_IDLE_SECONDS`
has no switch. The night (20 §4) and the day path (22 §3) read them the same way.
A required setting that is unset in both is a `pin` fault naming its switch and its variable:
`eg2_model is not set (the switch eg2_model, or the variable ENIGMA_EG2_MODEL)`. The **model id** is
`{file name of the text model without its extension}:{first 16 hex digits of its pin, lowercase}`.

### 3.2 start(state, settings, load, deadline)

`load` is `text` (queries) or `full` (the night: text, images, audio, video). Both use the same text weights,
so a query vector and a night vector are comparable. A start holds `helper.start.lock` in the state folder
while it runs, waiting for it until the deadline (still held then → a `start` fault, nothing started): a
query's start under way (22 §3 step 3) is never stopped by it and never runs beside it.

1. **Pins.** The SHA-256 of every file to be loaded is computed and compared with its pin (hex, case ignored).
   A missing file, a missing pin or a mismatch is a `pin` fault. Nothing is started.
2. **One instance.** `helper.lock` in the state folder is JSON: `{pid, port, load, model, server, started}`.
   `started` is the server's creation time as the system reports it (Windows, macOS and Linux), written at the
   start; a lock without it (an older build, or a system that does not report the time) is checked by the command
   line alone. A live process whose creation time is known and is not the recorded one is another program that
   got the pid: it is not the server, and its command line is not read. A live process with the recorded
   creation time whose command line cannot be read (not in time, no program to read it with, or an empty line,
   as a process with more rights gives) is unchecked (§3) on every system. When the lock
   names a live process whose command line contains `server` and `--port {port}`, whose model id is the one asked for, whose load
   covers the one asked for (`full` covers `text`) and which answers `GET /health` with 200 within 2 seconds,
   `start` **attaches** to it and starts nothing. Otherwise the leftover is stopped (§3.4) and the lock removed.
   A lock whose pid is dead, or is some other program, is only removed: a process that is not the recorded
   server on the recorded port is never signalled. A live recorded process that is unchecked (Windows, §3) is
   read again until it can be checked; still unchecked at the deadline or after 120 seconds, whichever is sooner,
   it is a `start` fault, `the recorded model server could not be checked`, and nothing is started beside it.
3. **Start.** A free loopback port is taken. The server is started in its own process group with exactly
   `-m {model} [--mmproj {media file}] --embedding -c 8192 -b 8192 -ub 8192 -np 1 --video-fps 1 --host 127.0.0.1
   --port {port} --sleep-idle-seconds {idle} --offline --no-webui` (`--mmproj` for a full load only). Its output
   goes to `helper.log` in the state folder, replaced at each start. On Windows the server inherits no handle of
   the starting program's standard input, output or error: a client that reads that program's output to its end
   gets the end when the program exits, while the server runs on. The lock is written. The server is ready
   when `GET /health` answers 200. If it is not ready by the deadline or within 120 seconds, whichever is
   sooner, it is stopped, the lock is removed and the result is a `start` fault. A server that exits before
   it is ready is started once more on another port (another program can take the free port before the server
   binds it); a second exit is a `start` fault.

The batch flags are measured, not taste: video fails at the server's default batch of 512. `--sleep-idle-seconds`
makes a server that lost its owner unload the model by itself.

### 3.3 embed(inputs, deadline) → vectors, prompt tokens

One `POST /v1/embeddings` with `{"input": [...], "encoding_format": "float"}`. An input is a string, or
`{"content": [part]}` for media. The call is refused with a `deadline` fault, without a request, when the
deadline has passed; the request's timeout is the time left (at most 600 seconds). A reply that is not 200,
cannot be read, or holds another number of vectors than inputs is a `server` fault carrying the server's
message cut to 200 characters; a request cut off by the deadline is a `deadline` fault.

| Input | Shape |
|---|---|
| document | the string `title: {note name} \| text: {passage}` |
| query | the string `task: search result \| query: {text}` |
| image | part `{"type": "image_url", "image_url": {"url": "data:{mime};base64,{bytes}"}}` |
| audio | part `{"type": "input_audio", "input_audio": {"data": "{base64}", "format": "wav"}}`; mono, 16 kHz |
| video | part `{"type": "input_video", "input_video": {"data": "{base64}"}}` |

(In this table `\|` stands for one plain `|`.)

Media takes no prefix.

### 3.4 stop, stop_leftover(state)

The server's process group gets SIGTERM; if the server is still alive after 5 seconds, and the process at the
pid is still the recorded server by the check of §3.2 step 2 (the pid may have gone to another program in
those seconds), SIGKILL. When that check cannot be made then (the process is unchecked, §3), there is no second
signal and the lock stays, and a `start` launches nothing beside it: it fails as in §3.2 step 2. Windows has no
SIGTERM: the server and every process it started are ended at once (`taskkill /T /F`). `stop` first checks, as
§3.2 step 2 does, that the process at the pid is still the server this helper started or attached to: one that is
not is never signalled. An unchecked recorded
process (§3) is not signalled and its lock stays. **A check for a stop that cannot be made is made again**, at
most 5 times in all, a fifth of a second apart, before the stop treats the process as unchecked: one slow read
of a command line (Windows, 2 seconds each) must not leave a server loaded that the next read would have
known. This holds for the check before the first signal and for the one before the second. The lock is
removed when it still names this server: once this one died, a query may have started and recorded its own
(22 §3), which is left running and recorded. `stop_leftover` does the same from the lock file alone and
reports whether there was one; the reranker's server (40 §4) is stopped with it. In this release the night is the only owner, so stopping an attached helper
stops the server too.

### 3.5 guard(state, deadline)

A background check, once a second, for a process that must not outlive its night: when the deadline is 15
seconds past, or the process that started this one is gone (the night script was killed; on Windows this is
not checked, so only the deadline counts), it stops the
server (§3.4) and a document converter that is still running (32 §2 step 6), and ends the process with exit code 75. Together with the idle unload this is what leaves no
loaded server behind, whichever of the script, the helper's owner or the server is killed.

### 3.6 Queries: absent or slow

With the switch `query_server` on, the day path may also start a text-load server; that is 22 §3. This
section is the attach-only rule both build on.

`query_vector(state, text, budget)` gives the query's vector or nothing. It reads the lock and makes one
request; it never starts a server, never fails and never takes longer than the budget. No lock, a pid that is
not the recorded server (the query text is sent to that server or to nobody), an unchecked one (§3), a refused connection, a slow or
bad reply: nothing. The caller then answers the way it does today and says that
meaning search was not used. Search calls it only when the passage lane is switched on (22 §2); with the lane
off, search answers exactly as before whether or not a helper exists.

## 4. Hook output budget

**Normative** from release V2 as 23 §3 sets it out.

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
