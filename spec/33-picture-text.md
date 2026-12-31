# 33 — Picture text: pictures found by the words inside them

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/picture_text.yaml` (PT cases).
Code: `src/picture_text.rs`, `src/documents.rs` (the runner), `src/switches.rs`, `src/store.rs`, `src/night_embed.rs`,
`src/lane.rs`, `src/search.rs`. Harness: `examples/picture_text_check.rs`.
Switch: `picture_text` (`off`, `on`; default `off`, 22 §1), with the settings `picture_text_min` and
`picture_text_model` (§6).

The night embeds each picture as one vector (20 §1) and a picture is found only on purpose, with `scope=media` or another media kind (22 §5 step 8)
(22 §5, 27 §4). A plain question does not bring back pictures: the try of 30 §3 missed its bar and was not
built, and that bar is not changed here. This file takes another route to the same wish. The words written
inside a picture (a screenshot, a scanned letter, a slide) are read on this Mac by a program, and that text is
what a plain question is compared with. With the switch off, its default under `full` and `lite` alike, the
night and every answer are what they are without this file, and this file keeps no picture's text (the upload
gate keeps the words of a picture it clears only with `picture_notes` on, 27 §7.5).

---

## 1. Reading a picture

A **picture** is a file whose media type is `image` (20 §1).

**read(file, reader, limit)** → the picture's text, or a failure. The reader is a program this code does not
control, so it is run by the runner of 32 §2, rule for rule: no shell, the file's absolute path as one
argument, its input closed, its error output thrown away, a time limit, a cap enforced while its output is
read, and a process group of its own that never outlives its night (32 §2 step 6).

- **The program.** `tesseract {file} stdout -l {langs}`. `ENIGMA_TESSERACT` names it (default `tesseract` on
  `PATH`); `ENIGMA_TESSERACT_LANGS` is `{langs}` (default `eng`; several are joined by `+`, as the program
  takes them). Both are read from the environment by `enigma-night embed`, and only while the switch is on;
  and by `enigma-night stages` with `captions` on, for the gate's own reading (27 §7.2).
- **Only a picture is read.** The program knows a file by its content, not by its name, and takes a file it
  does not recognise as a list of other files to read, one path a line. A vault file named like a picture
  could so make it read pictures outside the vault, past the symlink rule (00 §7), and files that are not
  downloaded, which opening would fetch (24 §2). So the program is started only for a file of at least 12
  bytes whose first bytes are a picture's signature: PNG (`89 50 4E 47 0D 0A 1A 0A`), JPEG (`FF D8 FF`), GIF
  (`GIF87a`, `GIF89a`) or WebP (`RIFF`, any four bytes, `WEBP`), whichever its extension. The program knows a
  file by its first 12 bytes and takes a shorter file as a list too, whatever it begins with; no picture is
  that short. Any other file is a **failed** picture (below) and the program is not started for it. The rules
  version is 2: text read under version 1 is read again (§4 step 1).
- **The time limit.** At most 60 seconds a picture, and never more than the time left to the night's deadline.
- **The cap.** At most 20,000 characters of text are taken from one picture, and at most four times as many
  bytes are read; a reader that writes more is stopped there and what was read is the text.
- **Failures.** A program that cannot be started, a failing exit and a time-out are a **failed** picture for
  this run: nothing is stored for it, it is counted, and it is tried again another night. A program that
  cannot be started is also named in the report, once.
- **The text** is shaped as a document's is (32 §2 step 5): bytes that are not UTF-8 are dropped, line ends
  are normalised, a form feed (the reader ends a page with one) becomes a blank line, and the whole is
  stripped.
- **Words.** A **word** is a run of characters between white space that holds at least one letter or digit;
  a run of marks alone (`|`, `~`, `—`) is not one. A picture whose text has fewer than **4** words **has no
  text**: a photograph, a drawing, a logo. Its text is the empty text.
- **The whole text.** **read_all(file, reader, limit)** → the shaped text as it was read, with whether it was
  cut at the cap, or the same failure: `read` is `read_all` with the word rule applied and the cut mark
  dropped. It is for the upload gate (27 §7.1), which judges a short text and a cut one too.

## 2. The switch, and what it does not open

`picture_text` turns on the reading at night (§4) and nothing else by itself: a plain search uses the text
only once a threshold is recorded beside the switch (§6).

**It is not `ocr`.** `ocr` (22 §1, 27 §7) is the upload gate's own flag: it says that the gate has a text
reader, and with it on the captions stage reads each picture and gives it a verdict (27 §7.2). Using it here
would tie a search feature to the one check that decides what may be sent to a cloud model. So this switch is
a key of its own, and `ocr` keeps its meaning and its default.

**The gate stays shut** (27 §7). The text this switch stores is not the gate's reading, and it is never used
to release a picture or to give it a verdict:

- the gate releases a picture only when `gate/released.tsv` in the state folder names the hash of its bytes
  (27 §7.3), and a hash comes into that file only by the owner's look at the picture (27 §7.4). With
  `picture_text` on, and whatever the reader read, the gate releases exactly what it released before;
- the captions stage runs only with `captions` on, as before: it writes its lists and its report line, and
  sends nothing. What it does there depends on `ocr` (27 §7.2): with `ocr` on it reads each picture by
  itself, whether `picture_text` is on or off, and keeps no word of it unless `picture_notes` is on (27
  §7.5);
- no cloud stage is given a picture or a picture's text (§8).

## 3. Units and the store

The text of a picture that has one is cut as a document's is (32 §3: the window rule of 18 §4 step 4 at
`MAX_CHARS`, 20 §2). Unit n (from 1) has the anchor `x{n}`, the kind `picture_text` and no date. Its row
stands in `passages` (19 §1) under the picture's own path, beside the picture's `m1` row. It is embedded as
the document shape of 19 §3.3 on the model server's text load. Its title is the fixed text
`text in a picture`: a picture's file name is an export's id or a camera's number and says nothing.

- **Two sets under one path.** A picture's media rows (`m{n}`) and its text rows (`x{n}`) are written,
  replaced and counted apart. Everything 19 §1 says of "a file's rows" (`replace`, the rows and the missing
  rows of a path, its `note_hash`, a moved file's twin, `files()`) leaves the rows of kind `picture_text`
  out. So whether a picture's own vector is done, whether the media part of the model must be loaded, and
  the image line of the report are what they are without this switch, and writing `m1` removes no text.
- **The text** of each unit is kept in `document_text` as a document's is (32 §4): in the state folder and
  in the nightly snapshots of it only, owner-only like the rest of `passages.db`.
- **What was read is remembered.** The table `picture_read` holds, per picture that was read, the SHA-256 of
  the bytes that were read and the number of units they gave: 0 for a picture that has no text. A picture
  is read again only when its bytes are no longer those; a picture without text is not read every night.
- **put_picture_text(path, note_hash, rows, texts)** writes a picture's text rows, their texts and what was
  read in one transaction: afterwards the picture has exactly these units. With no rows it is remembered as
  a picture without text.
- **They leave together.** A picture that left the vault (`remove_missing`) has no rows, no text and no
  memory. A picture whose bytes changed loses its text rows, its text and its memory at the scan
  (**forget_picture_text**), before it is read again: a stored text is never one the file no longer says.
  **remove_picture_text()** removes the text rows, the texts and the memory of every picture (§4: the
  switch off, or a changed stamp). Media rows and vectors stay.
- **A moved picture** takes over its media rows as before (20 §2 step 6) and is read once more; its units'
  vectors are found again by their window hash, so nothing is embedded twice.

## 4. In the night

Added to the pass of 20 §2 when `picture_text` is on. Reading and embedding need the text load only: the
media part of the model is loaded for the pictures' own vectors as before, and `--text-only` (20 §4), which
leaves those vectors alone, does not stop the reading.

**Switched off, nothing is kept** (the rule of 32 §5). A run with the switch off first removes the text
rows, the stored text and the read memory of every picture (`remove_picture_text`), before its deadline, the
memory pressure or the model server can end it. Vectors stay, so a later run with the switch on reads every
picture once more and embeds only what is new. A damaged switch file without a usable good copy counts as
off (22 §1) and so costs that one reading; with a usable copy the switch is read from the copy.

1. **Stamp.** `{model id}|{MAX_CHARS}|{picture text rules version}|{cap}|{langs}` is kept in `meta` as
   `picture_text_stamp`. When it differs, everything of `remove_picture_text` is removed and the new stamp
   stored: each picture is then read again in its turn.
2. **Scan**, after the documents' scan, every picture of the walk, in walk order:
   - not downloaded (24 §2), or its bytes cannot be read → counted as unreadable; what is stored for it is
     kept;
   - its SHA-256 is the remembered one → it is not read again;
   - either way, units of it that lack a vector are queued with their stored text: the file is not needed
     for them;
   - anything else (new, or changed) → what is stored for it is removed now, and it is queued.
3. **Embed**, after the documents and before the media (20 §2 step 8): first the queued units of pictures
   already read, then each queued picture, pictures the store had read before the new ones, each in walk
   order. A picture is read when its turn comes; its units, their texts and what was read are written; then
   its units are embedded as text windows. The deadline is checked before every picture, and the reader's
   limit is never longer than the time left. Memory pressure is checked every 25 windows as in 20 §2 step 8,
   and also before every 25th picture, since a run of pictures without text asks the model nothing; either
   one stops the pass cleanly.
4. **Progress is kept.** Every picture is stored as soon as it is read, so a night that ends early loses
   nothing and the next night continues with the pictures not yet read. With several hundred pictures one
   night may not finish. A picture that was read, with text or without, is progress: a run that read
   pictures and embedded nothing does not count toward health `stalled` (20 §4).

Report (20 §3), with the switch on, after the documents line (after the video line when `documents` is off):

```
embed: coverage picture text {done} of {total} pictures ({p}%), {w} windows; {r} read in {s} s, {e} without text, {f} failed, {u} unreadable, {o} with no conversation
embed: picture text: cannot run {program}: {the system's message}
```

A picture is done when it was read and every unit of it has a vector; one without text is done. `{w}` are the
units in the store. `{r}`, `{s}` (whole seconds spent in the reader), `{f}` and `{u}` are this run's. `{e}`
counts the pictures in the store that have no text. `{o}` counts the pictures with text that have no parent
exchange in any chat (27 §4 step 1): search can never return them (§5). A chat that is not downloaded (24 §2)
is not read for this count, so it is no parent that night. The second line is printed when the
reader could not be started. Work left (`{n} left`) counts a picture that was queued and not reached, and a
unit without a vector; not a failed, an unreadable or a textless picture.

## 5. In search

Only `search_brain` uses picture text: `context_bundle`, the similar notes of a write (31 §6) and the eval
harness (13) search notes as before. A picture's text counts in a search when all of these hold; otherwise no
picture text row scores and the result is exactly the result with the switch off:

- `picture_text` is on, a threshold is recorded (§6) and the query was embedded by the model it was measured
  on;
- `search_lane` is `on` and the passage lane was used (22 §2);
- the search has no `scope` and no date window. A tag or a folder filter narrows the candidates as always: a
  conversation that is not a candidate is not returned.

Then:

1. **One ranking.** Picture text rows are scored with the notes' rows (22 §2 step 3); a picture scores its
   best unit. A picture **counts** when its score is at least `picture_text_min` and it scores above the 50th
   candidate note of the passage ranking; at most 50 pictures count. As for documents (32 §6 step 3), the
   notes' rows alone decide whether the lane is used, and the lane's notes, their places, their anchors, which
   of them are fresh, whether the small model is asked and the lane's log line are those of a search without
   picture text.
2. **Live check.** A picture counts only when its path is a picture's (§1), its file is in the vault now, its
   bytes are on this machine and their SHA-256 equals its text rows' `note_hash`: a picture that changed since
   the night is not found by a text it may no longer hold.
3. **The conversation, never the picture.** Each picture that counts is replaced by its parent exchange
   (27 §4 step 1), read from the whole chats among the candidates. A picture is left out when it has no
   parent, when its parent's conversation is not a candidate of this search, and when its parent exchange is
   archived (29 §1). A conversation takes its best picture, the one that scores highest. Its **picture place**
   p is the number of candidate notes that score above that picture in the passage ranking, not counting the
   conversation itself nor any other conversation found through a picture.
4. **Its place in the result.** Take the list of the same search without picture text: the fused notes with
   the documents put in (32 §6 step 3), before the cut. A found conversation's **own place** is the number of
   notes that stand before it in that list, counting neither documents nor other found conversations; a
   conversation that is not in the list has none.
   - **It keeps its place** when it is in the list and its own place is at most p. Nothing about the list
     changes; its hit gains `media`.
   - **Otherwise it is placed:** it is taken out of the list, if it was there, and put back directly after the
     p-th of the other notes: at the very start when p is 0, at the end of the list when the list holds fewer
     other notes. So exactly p other notes stand before it, and whatever else stood after that note (a
     document, a conversation that kept its place) stands after it. Placed conversations with the same p stand
     by their picture's score, best first, then by path.
   - **No other hit is moved.** The list with the found conversations taken out is the same sequence, hit for
     hit and field for field, with picture text and without. A found conversation never has more other notes
     before it than without picture text. (The reranker, off by default, orders the list after this step: 40 §2.)
   - **Why not the documents' rule.** A document stands where a note at its place of the passage lane and in
     no other lane would stand: it scores 1 / (60 + p + 1), at best 1/61. A note that two lanes found
     scores more than that wherever it stands in them (at the 50th place of both, 2/110). The words inside a
     picture are in no other lane: the keyword lane and the small model never saw them. Under the documents'
     rule a perfect match would therefore stand below every note that two lanes found, and bar P2 would measure
     the fusion, not the reading. So the passage ranking, the one judge that saw the picture's words, places
     the conversation by itself, and the threshold is the gate that keeps a weak match from counting at all.
     This is more forward than the documents' rule on purpose; the bars of §6 decide whether it ships.
5. **The cut.** The limit (04 §7 step 8) is applied after that, a negative limit too. A placed conversation
   inside the limit takes a slot, as a document does: the note the limit would have kept last is left out.
6. **The hit.** A conversation that was in the list keeps its hit exactly (path, excerpt, anchors, `why`,
   facts) and gains `media: "image"`. A conversation that was not in the list is
   `{path, excerpt, anchors, media: "image"}`: its anchors are those of the exchanges that hold its best
   pictures, at most 3, best first; its excerpt is that of 22 §5 step 3, from its first anchor's exchange with
   every link target left out; with the router on its `why` is `[passages]`. No hit has `file`, whatever the
   gate released (27 §4 step 3 holds for the media scopes only, 22 §5 step 8): **a picture's own path is never returned, and no
   word of a picture's text is.** `read_note` of a picture's path, with an anchor `x{n}` or without, is what
   it was.
7. **Notices.** A notice (22 §2 step 7, 24 §2, 24 §3) goes on the first hit that is neither a document nor a
   placed conversation: the note that has it without picture text. A list that holds nothing else has it on
   its first hit.
8. **Known limit: meaning only.** A picture's words are not in the keyword lane (the reason of 32 §6 step 5),
   so an exact word or number in a picture is found only as far as the model places it.

The lanes line (30 §6) names picture text inside the passage lane while the switch is on and a threshold is
recorded: `passages with picture text`, `passages with documents and picture text`. The key rows are a lane of
their own (27 §5), so no key changes a picture's place.

## 6. Bars, and what ships

**Written before anything was measured.** Nothing in this file was measured on a real vault when it was
written; the owner's side runs the harness (§7) on a copy, and measured numbers live in the results files of
the data folder, never here. The media set, its negatives and its halves are those of 30 §1, unchanged: a
question is in the half that `examples/media_gate.rs` puts it in, by its id.

- **A threshold may be calibrated, on the calibration half only:** `picture_text_min`, the lowest score
  (22 §2 step 3) a picture's text unit must have for its picture to count in a plain search. It is a setting,
  not a constant in code: it is recorded in `switches.json` beside the switch together with
  `picture_text_model`, the model id (19 §3.1) it was measured on. With either one absent, with a
  `picture_text_min` that is not a number, or with a query embedded by another model than
  `picture_text_model`, picture text is **not opened in a plain search**: the result is exactly the result
  with the switch off.
- **Bar P1, the old claim (30 §1 bar 1, unchanged).** With no `scope`, the right picture's conversation comes
  back in the top 10 with `media` for at least **44%** of the image questions of the report half; at most
  **5%** of the negative questions of the report half get any hit with `media` in their top 10; and the known
  items lose nothing in the top 10.
- **Bar P2, a narrower claim: a picture that contains words is found by those words.** Positives: every
  picture that has a parent exchange (27 §4 step 1) and whose stored text has at least **8** words (§1). Its
  question is 6 consecutive words of that text, joined by single spaces, starting at word
  `{b} mod ({n} − 5)` (from 0), where `{n}` is the number of words and `{b}` the first byte of the SHA-256 of
  the picture's bytes. Its id is the picture's vault path, and it falls in a half by the rule of 30 §1. On
  the report half the right conversation comes back in the top 10 with `media` for at least **80%** of them,
  under the same two conditions as P1: at most 5% of the negative questions get any hit with `media`, and
  the known items lose nothing in the top 10. The questions exist only in the harness's memory.
- **The known items lose nothing** means: every known-item question that has its expected note in the top 10
  with `picture_text` off has it in the top 10 with the threshold in effect.
- **Known limit of P2: it does not see the reading.** Its positives and its questions are both made of the
  text the reader stored, so P2 measures whether a picture is found by the words the reader read, not whether
  the reader read the words in the picture. A reader that misses a picture's words takes that picture out of
  the count; one that reads wrong words (other languages, say) makes its questions of those same words. The
  harness's counts per picture type of the pictures read with and without text are the only view of the
  reading, and they gate nothing. P2 is not changed here; whether to tie it to the pictures is the owner's call.
- **A bar is measured** only when the report half holds at least one of its own questions (image questions for
  P1, picture text questions for P2) and at least one negative question. A bar that is not measured is not
  met: a set with no positive, as when the reader could not run or no picture with text has a parent, can never
  ship a claim. The harness prints such a bar as `not measured`.

**What ships**, by what the report half shows at the calibrated threshold:

1. **P1 met** → the switch ships with the claim "a plain question finds pictures".
2. **Only P2 met** → the switch ships with the narrower claim: "a picture that contains words is found by
   those words".
3. **Neither** → no threshold is recorded, picture text is not opened in a plain search, and that is
   reported. The night's reading may stay on or be switched off; either way no answer changes.

## 7. The harness

`examples/picture_text_check.rs`, run by the owner's side on a vault copy and on a state copy whose night ran
with `picture_text` on. It prints counts only: never a text, a question, a name or a path. The P2 questions
are made in its memory from the stored text and are written nowhere.

A state copy it cannot use is said only as a fixed sentence, never in the error's own words, which hold its
path. A STATE that a staged build refuses (01 §10) is never opened, and no picture is read: the check prints
only `the state folder is refused as a live path`. A store that cannot be read gives
`the passage store cannot be read`, a STATE without one `there is no passage store yet`. A model server that
cannot be started gives `the model server cannot be started: {kind} fault`, with the fault's kind (`pin` or
`start`, 19 §3.2) and never its words: they hold a path of the state copy, of the model file or of the server
program, or lines of the server's log.

- **Always:** per picture type (`png`, `jpg`, `jpeg`, `gif`, `webp`) the files, how many the reader read, how
  many of those have text and how many have none, the failed ones and those not downloaded; the seconds spent
  in the reader; the units embedded in the store; the pictures with text and how many of them have no parent
  exchange.
- **With the media set of 30 §1 and the known-item sets as arguments** (the file `examples/media_gate.rs`
  wrote, then files of one JSON object a line with `query` and `path`):
  1. every question falls in its half by the rule of 30 §1 (a known item by its `id`, else by its query);
  2. with picture text off it notes which known items have their note in the top 10;
  3. it reports the report half with the threshold off: `picture_text_min` at −1, below every score, so every
     picture that scores above the 50th note counts;
  4. it calibrates on the calibration half: the lowest hundredth from 0.00 to 1.00 at which at most 5% of the
     negatives get any hit with `media` and no known item leaves the top 10. The value is found by halving,
     taking it that what holds at one threshold holds at every higher one, since a higher threshold lets
     fewer pictures count. No such value → it says so, and outcome 3 of §6 holds;
  5. it reports the report half at that value: P1, P2, the negatives with a `media` hit, the known items
     lost; then which bars are met, missed or not measured (§6) and which of the three outcomes of §6 that is.
- It writes the copy's `switches.json` for each arm and puts it back as it found it: a copy that had none has
  none afterwards. When the run fails, that failure is the one reported, not a failure to put the file back.
- The copy is one to throw away. The model server the check starts and the searches it runs leave in it what
  they leave in any state folder: `helper.start.lock` and `helper.log` (19 §3.2), a line a search in
  `search_lane.jsonl` (22 §2 step 8) and, when the small model is asked, `fallback_embeddings.json` (04 §5). A
  run that is stopped part-way also leaves the last arm's `switches.json` and its model server.
- The model id is no count and is not printed: `picture_text_model` is the id (19 §3.1) of the model the run
  used.

## 8. Nothing leaves this machine

Turning `picture_text` on lets no picture and no picture's text leave the Mac.

- The reader and the model server are local programs. The reader is given a file path and nothing else, and
  only the path of a file that begins as a picture does (§1).
- The text is kept in the state folder, owner-only (§3), and is removed from it when the switch is off (§4).
  A nightly snapshot holds what the state folder held when it was taken, a picture's text too (32 §4); 17 §3
  asks for a snapshot folder outside the vault and outside any synced folder.
- The gate and the captions stage do not use this switch or the text it stores (§2). The gate's own reading
  (27 §7.2, with `ocr` on) keeps no word of a picture unless `picture_notes` is on (27 §7.5), and then in a
  file of its own and in the conversation's transcript note (36 §8).
- A search result holds the conversation, its exchange and `media`: never the picture's path and never a
  word of its text (§5 step 6). The text is compared with the question on this Mac and stays there.
- The self-test (31 §7), which decides what the keys stage is asked again, leaves picture text rows out of
  its ranking, so a picture's text can never cause a cloud call (PT-17).

## 9. Acceptance map

| Cases | Section |
|---|---|
| PT-01…PT-06 | §1 |
| PT-07 | §2, 22 §1 |
| PT-08 | §3, 19 §1 |
| PT-09…PT-16 | §4, 20 §2–§4 |
| PT-17 | §3, 22 §2 step 2, 31 §7 |
| PT-18…PT-22 | §5 |
| PT-23, PT-24 | §5 steps 4 to 7 |
| PT-25 | §2, §8, 27 §7 |
| PT-26 | §1, 32 §2 step 6 |
| PT-27 | §5 steps 6 and 7 |
| PT-28 | §6 (a bar is measured), §7 step 5 |
| PT-29 | §1 (only a picture is read), §8 |
| PT-30 | §5 step 1 (at most 50 pictures), step 6 (at most 3 anchors, best first) |
| PT-31 | §1 (only a picture is read: a file shorter than 12 bytes is not given to the reader) |
| PT-32 | §7 (a store that cannot be read is said as a fixed sentence) |
| PT-33 | §7 (the switch file is put back; an absent one is as it was found) |
| PT-34 | §7 (a model server that cannot be started is said as a fixed sentence) |

The bars themselves are measured by the harness on the owner's side, and the question it asks of each picture is
PT-01's; PT-28 checks only how a bar is judged from its counts.
