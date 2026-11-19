# 33 — Picture text: pictures found by the words inside them

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/picture_text.yaml` (PT cases).
Code: `src/picture_text.rs`, `src/documents.rs` (the runner), `src/switches.rs`.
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

## 9. Acceptance map

| Cases | Section |
|---|---|
| PT-01…PT-06 | §1 |
| PT-07 | §2, 22 §1 |
