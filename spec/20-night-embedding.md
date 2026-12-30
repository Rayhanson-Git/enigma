# 20 — Night embedding

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/night_embed.yaml` (ME, NE cases).

The night step that fills the passage store (19 §1) through the embedding helper (19 §3): every chat exchange,
note section, image, audio file and video is embedded by the one model, locally, with no cloud call. It reads the
vault and writes only the state folder. Nothing in the MCP server uses the store yet.

It is run by its own program, `enigma-night`, built from this code base beside `enigma-mcp`. The installed
server binary is not involved, so this step can be added to an install without replacing that binary.

---

## 1. Media windows

**media_type(path)** by the file name's extension, case ignored:

| Type | Extensions |
|---|---|
| `image` | png, jpg, jpeg, gif, webp |
| `audio` | wav, mp3, m4a, ogg, oga, opus, flac, aac |
| `video` | mp4, mov, m4v, webm, mkv |

Any other file that is not a note has no media type: it is counted and not embedded, unless it is a document
and `documents` is switched on (32).

**windows(file)** → the windows of a media file, in order, numbered from 1:

- **image**: one window, the file's bytes. Window size 0.
- **audio**: the sound as mono, 16 kHz, 16-bit samples, cut into windows of at most 300 seconds without
  overlap; each window is sent as a WAV file. A PCM WAV file that already is mono, 16 kHz and 16-bit is read
  directly. Anything else is converted by `ffmpeg` (`ENIGMA_FFMPEG`, default `ffmpeg` on `PATH`):
  `-v error -nostdin -i {file} -vn -ac 1 -ar 16000 -f s16le -`.
- **video**: first the pictures, then the sound track.
  - Frame windows of at most 50 seconds each, one frame a second, without sound. The length comes from
    `ffprobe` (`ENIGMA_FFPROBE`, default `ffprobe`): `-v error -show_entries format=duration -of
    default=nw=1:nk=1 {file}`. Window k (from 0) is cut by `ffmpeg -v error -nostdin -y -ss {50k} -t 50 -i
    {file} -an -vf fps=1 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -f mp4 {scratch file}`; the scratch
    file is in the state folder and is removed after it is read. Type `video`.
  - The sound track, converted and cut like an audio file; type `audio`. A video without sound has none. When the
    conversion fails, `ffprobe -v error -select_streams a -show_entries stream=index -of csv=p=0` decides: no
    audio stream listed means a video without sound; a listed stream, or an `ffprobe` that cannot tell, makes the
    file a failed file, retried the next night (ME-06).
  Windows are numbered through: frame windows first.

The sizes follow the model: about 327 seconds of sound and about 58 frames fit in one vector.
A file that cannot be read or converted (no converter, a converter error, no window at all) is a **failed
file** for this run: it gets no new rows, is reported, and is tried again the next night. Rows an earlier night
wrote for its old bytes stay until it converts, as an unreadable file's do (§2 step 5).

The store row of window n has anchor `m{n}`, the window's type as its kind, no date, and the window hash of
19 §1 with the window size 0, 300 or 50.

## 2. The pass

**embed(vault, state, settings, deadline)**. `MAX_CHARS` is 1800 (the size that found the exact exchange
best in the bake-off). The **note date** of a note is its frontmatter `created`, else its frontmatter `date`,
else a `YYYY-MM-DD` at the start of its file name, else null. Steps:

1. **One run at a time.** `embed.lock` in the state folder is held for the run (an OS lock). Still busy after
   5 tries 100 ms apart → the run ends with `LockBusy` and changes nothing.
2. **Deadline or memory.** The deadline has passed, or memory pressure is critical (macOS:
   `kern.memorystatus_vm_pressure_level` is 4; not checked elsewhere) → the run stops here and says why. A
   Mac at the "warning" level still runs: this one always is.
3. **Helper.** `start` (19 §3.2) with a full load only when there is media to do, else a text load. There is
   media to do when media is not switched off and a read-only look finds a media file (§1) whose bytes the
   store does not hold complete rows for, at its own path or at another path of the same media type (a moved
   file). A full load also needs the media file (19 §3.1): with media to do and no media file set, the load is a
   text load, the text is embedded and the media **wait**. They are not queued (step 6), are not work left, so
   they never make a night look stalled (§4), and the report says why (§3). A run that stops at step 2 takes no look, because
   the look hashes every media file: with no media file set it counts the media its coverage shows as not
   embedded as waiting, the same way. A media file set without its pin is
   still a `pin` fault. A fault ends the run with health `pin` or `start`.
4. **Self-check**, before anything is written about notes. Fixed inputs (two texts and, on a full load, one
   built-in picture and one built-in tone) are embedded. A check vector the store does not hold yet is
   stored. One it holds must match: cosine at least 0.999. A mismatch, or a failed check request, ends the run
   with health `selfcheck`; no row is written.
5. **Scan notes.** Every note of the vault walk (04 §2) whose kind is embedded (18 §1), in walk order:
   - not downloaded (24 §2), or unreadable → counted, its rows are kept; one that is not downloaded is not
     opened, since reading it would fetch it; a walked note is read before its kind is known, so this holds for
     a note of any kind; a note that an older macOS holds as a placeholder file (`.{name}.icloud` beside
     where the note was, 24 §2) is in no walk's notes and is not downloaded either: the placeholder stands
     for it, so it is counted, its rows are kept and it holds the stamp back as an unread note does (a
     placeholder beside a note that is there stands for nothing);
   - the file's SHA-256 equals its rows' `note_hash`, none of its windows lacks a vector and the **stamp**
     (`{model id}|{MAX_CHARS}|{passage rules version}`, kept in `meta`) is unchanged → skipped unread;
   - else it is split (18 §4); each passage becomes a row whose text is the document shape of 19 §3.3 with the
     note's file name without `.md` as title, whose date is the passage's or else the note date, and whose
     kind is the note's. The rows replace the note's rows when they differ.
   A changed stamp (another model file, window size or passage rule) makes every note be split again; windows
   whose text is the same still keep their vectors. The stamp is stored only on a pass in which no note was
   unreadable and step 7 forgot what is gone, so a note that could not be read, or that the walk could not
   list, is split again under the new rules once it can be. Until then the store keeps its earlier stamp, or
   none, and housekeeping on the Google model reads the store's model from that stamp alone (34 §2).
   A pass that begins under a stamp other than the stored one marks the store (`meta` key `mixed`), and the
   mark goes only when a stamp is stored. While it stands no note is skipped unread: rows of the earlier rules
   and of the new ones may stand side by side, so the stored stamp vouches for none of them, also when a later
   pass runs under that earlier stamp again.
6. **Scan media** (skipped when media is switched off; rows stay). Every other file of the walk that has a
   media type: the file's SHA-256 is its `note_hash`. Unchanged and complete → skipped. A file whose bytes
   the store already knows under another path of the same media type (a moved file) takes over those rows
   without being decoded.
   Anything else is queued for step 8, on a full load only.
   Then the documents are scanned (32 §5): with `documents` on they are embedded in step 8 between the notes'
   text and the media; with it off they are other files, and what an earlier night stored for them was removed
   when the run began.
   Then, with `picture_text` on, the pictures are scanned for the text inside them (33 §4): it is read and
   embedded in step 8 after the documents and before the media, on the text load; with the switch off what an
   earlier night stored of it was removed when the run began.
7. **Forget what is gone.** Only now, after the complete walk: `remove_missing` for every path that is no
   longer an embedded note or a media file. A walk that found nothing the store embeds (no embedded note, no media file
   and, with `documents` on, no document)
   removes nothing, also when generated notes or other files are there: that is taken for a vault that went away, not one
   that was emptied, since the night itself writes generated notes into an empty folder. A vault whose last such file was
   deleted on purpose keeps its rows until something it embeds is there again. Nor does a walk with an entry it could
   not read (a folder that
   could not be listed): that is known from the same walks that found the files, never from a later one. A
   vault folder that is not a folder when one of the walks begins is such an entry: that walk listed nothing,
   so it is not complete, whatever the other walk found. The report says when nothing was forgotten for this
   reason (§3).
8. **Embed.** One window per request. Text first, then media; within each, windows of files the store
   already knew (today's changes) before windows of new files (the backfill), each in walk order. A media
   file is decoded when its turn comes: its rows are written, then its windows embedded. Before every window
   the deadline is checked, and memory pressure every 25 windows; either one stops the pass cleanly. A text
   request may take 120 seconds, a media request 600.
   - A failed request leaves that window without a vector and is counted. Three failed requests in a row end
     the pass with health `server`: the model server is not answering, or has become too slow to use.
9. The helper is stopped, also when the pass ends in an error. Every vector was stored as it arrived, so the
   next run continues where this one stopped.

## 3. Report

Printed on stdout, one line each, every line starting with `embed: `:

```
embed: coverage text {done} of {total} windows ({p}%) in {n} notes
embed: coverage image {done} of {total} files ({p}%)
embed: coverage audio {done} of {total} files ({p}%), {w} windows
embed: coverage video {done} of {total} files ({p}%), {w} windows
embed: not embedded: {n} other files, {n} unreadable, {n} failed
embed: run: {n} windows embedded in {s} s ({t} tokens, {r} a second), {n} left; model server peak {m} MB
```

With `documents` on there is one more coverage line, after the video line, and documents are no longer among
the other files (32 §5).
With `picture_text` on there is one more coverage line after that one (33 §4); the image line is unchanged.

A media file is done when it has rows and every one has a vector; its windows are its rows. `{p}` has one
decimal and is rounded down, so `100.0` means all. With media switched off the three media lines end in
` (media switched off)`; when the media wait for a media file (§2 step 3) they end in
` (waiting for a media file: eg2_mmproj)`. A run that stopped early adds `; stopped: {reason}` to the run line. A run that
embedded something and left something adds `embed: about {n} more runs like this one to finish` (what is left
divided by what this run embedded, rounded up). A health failure adds a line `embed: health {name}: {message}`.
A run whose walk met an entry it could not read (§2 step 7) adds, right after the `not embedded` line,
`embed: the walk met an entry it could not read (a folder that could not be listed); nothing was forgotten this run`;
the exit code is not changed by it (§4).

## 4. `enigma-night embed`

`enigma-night embed VAULT [--state-dir DIR] (--deadline EPOCH | --attended [--minutes N]) [--text-only]`

- The state folder is `--state-dir`, else as 01 §4. Either one is made owner-only (mode 700) when it does not
  exist yet; a folder that exists keeps its mode.
- It runs only for the scheduled night, which hands down `--deadline` (seconds since the epoch), or with an
  explicit `--attended` (deadline: N minutes from now, default 55). With neither it prints why and exits 2.
- The guard of 19 §3.5 runs for the whole run.
- Under `lite` (22 §1) `embed` prints the one line `lite: nothing to do` and exits 0: no guard, no lock, no
  model server, and the store is neither read nor written. (`stages` runs no stage under `lite` and prints that
  line last: 27 §6.) Under `full` it runs as below.
- The model settings of 19 §3.1 are the `eg2_*` switches (22 §1), else the variables `ENIGMA_EG2_*`: a value in
  the switch file wins, as on the day path (22 §3).
- `ENIGMA_FFMPEG` and `ENIGMA_FFPROBE` are read from the environment; so are
  `ENIGMA_PDFTOTEXT` and `ENIGMA_TEXTUTIL` (32 §1), used only while the switch `documents` is on, and
  `ENIGMA_TESSERACT` and `ENIGMA_TESSERACT_LANGS` (33 §1), used only while `picture_text` is on.

| Exit | Meaning |
|---|---|
| 0 | the run did its work, stopped cleanly at its deadline or for memory, or repeats a failure already reported |
| 2 | wrong arguments, or the vault or state folder cannot be used |
| 3 | another embedding run holds the lock |
| 10, 11, 12, 13 | health `pin`, `start`, `selfcheck`, `server` |
| 14 | health `stalled`: the third run in a row that left windows, embedded none and read no picture's text (33 §4) |
| 75 | ended by its guard |

**A failure is reported once.** `embed_night.json` in the state folder keeps `{alerted, stalled}`. A health
failure exits with its code the first time; while the same failure repeats on the following runs the exit is
0 and the report says `embed: health {name} again (already reported)`. A run without a health failure clears
it. So a scheduler that switches off a job after repeated failures can never be tripped by this step, and one
alert is sent per cause.

`enigma-night stop VAULT [--state-dir DIR]` stops a leftover model server (19 §3.4) and prints whether there
was one, or that one could not be checked and was left running (EH-26).

`enigma-night transcribe` is the step of 36 §5: it hears voice clips and writes transcript notes under
`Claude/Transcripts/`. It never runs beside the model server, and the embedding step of a later run embeds its notes.
With `picture_notes` working, `enigma-night stages` writes transcript notes too (36 §8.5).

## 5. In the night script

`dev/night/librarian-nightly.sh` (17 §3.2) runs the step last, after the sweep's stamp and result line are
written, unless `night.conf` sets `EMBED_NIGHT=off` (default `on`). `ENIGMA_NIGHT_BIN` names the `enigma-night`
binary (default: beside `ENIGMA_BIN`); the deadline handed down is the script's start plus
`EMBED_DEADLINE_MINUTES` (default 55). The step's output goes to `nightly.log`. Right after the step the
script runs `enigma-night stop` (§4): a step that was killed cannot stop its own model server. It does not run
it after exit 3: the step then started nothing, and the server that is running belongs to the run that holds
the lock. The Windows script (17 §3.4) follows the same rule.

- The sweep's own result is never changed by this step: the finished stamp, the history line and the sweep's
  result line are written before it starts.
- The script's exit code stays its code so far: the code of 17 §3.2 step 7 (the sweep's code, or 6 for a
  settings finding), or 6 after a stages step that needs attention (below). Only when that code is 0 and the
  step exits 10 to 14 does the script exit 6, with
  `Enigma night: the embedding step needs attention (see nightly.log)`; a code that is not 0 keeps its own
  alert text. Any other exit of the step (0, 2, 3, 75, a killed step) leaves the script's exit code alone
  and is logged.
- After a settings finding the step is named in that alert. When the code so far is 6 because of a settings
  finding (17 §3.2 step 7) and the step needs attention (it exits 10 to 14, or `EMBED_NIGHT` is `on` and
  `ENIGMA_NIGHT_BIN` is not a program), the code stays 6 and the alert is the settings text followed by
  `; the embedding step also needs attention (see nightly.log)`. The step reports a health failure once
  (§4) and a file that was put back is a finding for one night, so its own text must not be lost on that
  night. No other code so far gains a clause: the sweep's 1 or 4 keeps the sweep's text alone, and a 6 that
  came from the stages step keeps the stages text alone.

**The stages step (27 §6).** Unless `night.conf` sets `STAGES_NIGHT=off` (default `on`), the script runs
`enigma-night stages VAULT --state-dir STATE --deadline D` after the sweep's stamp and **before** the embedding
step, with the same absolute deadline (the stage runner leaves the embedding step its `embed_minutes`, less at
most 2 minutes for the new search keys' vectors when the cloud stages ran up to their stop, 27 §6). Each
stage is still off until its own switch turns it on. The step's output goes to `nightly.log` with
`stages step rc={n}`. When the script's code so far is 0 (17 §3.2 step 7: the sweep's code is 0 and the
settings check has no finding) and the step exits anything but 0 or 3 (another run is working), or
`ENIGMA_NIGHT_BIN` is not a program, the script exits 6 with `Enigma night: the stages step needs attention
(see nightly.log)`. A code so far that is not 0 stays, with its own alert text. Only when it is 6 because of a
settings finding, and the step needs attention in that same way (such an exit, or not a program), does that
text gain a clause: it is followed by `; the stages step also needs attention (see nightly.log)`. When both
steps need attention after a settings finding the alert has both clauses, the stages step's first, and it is
still one line.

Under `lite` both steps print `lite: nothing to do` and exit 0 (§4), so neither changes the script's code.

## 6. Acceptance map

| Cases | Section |
|---|---|
| ME-01…ME-06 | §1 |
| NE-01…NE-26 | §2–§4, 19 §3.5 |
| NE-27…NE-29 | §2 step 3, §3, §4 (the media wait, the settings from the switch file, `lite`) |
| NE-30 | §2 steps 2 and 3, §4 (a run that stops at once counts waiting media as not work left) |
| NW-11…NW-13 (`acceptance/footing.yaml`) | §5 |
| NW-22…NW-26 (`acceptance/footing.yaml`) | §5, 17 §3.2 step 7 |
