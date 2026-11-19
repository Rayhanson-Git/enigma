# 33 — Picture text: pictures found by the words inside them

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/picture_text.yaml` (PT cases).
Code: `src/picture_text.rs`, `src/documents.rs` (the runner), `src/switches.rs`, `src/store.rs`, `src/night_embed.rs`.
Switch: `picture_text` (`off`, `on`; default `off`, 22 §1), with the settings `picture_text_min` and
`picture_text_model` (§6).

The night embeds each picture as one vector (20 §1) and a picture is found only on purpose, with `scope=media`
(22 §5, 27 §4). A plain question does not bring back pictures: the try of 30 §3 missed its bar and was not
built, and that bar is not changed here. This file takes another route to the same wish. The words written
inside a picture (a screenshot, a scanned letter, a slide) are read on this Mac by a program, and that text is
what a plain question is compared with. With the switch off, and with no switch file, the night and every
answer are exactly what they were, and no picture's text is kept.

---

## 1. Reading a picture

A **picture** is a file whose media type is `image` (20 §1).

**read(file, reader, limit)** → the picture's text, or a failure. The reader is a program this code does not
control, so it is run by the runner of 32 §2, rule for rule: no shell, the file's absolute path as one
argument, its input closed, its error output thrown away, a time limit, a cap enforced while its output is
read, and a process group of its own that never outlives its night (32 §2 step 6).

- **The program.** `tesseract {file} stdout -l {langs}`. `ENIGMA_TESSERACT` names it (default `tesseract` on
  `PATH`); `ENIGMA_TESSERACT_LANGS` is `{langs}` (default `eng`; several are joined by `+`, as the program
  takes them). Both are read from the environment by `enigma-night embed`, and only while the switch is on.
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

## 2. The switch, and what it does not open

`picture_text` turns on the reading at night (§4) and nothing else by itself: a plain search uses the text
only once a threshold is recorded beside the switch (§6).

**It is not `ocr`.** `ocr` (22 §1, 27 §7) is the upload gate's own flag: it says that the gate has a text
reader, and its one effect in code is the reason the gate gives for holding a picture. Using it here would
tie a search feature to the one check that decides what may be sent to a cloud model. So this switch is a
key of its own, and `ocr` keeps its meaning and its default.

**The gate stays shut** (27 §7). The reader of §1 is not the gate's reader, and its text is never used to
clear a picture:

- the gate clears a picture only when `gate/cleared.txt` in the state folder names it, and no program writes
  that file. With `picture_text` on, and whatever the reader read, the gate clears exactly what it cleared
  before: nothing;
- the captions stage runs only with `captions` on, as before, and then does what it did: it writes the list
  of held pictures and its report line, and sends nothing. Its reason for holding a picture still depends on
  `ocr` alone;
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
- **The text** of each unit is kept in `document_text` as a document's is (32 §4), in the state folder only,
  owner-only like the rest of `passages.db`.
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
picture once more and embeds only what is new. A switch file that cannot be read counts as off and so costs
that one reading.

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
   limit is never longer than the time left; the memory rule of 20 §2 step 8 holds for the windows.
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
exchange in any chat (27 §4 step 1): search can never return them (§5). The second line is printed when the
reader could not be started. Work left (`{n} left`) counts a picture that was queued and not reached, and a
unit without a vector; not a failed, an unreadable or a textless picture.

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

**What ships**, by what the report half shows at the calibrated threshold:

1. **P1 met** → the switch ships with the claim "a plain question finds pictures".
2. **Only P2 met** → the switch ships with the narrower claim: "a picture that contains words is found by
   those words".
3. **Neither** → no threshold is recorded, picture text is not opened in a plain search, and that is
   reported. The night's reading may stay on or be switched off; either way no answer changes.

## 8. Nothing leaves this machine

Turning `picture_text` on lets no picture and no picture's text leave the Mac.

- The reader and the model server are local programs. The reader is given a file path and nothing else.
- The text is kept in the state folder only, owner-only (§3), and is removed when the switch is off (§4).
- The gate and the captions stage are unchanged (§2).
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
