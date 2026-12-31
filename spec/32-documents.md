# 32 — Documents: PDFs and other files, embedded and found

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/documents.yaml` (DC cases).
Code: `src/documents.rs`, `src/store.rs`, `src/night_embed.rs`, `src/lane.rs`, `src/search.rs`, `src/reader.rs`.
Switch: `documents` (`on`, `off`; on under `full`, off under `lite`, 22 §1).

The night embeds notes, chats, pictures, sound and video (20). Any other file was counted and not embedded, so a
PDF or a spreadsheet export in the vault could not be found. With `documents` on, the text of such a file is
taken out at night, cut into units, embedded by the same local model and found by a plain search. With the
switch off, as under `lite`, the night and every answer are exactly what they were, and no document's
text is kept (§5).

---

## 1. What a document is

**doc_type(path)** by the file name's extension, case ignored:

| Type | Extensions | Its text comes from |
|---|---|---|
| `pdf` | pdf | `pdftotext` (`ENIGMA_PDFTOTEXT`, default `pdftotext` on `PATH`): `-enc UTF-8 -q {file} -` |
| `rich` | doc, docx, rtf, odt, htm, html, webarchive; on macOS only | `textutil` (`ENIGMA_TEXTUTIL`, default `/usr/bin/textutil`): `-convert txt -stdout -noload -nostore {file}` |
| `text` | txt, csv, tsv, json, yaml, yml, toml, xml, canvas, base, log, js, ts, py, rs, sh, css | the file, read as text |

- A file in a folder whose name starts with `.`, or whose own name does, has no document type: that is a
  program's data (a plugin's index of every note), not something the owner wrote or kept.
- Neither has what a program wrote from the chats and notes. A `.json` file directly in a folder named
  `_source-export` is an export's data (21 §1): it holds every conversation again, the archived exchanges of
  29 §1 among them. A file below a folder named `dreaming`, `skills` or `snapshots` is derived (18 §1 rule 2).
  A file deeper in an export (`_source-export/{id}/files/…`) is something the owner attached and is a
  document like any other.
- **Unproven:** an export may hold its conversations a second time in a file of another type, an HTML page
  beside its data. 21 describes no such file, so none is left out here.
- Notes (00 §2) and media (20 §1) are not documents. Every other file (an archive, a program, an extension not
  listed) has no document type: it stays counted and not embedded.
- `-noload -nostore` ask `textutil` not to fetch what an HTML file links and not to write beside it. That it
  fetches nothing is checked with a loopback listener (DC-07); on the build machine it opened no connection
  without the flags either, so what the flags add there is **unproven**. They are kept as the stated intent.

## 2. Taking the text

**text(file, type, tools, limit)** → the text and whether it was cut, or a failure. A converter is a program
this code does not control, so it is run as narrowly as `ffmpeg` is (20 §1):

1. **No shell, one argument.** The program is started directly with the arguments of §1; `{file}` is the
   file's absolute path as one argument. Its input is closed, its error output is thrown away, and only its
   standard output is read. Nothing is written but that.
2. **A time limit.** The night gives every file at most 60 seconds, and never more than the time left to its
   deadline. A converter still running at the limit is killed: a failure.
3. **A cap.** At most 500,000 characters of text are taken from one file, and at most four times as many
   bytes are read (from the converter, or from a `text` file). A converter that writes more is stopped there.
   A file with more text is **cut** at the cap and counted.
4. **Failures.** A program that cannot be started, a failing exit, a time-out, and a `text` file that cannot
   be read or holds a zero byte in what was read (a video named `.ts`) are a **failed** file. A program that
   cannot be started is also named in the report, once.
5. **The text.** Bytes that are not UTF-8 are dropped, line ends are normalised (00 §3.1) and every form feed
   (a page break of `pdftotext`) becomes a blank line. A text that is empty once stripped is an **empty**
   file: a scanned PDF without a text layer. The reader of 33 reads pictures, not PDFs: such a file stays
   without text.

6. **It never outlives its night.** A converter leads a process group of its own, so it and whatever it
   started are ended together. The group is ended:
   - when the conversion ends, however it ends: a program the converter left running does not stay. A program
     that still holds the output is first waited for, within the limit;
   - when the night's guard ends the night (19 §3.5: the deadline long past, or the script that started it gone);
   - when `enigma-night stages` gets one of those signals while the gate reads pictures (27 §7.2);
   - when `enigma-night embed` gets an interrupt, a hang-up or a termination signal while `documents` is on:
     the converter is ended first, then the night dies of that same signal, as it would have without this.
     A signal the night was started to ignore (a hang-up under `nohup`) stays ignored: the night and its
     converter go on, and the converter still ends with its conversion, at its limit or by the guard.
   - when a check that runs the converters outside a night (`examples/documents_check.rs`,
     `examples/picture_text_check.rs`) gets one of those three signals: the converter is ended first, then
     the check dies of that same signal. A signal the check was started to ignore stays ignored there too.

   **Known limit.** A night that is killed outright (SIGKILL) can end nothing. A converter that hangs then
   stays until someone stops it; one that writes ends at its next write, its reader being gone.

A failed or empty file gets no rows this run, is reported by count, and is tried again another night. It never
stops the run and never counts as work left (20 §3), so it cannot make a night look stalled.

## 3. Units

The text is cut by the window rule of 18 §4 step 4 at `MAX_CHARS` (20 §2): paragraphs packed greedily, a long
paragraph cut at line ends, a long line cut at `MAX_CHARS` characters; each unit stripped, empty ones dropped.
Unit n (from 1) has the anchor `d{n}`, the kind `document` and no date. It is embedded as the document shape
of 19 §3.3 with the file's name without its last extension as title, on the model server's text load: no
media part is needed.

## 4. The store

19 §1 holds the rows and, in the table `document_text`, each unit's text and whether its file was cut. A
converter cannot be run for every hit, so an excerpt and a read come from what the night embedded.

- The rows and the texts of one document are written in one transaction and leave together: a document that
  left the vault (`remove_missing`), or whose bytes changed, has neither. Nor has any document once a night
  has run with the switch off (§5).
- The text is kept in the state folder and in the nightly snapshots of it (below) only, owner-only like the
  rest of `passages.db`: the store file and the two files SQLite keeps beside it (19 §1) have mode 600 from
  before the first unit is written (a store an earlier build made with another mode is set to 600 when it is
  opened), and a state folder that `enigma-night` makes for `--state-dir` has mode
  700, as the one of 01 §4 has.
- **Known limit: the nightly snapshot.** The snapshot of 17 §3.1 copies the state folder whole, `passages.db`
  and the files beside it included; their copies are owner-only too. The night script takes it before the
  lock, the sweep and the embedding step (17 §3.2 step 3). A snapshot taken while a document's text was stored
  holds that text, beside the document itself in the snapshot's `vault/`. That includes the snapshot of the
  first night after `documents` is switched off: it is taken before that night's run removes the text (§5).
  The copy stays until its snapshot is removed (17 §3.1 step 4), and without end while the snapshot is
  pinned. Switching `documents` off, a changed document and `remove_missing` clear the live store only:
  nothing takes a text out of a snapshot.

## 5. In the night

Added to the pass of 20 §2 when `documents` is on. With it off, a document is one of the other files and
nothing is converted.

**Switched off, nothing is kept** in the store; a snapshot keeps its copy (§4). A run with the switch off
first removes the rows and the stored text of
every document (`remove_documents`, 19 §1), before its deadline, the memory pressure or the model server can
end it: switching `documents` off is how the owner says that no document's text is to be kept, and a text
left behind would also go stale as its file changes. Media rows stay when media is switched off; they hold no
text. Vectors stay too (19 §1), so a later run with the switch on converts every document once more and
embeds only what is new. A damaged switch file without a usable good copy counts as off (22 §1) and so costs
that one conversion, nothing else; with a usable copy the switch is read from the copy. A run that never
begins removes nothing: one that finds the lock of 20 §2 step 1
busy, and an `enigma-night embed` whose model settings are missing (health `pin`, 20 §4), end before the
store is opened, and the text stays until a night with the switch off does run.

1. **Stamp.** `{model id}|{MAX_CHARS}|{document rules version}|{cap}` is kept in `meta` as `documents_stamp`.
   When it differs, every document row and text is removed and the new stamp stored: each document is then
   converted again in its turn. Vectors stay, so a window whose text is the same is not embedded again.
2. **Scan**, after the media scan, every file of the walk that has a document type, in walk order:
   - not downloaded (24 §2), or its bytes cannot be read → counted as unreadable; its rows are kept;
   - its SHA-256 is its rows' `note_hash` → it is not converted;
   - either way, windows of its kept rows that lack a vector are queued with their stored text: the file is
     not needed for them;
   - anything else (new, changed, or without rows) → its old rows and text are removed now, and it is queued.
3. **Forget what is gone** (20 §2 step 7) counts a document as present. With the switch off it is not
   counted, so whether the walk found any file at all is the question it was: a vault left with only its
   documents is then a vault that went away, and no note's row is removed.
4. **Embed**, between the notes' text and the media: first the queued windows of documents already converted,
   then each queued document, files the store knew before the new ones, each in walk order. A document is
   converted when its turn comes, its rows and texts are written, then its windows are embedded as text
   windows. The deadline is checked before every document.

Report (20 §3), with the switch on, after the video line:

```
embed: coverage documents {done} of {total} files ({p}%), {w} windows; {e} without text, {f} failed, {c} cut
embed: documents: cannot run {program}: {the system's message}
```

A document is done when it has rows and every one has a vector. `{e}` and `{f}` are this run's; `{c}` counts
the documents in the store whose text was cut. The second line is printed once for each program that could
not be started. Documents are no longer among the `other files`. Work left (`{n} left`) counts a document that
was queued and not reached, or that has rows without a vector; not an empty, failed or unreadable one.

## 6. In search

Only `search_brain` finds documents: `context_bundle`, the similar notes of a write (31 §6) and the eval
harness (13) search notes as before. A document may be returned when all of these hold; otherwise no document
row scores and the result is today's:

- `documents` is on, `search_lane` is `on` and the passage lane was used (22 §2);
- the search has no `scope` or a `scope` that names `documents` (22 §5 step 7), no date window (a document has no date) and no tag filter (it has no tags). A
  `folder` filter keeps the documents below that folder.

Then:

1. **One lane.** Document rows score in the passage lane beside the notes' rows (22 §2 steps 2–3). A document
   scores its best unit and has up to 3 anchors.
2. **Live check.** A document is kept only when its path has a document type (§1: a row an earlier night
   wrote for a file that no longer has one never scores, and leaves with the next night), its file is in the
   vault now, its bytes are on this machine and their SHA-256 equals its rows' `note_hash`. A document that changed since the night, or is not
   downloaded, is not returned: its stored text may no longer be what the file says.
3. **It moves no note.** With `documents` on, the notes of a result are the same notes in the same order,
   with the same `why`, anchors, excerpts, facts and notices, as with it off. A document is only ever put
   between them or after them, by a place of its own, and the list is cut to the limit after that. (The reranker, off
   by default, orders the list after this step: 40 §2.)
   - **The notes first.** Whether the passage lane is used is decided by the notes' rows alone: a search in
     which no note's row may score does not use the lane and returns no document, with the reason of 22 §2
     step 2. The lane's notes are chosen, placed and merged with the small-model lane exactly as with
     `documents` off (22 §2 step 4): which note is fresh, which keeps anchors and the order of the notes
     among themselves do not depend on how many documents match, and the small model is asked in the same
     searches. The lanes are then fused (22 §2 step 5) from the notes alone. No document stands in a fused
     lane, so every note has the fused score, and the notes have the order, of a search without documents.
   - **A document's place in the lane.** A live document stands in the passage lane where a fresh note with
     its score would stand: after the candidate notes that score above it in the passage ranking and before
     the note of that place. It takes none of the lane's 50 places. Nothing stands after the lane's 50th
     note, a document that scores below the 50th candidate note is not kept, and at most 50 documents are.
   - **Its place in the result.** A document with p of the lane's notes before it scores 1 / (60 + p + 1),
     times the weight of its path (04 §7 step 8, 24 §4): what a note at that place of the passage lane and
     in no other lane would score. Other documents do not count toward p. The documents are put into the
     fused notes by that score, best first; at the same score a document stands before a note, and of two
     documents the one that stands first in the lane. A document's `why` is `[passages]`.
   - **The cut.** The limit (04 §7 step 8) is applied to the list with its documents in it, a negative limit
     too. A document inside the limit therefore takes a slot: a search with limit 10 that returns one
     document returns the first 9 notes of the search without documents, and the 10th note is the one left
     out. A list the limit does not cut holds every note it holds with `documents` off.
   - **Notices.** A notice (22 §2 step 7, 24 §2, 24 §3) goes on the first note of the list, never on a
     document above it; a list that holds documents only has it on its first hit.
4. **Result.** `{path, kind: "document", excerpt, anchors}` (and `why` with the router). The excerpt is taken
   from the stored text of its best unit: the first line that holds the query, ignoring case, else the first
   200 characters.
5. **Known limit: meaning only.** A document is not in the keyword lane. Adding its text to that lane's
   corpus would change the weight of every word for every note, and a lane of its own would need every
   document's text read for every search. So an exact word or number in a PDF is found only as far as the
   model places it. Also, a search whose filters leave no note returns nothing, as before.

The lanes line (30 §6) names documents inside the passage lane: `passages with documents`, or `passages with
keys and documents`.

## 7. Reading a unit

`read_note` with a path that has a document type and an anchor `d{n}` (also as `{path}#d{n}`, 22 §4) returns
that unit's stored text, bounded as in 22 §4, when `documents` is on, the unit exists and the file passes the
live check of §6. In every other case the file is read as in 22 §4, where a text file has no units.

## 8. Nothing leaves this machine

Document text never enters a cloud stage. The keys stage, the re-read, the index, the facts, the profile
stages, the captions and the briefs read notes; none reads a document or `document_text`. The self-test
(31 §7), which decides what the keys stage is asked again, leaves document rows out of its ranking, so a
document can never cause a cloud call either. The converters and the model server are local programs.

## 9. Acceptance map

| Cases | Section |
|---|---|
| DC-01…DC-07 | §1–§3 |
| DC-08, DC-09 | §4 |
| DC-10…DC-17 | §5 |
| DC-18…DC-24 | §6, §7 |
| DC-25 | §8 |
| DC-26 | §1, §6 |
| DC-27 | §6 step 3, 22 §2 step 4 |
| DC-28 | §4 |
| DC-29 | §2 step 6, 19 §3.5 |
| DC-30, DC-31 | §5 |
| DC-32 | §6 step 3, 22 §2 steps 2, 5 and 8 |
| DC-33 | §2 step 6 (a signal the night was started to ignore stays ignored) |
