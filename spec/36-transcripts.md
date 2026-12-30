# 36 — Transcripts: what was said in a voice clip, kept as a note

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/transcripts.yaml` (TR cases).
Code: `src/transcripts.rs`, `src/speech.rs`, `src/passages.rs`, `src/lane.rs`, `src/search.rs`, `src/archive.rs`,
`src/media_map.rs`, `src/indexer.rs`, `src/models.rs`, `src/picture_notes.rs`, `src/bin/enigma-night.rs`.
Switches: `transcripts` (`off`, `on`; off by default) and `speech_model` (a folder), both read by the night
step of §5 only; `spelled_words` (`on`, `off`; on by default, off under `lite`), read when a note is written (§6); and
`picture_notes` (27 §7.5), which puts a conversation's pictures into the note (§8).

The words heard in a conversation's voice clips are kept in the vault, one note per conversation (the owner's
decision of 7 Dec 2026). This file says what that note is and how search and the night treat it. With
`picture_notes` on the same note also links the conversation's pictures and holds the words read in those the
upload gate cleared (§8); with it off, its default, a note is what §1 to §7 say and nothing else.

These rules hang on the note's path (for the night's agents also on its text, §1 rule 6), never on a switch: a transcript note that exists is treated this way in
every mode, also when the part that writes such notes is off. In a vault that holds no transcript note every
answer and every file is exactly as before this file.

## 1. The transcript note

1. **Path.** The transcript note of the chat `{chat}.md` is `Claude/Transcripts/{chat} (transcript).md`, `{chat}`
   being the chat's vault-relative path without `.md`. **chat_of(path)** gives the chat's path for such a path
   and nothing for any other; **path_of(chat)** is its inverse (on Windows a chat may end in `.MD`: its note
   then ends so too, `{chat} (transcript).MD`). The name differs from the chat's, so a link by
   name to the chat still means the chat.
2. **Kind.** Its kind is `transcript` (18 §1 rule 1a). It is embedded.
3. **Shape.** After the frontmatter the note holds turn headings (18 §2) and nothing before the first. For every
   exchange of the chat that holds a clip, in the chat's order:
   - the exchange's first turn, under the chat's own heading for it, whether or not it holds a clip;
   - then every later turn of the exchange that holds a clip, under the chat's heading for it.

   A turn that holds clips names them in its role: `### {n}. {base role} ({clips}) - {date}`, where `{clips}` is
   one `[clip]({link}), {seconds} s` per clip, joined by `; `. The link is relative to the transcript note. The
   turn's body is what was heard in its clips, one paragraph per clip in the clips' order. A turn written only
   to open its exchange has the chat's base role, no clips and no body. (With `picture_notes` on a turn names
   its pictures too: §8.2.)
4. **Passages.** A transcript note is split as a chat is (18 §2, §4). Its base roles are the chat's, so an
   exchange of the transcript has the anchor and the date of the same exchange of its chat, and its text is the
   words heard and, with `picture_notes`, the lines read in its pictures (§8.2), each turn under `User:` or
   `Assistant:`.
5. **Any other note in the folder.** A note under `Claude/Transcripts/` whose path is no transcript note's (the
   copy a sync client leaves after a conflict, `... (transcript) 2.md`; a note that was renamed) holds what a
   transcript holds and has no chat to stand for. Its kind is `derived` (18 §1 rule 1b): it is not embedded,
   and the graph step, the search keys and the re-read never read it, so nothing that was heard goes to an
   agent through a stray copy. It stays the owner's file, found by its words like any derived note, and his to
   delete. (The passage rules keep their number: a vault with no such note is unchanged, and the night drops
   the rows of a note that is no longer embedded.)
6. **Known by its text too.** Two transcript notes have a path that does not say what they are: one that the disk
   lists in other letters (`Claude/transcripts/`, where a folder of that name was there before, on a disk that takes
   both for one), and one that a link elsewhere in the vault leads to. So the graph step, the search keys and the
   re-read also leave out every note that starts with the frontmatter of rule 3, `type: transcript` alone, and has a
   turn heading of rule 3 as its next line, whatever its path, its line ends and a byte-order mark (TR-56). In search
   such a note is what its path says. A note of the owner's with that frontmatter and other text is read as before.

## 2. Search

No hit's `path` is ever a transcript note: what a clip said is found as the conversation it was said in.

1. **Candidates.** A transcript note whose turns hold something is a candidate (04 §3) like any note (rule 7
   for one that holds nothing), so a tag filter or a folder that does not hold it leaves it out. Under a `scope` list (22 §5) it is kept exactly where `chats` is; a date
   window (27 §3) reads its turn dates as a chat's.
2. **Every lane.** In each lane (words, meaning, passages, keys, phrase) a transcript stands as its
   conversation: the conversation takes the better of the two places, and the lane holds it once. A transcript
   whose chat is not a candidate of this search is dropped from every lane.
3. **The passage lane** (22 §2). In the passage ranking's candidate list the conversation stands once, at the
   first of the two places, and it is fresh (22 §2 step 4) when the note that took that place is. A transcript
   changed since the night read it takes no place in this ranking. One that is as the night read it, whose chat was
   changed since and took the place, brings its conversation in through the other lane (§2.2). The
   conversation's anchors are those of the note that placed it; a fresh second note adds its own that are not
   there yet, up to three in all, one for an exchange. A transcript's anchors are its chat's (§1.4), so they
   point into the chat; a window of a long exchange of the transcript is named by its exchange alone (`t3.2` is
   given as `t3`), because the chat's windows are other ones.
4. **The archive** (29 §1). An exchange archived in a chat is archived in its transcript under the same
   anchor: its rows never score and the keyword lanes read the transcript without it. `scope=archive` lists
   the chat's exchange only.
5. **Media.** A transcript note is never a media file's parent (27 §4 step 1): its links to the clips and pictures do not
   make it the conversation the clip belongs to. Under a media scope (22 §5 step 3) its links are not read
   at all, with `media_files` off as with it on: the file is found through its chat, and no hit's path is
   the note.
6. Tools that show notes by path, date or link (`read_note`, `query_notes`, `list_recent`, `get_backlinks`)
   show a transcript note as the note it is.
7. **A transcript note whose turns hold nothing is no candidate of a search.** That is:
   - a note of headings alone, as when only its pictures are linked (§8.2);
   - a note that is its frontmatter alone (§8.5);
   - a note whose clips all said nothing: the line `(silence, {seconds} s)` (§5.5) holds nothing. A line is
     that line when it is exactly that, with a whole number for the seconds; the same characters inside a
     heard line are words;
   - a note of which nothing else is left once its archived exchanges are taken out (rule 4).

   "Nothing" is no character but white space (00 §3.3) outside the frontmatter, the turn headings and those
   lines. Such a note takes no place in any lane, and the words lane's N, avgdl and df (04 §4 step 3) are those
   of a search of the vault without the note: it changes no result. So the words of its headings, the paths
   of its clips and pictures, are not searched either. A tag filter, a date window and a `scope` (rule 1) are
   read from the note before this.

   A transcript note that holds something is read as every note is: the words lane and the phrase lane read
   its frontmatter, its turn headings and its name with what its turns hold (04 §4, §7), less its archived
   exchanges (rule 4).

   *Why (measured 27 Dec 2026 on a copy of a real vault, no call):* a note of headings alone is a very short
   document that holds its chat's title three times, so it outranked its own chat on the title's words and the
   chat took that place. With such a note for 51 of 104 conversations, 181 of 1,130 questions got another list,
   and one question about a voice clip lost its top-10 place, though such a note holds no word that was heard
   or read: only its headings, with the paths of its pictures. With this rule those notes change none of the
   1,130 lists.

   *Left as it is, and why:* reading a note that holds words without its headings and its name was built and
   measured the same day and is not in. On a copy with 7 real notes of voice clips it gave 8 more text
   questions their right answer first, but 3 questions about pictures ranked worse, and 151 instead of 79 of
   444 text questions got a conversation with such a note newly into their top 10. A conversation and its
   transcript are two documents of the words lane, of which the better place counts (rule 2); how much the
   second one should weigh is an open question, not settled by taking its headings out.

## 3. The night's other readers

- **The graph step** never reads a transcript note, nor any other note under `Claude/Transcripts/` (§1.5; 06 §3,
  24 §4 rule 1): its conversation is read already, and nothing a clip said goes to an agent a second time.
- **Search keys** (27 §5), **code memory** (30 §5) and **the archive's list** (29 §1) read chats, sessions and
  notes as before. A transcript note is none of these.
- **The self-test** (31 §7) probes chats only, and in its ranking a transcript's row counts as its chat's, as
  in a search: a chat found through what its clips said has not failed its probe. (One difference: §2 rule 7
  is a rule of search. The self-test reads rows and no note, so the row of a clip that said nothing still
  counts there for its chat.)

## 4. Hearing a clip

Transcribing is compiled into Enigma: no outside program is installed for it, and nothing is sent anywhere.
The model is Whisper `large-v3-turbo`, run on this machine through the tensor library Enigma already holds.

1. **Sound.** A clip is read as one channel at 16 kHz. A WAV file of 16-bit PCM, at any rate from 8 kHz up and
   with any number of channels, is read by Enigma itself: the channels are averaged and the rate is changed with a
   windowed sinc, so nothing above the new half rate folds back. One whose sound part says it is empty and
   is followed by bytes was never closed by its recorder and counts as another file (MD-17). Any other file goes through the converter of
   20 §1 when one is installed; without one it is a clip that cannot be read (§5.6).
2. **Windows.** The sound is heard in windows of at most 30 seconds, in order, without overlap. What a clip
   said is the words of its windows joined by one space.
3. **The silence guard.** No word is ever made for silence:
   - a window whose loudest sample is below 0.01 of full scale, or that is shorter than a tenth of a second,
     is quiet and is never given to the model;
   - for every other window the model reports a no-speech probability, the mean log-probability of the
     tokens it wrote (the closing token counted), and how likely the likeliest language is among the
     languages. The window is quiet when the no-speech probability is above 0.6; or the mean log-probability
     is below −1.0; or what it wrote holds no letter and no digit; or it wrote fewer than one word for every
     two seconds of the window while the language's probability is below 0.95;
   - a quiet window adds no word. A clip whose windows are all quiet said nothing: it is written as silence
     with its length (§5.5).

   These values are measured, 21 Dec 2026. This model's no-speech probability read 0.000 for every clip,
   digital silence included, so it is checked but decides nothing. For sound without speech (16 generated
   clips: noise, tones, melodies, chords, drums, bells) the model writes one or two words, most often a
   thanks, and is sure of them (mean log-probability −0.29 to −0.65, so the usual −1.0 alone lets them
   through); but they are few for the length (at most one word in seven seconds) and the language is unsure
   (0.28 to 0.84). Speech of four seconds or more read 0.988 or more for the language. A first value of −0.6
   for the log-probability wrote real speech as silence in a run over 540 clips (one of 22 seconds) and was
   given up. Known limit: a long window in which only a word or two are said, in a language the model is
   not sure of, is written as silence.
4. **Decoding.** Greedy, with time stamps, which are not kept: without them the model often ends a window at
   its first pause (seen in that run: two words for 20 seconds of speech). The reference rules for stamps
   apply: a window opens with a stamp of at most one second; an opening stamp is followed by words; a stamp
   that closes words is followed by the next opening stamp or the end; stamps never go backwards; and a
   stamp is taken whenever the stamps together are likelier than any other token. The model's own list of
   suppressed tokens and its other special tokens are never written. The language is the one the model's
   first step finds likeliest when its probability among the languages is 0.9 or more; a window heard less
   surely than that (a clip of a second often is) is decoded in the language of the last window that was
   sure, clips being heard in their conversation's order.
5. **The model's files** are `model.safetensors`, `config.json` and `tokenizer.json` in the folder the setting
   `speech_model` names. Before every load each of the three must have the size and the SHA-256 of the fetch
   table (15 §11); otherwise nothing is loaded and the step says which file differs. The model is loaded once
   in a run, at the first clip that needs it, and never by the server.

## 5. The night step

`enigma-night transcribe VAULT [--state-dir DIR] (--deadline EPOCH | --attended [--minutes N])` hears the clips
that have no transcript yet and writes the notes of §1. It runs as a process of its own, so that when it ends
no speech model is in memory. The night of the program runs it as its last step (37 §5). Its lines hold counts and never a word that was heard.

1. **When it does nothing.** Under `mode lite` it prints `lite: nothing to do`. With the setting `transcripts`
   off (the default) it prints `transcripts: switched off`. While a model server of this state folder runs
   it prints `transcripts: not started: the model server is running`, and while another run of this step, or the stages' pass of §8.5, holds
   `transcripts.lock` in the state folder, `transcripts: not started: another run is hearing clips`. Each time
   it exits 0 and reads no clip. A lock that cannot be taken for any other reason is an error with exit code 2: a
   disk that cannot lock would otherwise hear no clip on any night and say nothing.
2. **Which clips.** Every audio file of the vault (20 §1) whose parent (27 §4 step 1) is an exchange of a chat
   with a plain anchor `t{n}`. For this step a file is also named by the export's record of a recorded turn: a
   line that is one JSON object holding `"asset_pointer": "{scheme}://{id}"`, `{id}` starting the file's name
   as in 27 §4. Such a record counts after an asset pointer and before a markdown link, so a recorded turn's
   clip stands in its own turn and not under a list of links in the chat's head. The parent of 27 §4, which
   media search uses, is not changed by this. A file with no parent is counted `in no conversation`; one whose parent is the
   chat's head or an exchange with a repeated number is counted `outside a numbered turn`. Neither is heard. A
   file whose bytes are not on this machine (24 §2) is counted `waiting in iCloud` and is not opened.
3. **What is kept.** `transcripts.json` in the state folder holds, for each clip that was heard, the SHA-256 of
   its bytes, its length in whole seconds (at least 1) and what it said; and for each clip that has no sound
   or whose hearing failed, that hash and the reason. A clip is heard again only when its bytes, the rules' number (`2`) or the
   model changed: a file whose bytes were heard under another path (a clip that was moved, or a copy) takes
   what was kept for them and is not heard. The file is written after every clip, so a run that is cut off loses one clip at most. It
   holds everything that was said, so it is the owner's alone (mode 0600 where the system has modes).
4. **Order and stopping.** Clips are heard conversation by conversation in path order, and inside one in the
   order of their place in the chat. The step stops taking clips when the deadline has passed or the machine's
   memory pressure is critical (20 §4); it checks before every clip and every window, and a clip cut off
   mid-way is not kept. It also stops when the time left is shorter than the longest window heard in this run, so
   that the notes are written before the guard of 19 §3.5 ends the process. What is left is counted and waits for another run.
5. **The notes.** (A word that was spelled out is the one change to a heard text, and only with its setting on: §6.) After the last clip, for every chat with a kept clip, the note of §1.3 is worked out from
   what is kept and written when its bytes differ from the file's (03 §5.2); a run with nothing new writes
   nothing. (With `picture_notes` on this is the pass of §8.5, which also writes the pictures.) A clip that said nothing is the paragraph `(silence, {seconds} s)`. Nothing that was heard is left
   out or changed; it is written as one line, and one that begins with `#` gets a `\` before it, so that no
   heard text is ever a turn heading of the note. A transcript note whose chat is gone is counted and never deleted.
6. **Nothing here fails the night.** A file that is damaged, empty, of a format nothing here reads, or whose
   hearing fails is counted with its reason: `unreadable` (damaged, or a format nothing here reads), `no sound`
   or `hearing failed`. The last two are kept as such (step 3) and not tried again until the file's bytes
   change. An `unreadable` file is not kept: it is tried at every run, because a converter may have been
   installed since.
   A model that cannot be loaded ends the run with one line that says why; every clip then waits. The step
   exits 0 in all of these; it exits 2 only for a vault or state folder it cannot open, a lock it cannot take for another reason than step 1's, a names file that is
   no list of names (§7.1), or a `transcripts.json` it cannot read, which it leaves as it is. That file's
   fault is named by its place alone (`transcripts.json cannot be read (line {l}, column {c})`): the file
   holds what was heard, and a word of it must not reach what the program prints.
7. **Lines.** (With `picture_notes`, also the lines of §8.5; `note(s) written` then counts the notes with pictures
   too.) `transcripts: {heard} heard ({silent} silent), {left} left` and, each only when its count is not
   zero: `transcripts: not read: {n} {reason}` per reason, `transcripts: {n} waiting in iCloud`,
   `transcripts: {n} in no conversation`, `transcripts: {n} outside a numbered turn`,
   `transcripts: {n} note(s) written`, `transcripts: {n} note(s) whose conversation is gone`,
   `transcripts: stopped: {why}`.

## 6. A word that was spelled out

A speaker who spells a word aloud is heard letter by letter, and the model writes the letters with hyphens
between them (`B-L-A-N-E 3.0`). With the setting `spelled_words` on, such a word is written in the note as one
word (`BLANE 3.0`). The setting is on by default (off under `lite`), and off means every note is written exactly as §5.5 says.

1. **Where.** The rule is applied when the note is written (§5.5), to each heard paragraph and to nothing
   else: never a heading, a clip's link or the silence line. What is kept in `transcripts.json` stays what
   was heard, and the rules' number stays `2`: no clip is heard again for this setting, and switching it off
   writes the notes back as they were heard.
2. **The rule.** A paragraph is one line of pieces with single spaces between them. In a piece, a *run* is
   three or more single capital letters `A` to `Z`, each joined to the next by exactly one hyphen-minus. A run
   is written without its hyphens, its capitals kept, unless one of these holds; then it stays as heard:
   - a hyphen-minus stands directly before or after the run in its piece (`B-L-A-N-E-3`, `B-L-A-`);
   - all its letters are the same letter (`I-I-I`: a stutter);
   - each letter is the next letter of the alphabet after the one before (`A-B-C`, `X-Y-Z`);
   - the piece before or after the run's piece is a *left-over* of a spelling that was cut by a pause: with
     every character that is no letter, digit or hyphen taken off its ends, it is single capitals joined by
     hyphens with a hyphen at its start or its end, however many (`B-L-A-`, `-E`); or two single capitals
     with a hyphen (`N-E`, `A-B`); or one single capital that is not the word `I` or `A` (`E`);
   - the run's own piece holds a left-over beside the run, parted from it by a dash, dots or any other
     character that is no letter, digit or hyphen (`B-L-A—N-E`, `B-L-A...N-E`).
   A half-joined word (`BLA N-E`) is worse than what was heard, so a spelling that was cut is left whole.
   Applying the rule twice gives what applying it once gives.
3. **What it does not do.** Lower-case letters, digits, and letters set apart by spaces, commas or full stops
   are not touched (`b-l-a-n-e`, `G-P-T-4`, `B, L, A, N, E`). Other scripts are not touched (shortcut: `A` to
   `Z` only; widen when a clip in another script shows a spelled word). Known limits, each a wrong or missed
   join that no rule on the text alone can settle: letters named one by one as a list are joined (`S-M-L`,
   `B-D-A-C`); a word spelled so that it would be read letter by letter is joined (`W-A-L-K`); a spelling
   beside a two-letter one stays as heard (`B-L-A-N-E A-I`); a spelling cut into two parts of three letters
   or more is written as two words (`B-L-A N-E-S` as `BLA NES`), as two spellings side by side are; and a
   spelling cut by words spoken in between is half joined (`B-L-A, uh, N-E`).
4. **Its line.** A run that wrote notes adds `transcripts: {n} spelled word(s) written as one`, n being the
   runs joined in the notes it wrote, when n is not 0.
5. **Before it is switched on for a vault** (the marks, set before measuring): on a copy of the kept
   transcripts, with the setting off a run writes no note; with it on, the runs joined are exactly the runs
   that a count of the kept texts found beforehand, only notes that hold a joined run are written again, and
   in those notes every line that holds no run is byte for byte as before. The owner reads every joined run
   before the setting is switched on in his own vault.

## 7. Names the model is told to expect

A name the model does not know is heard as a common word that sounds like it (`Claude` as `cloud`). The owner
can tell the model which names to expect. Nothing here hears a kept clip again, and with no names every window
is decoded exactly as §4 says.

1. **The list.** The file `speech_names.txt` in the state folder, written by the owner, one name a line, in his
   order. It is no setting: `enigma-mcp switch` prints the values of settings, and a name must not appear in
   what a program prints. A byte order mark at the start of the file is passed over. Lines are trimmed; an
   empty line is passed over; a name given twice (letter case ignored) counts once. A name is at most 40
   characters, each a letter, a digit, a space, `-`, `.` or `'`, with at least four letters and at most three
   words; any other line is no name. Four letters, because a shorter name is one letter from too many
   everyday words; three words, because no more are ever replaced (point 4). (shortcut: a letter is what
   Unicode calls alphabetic, so a name written with combining marks cannot be listed; widen when one is
   wanted.) A file with a line that is no name, or one that cannot be read as text, fails the step at once,
   whether or not a clip waits, with `speech_names.txt: line {n} is not a name` or
   `speech_names.txt cannot be read`, and nothing is heard until the file is put right. No file, or one with
   no name, is no names. The step's lines gain `transcripts: {n} name(s) expected` when there are names; a
   name itself is never printed. The step makes the file readable by its owner alone, as it does for the
   other files of the state folder.
2. **What the model is given.** The names as one text (a space, the names joined by a comma and a space, a
   full stop), as tokens after the token `<|startofprev|>` and before the start token of §4.3; a token that
   is no word token is left out. At most 64 tokens: a longer list fails the load with
   `the names are longer than the prompt holds: {n} tokens, 64 at most`, so the list that was measured is the
   list that runs. The tokens can only be counted with the model's tokenizer, so this one fault shows when
   the model is first loaded, on a night with a clip to hear. Those tokens are never part of the text that
   is written.
3. **Two decodes of a window, and only where a name may have been missed.** The window is decoded without the
   names, exactly as §4.3, and the silence guard judges that text alone: a window that says nothing without
   the names says nothing with them, and a window that says something without them is never judged a second
   time: what the second decode changes cannot make it silent. Only when that text holds a *near miss* is
   the window decoded a second time, with the names, from the same heard sound. A near miss is one to three
   words in a row, none of them part of a listed name *as written*, whose letters, joined and in lower case,
   are within the *likeness* of a listed name's letters: an edit distance (letters put in, taken out or
   changed) of at most a third of the name's letters, rounded down (`cloud` and `Claude`: 2 of 6; `blame`
   and `Blane`: 1 of 5, while `place`, at 2, is none). Rounded up, a name of five letters was within reach
   of words so common that a fifth of the kept clips of one vault held a near miss of it. Words are a
   listed name as written when they are its words in order, letter case, the punctuation around each word
   and a closing `'s` aside; and when letters are counted, a closing `'s` of a word is set aside too. So a
   name that was heard right is never a near miss, of itself or of another listed name that is like it.
4. **What the second decode may change.** The two texts are laid side by side word by word (their longest
   common run of equal words). Where they differ, the first text's words are kept, unless all of this holds:
   the second text's words there are one listed name as written, by themselves or together with the equal
   words directly beside them (`Marlow Vance` against `Marlowe Vance`: one word differs, and with its equal
   neighbour the second text holds the name); the first text's words at that same place, one to three of
   them, are a near miss of that name; and none of them is part of a listed name as written, which also
   rules out a difference of letter case alone. Then the name is written, in the owner's spelling, with the
   punctuation that stood before the first of the replaced words and after the last, and with the closing
   `'s` of the last replaced word if it had one; nothing of the second text is written, its `'s` neither.
   A word of the first text that is punctuation alone, at either end of the replaced words, stays where it
   stood. So the only text that can enter a transcript is what the model wrote without the names, or a
   listed name in place of words that resemble it. A second decode that fails changes nothing.
5. **What it cannot do.** A common word that was really said, and that resembles a listed name, can be
   written as the name: no rule on the text can tell, so the list is short, holds no name that is also a
   word its owner uses, and the owner reads the changes before the names are used on his vault (the marks
   below). A clip that is kept is not heard again: the names reach clips heard from then on, and a kept clip
   changes only when its owner takes its entry out of `transcripts.json`.
6. **Before the names are used on a vault** (the marks, set before measuring): on a copy, every kept clip
   whose text holds a near miss of a listed name is heard twice, without and with the names. (a) A clip that
   says nothing without the names says nothing with them. (b) In every clip, the two texts differ only in
   words replaced by a listed name: 0 other words differ. (c) The owner reads every replaced word, and no
   replacement of a word he meant is accepted: one such replacement takes its name off the list. (d) The
   time the second decodes add is counted and stated.


## 8. Pictures in the note

**Normative.** Acceptance: `acceptance/transcripts.yaml` (TR-46 to TR-54). Code: `src/picture_notes.rs`,
`transcripts::write_notes`, `transcripts::picture_pass`, `src/bin/enigma-night.rs`. Switch: `picture_notes`
(27 §7.5).

The owner decided on 24 Dec 2026 that a conversation's note also holds what was read in its pictures: every
picture that stands in a numbered turn is linked in that turn, and the words the upload gate read in a picture
it cleared stand under it (27 §7.5), with no look of his. A picture the gate holds has its link and no word.
What was read in a cleared picture is written whole, within the caps of step 3 (his decision of 5 Dec 2026:
a note hides nothing of what a clip said or a cleared picture showed).

1. **Which pictures, which words.** With the words switched on (27 §7.5: `picture_notes`, `captions` and
   `ocr` on, not under `lite`), a chat's pictures are the image files (20 §1) that are placed in a turn with a
   plain anchor `t{n}` as a clip is (§5.2): a file has one place, so a picture that two chats link stands in
   one of them. A picture's words are those `picture_words::current` gives for the hash of the file's bytes as
   they are when the note is written (27 §7.5); a file whose bytes are not on this machine is not fetched for
   it and has no words that night. With the words switched off no chat has pictures.
2. **Shape.** A turn names its clips and its pictures together, in the chat's order, joined by `; ` (§1.3).
   A picture is `[picture]({link})`; with `k` lines of its words in the body it is `[picture]({link}), {k}
   lines`; and when its text has `n` lines of which a cap (step 3) left `k`, `[picture]({link}), {k} lines of
   {n}`. The link is the file's path relative to the note, whatever the picture's verdict. The body holds one
   block for each clip (its paragraph) and for each picture with lines (those lines), in the same order, with
   one empty line between blocks. A turn whose pictures have no lines and that holds no clip is its heading
   alone. An exchange is written when one of its turns holds a clip or a picture.

   **A quoted line** is `> ` and the line of the judged text (`>` alone for an empty line), with a backslash
   before each `\`, `[`, `]`, `<`, `#`, `` ` ``, `~`, `$` and `%` and before a `(` that follows `]`, and with a
   space for each control character, line or paragraph separator, and direction mark or control (U+061C,
   U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069). So no line of a picture is a turn heading, a
   frontmatter mark or an export's record, and none holds a link, an embed, a wikilink, an asset pointer, an
   HTML tag, a tag, a code fence or code span, a comment or a formula: the note splits into the chat's
   exchanges as before (§1.4), every reader of links finds the note's own links and no other, and a viewer of
   the note runs, fetches and hides nothing for a picture's words. Taking off the `> ` and the one backslash
   before each marked character gives the judged line, with those characters as spaces.
3. **Caps.** Whole lines of a picture's text are written while they stay within 6,000 characters of that text,
   and within 100,000 characters of the texts of all pictures of the note together, in the note's order. A
   picture past a cap keeps its link, with the count of the lines that were written (`0 lines of {n}` for
   none).
4. **Reading the shape back.** `turns(note)` gives the turns of a note in the shape of §1.3 and step 2, and
   nothing for any other text: a note that was changed by hand is never guessed at. A link is taken as it
   stands, so a note stays in the shape when another program wrote a path into a link (the sort of 21).
   `without_pictures(note)` gives the note with every picture and its lines taken out and the rest written as
   the note of its clips alone is (a turn that held only pictures is gone, an exchange that held only pictures
   is gone with its first turn); the same text for a note that names no picture; and nothing for a note that
   names a picture and is not in the shape. For every chat, clips and pictures, taking the pictures out of the
   note gives, byte for byte, the note of the clips alone. A note is read for this as the vault's notes are
   (00 §3.1: `CR LF` as a line end), without a byte-order mark.
5. **Who writes, and when.** One pass writes the notes, under the transcribe step's lock
   (`transcripts.lock`).

   **The transcribe step** runs it at its end (§5.5). For each chat with a kept clip it writes the note from
   the kept hearings and the chat's pictures when its bytes differ, as it always wrote the note from the kept
   hearings, whatever stood there. It writes the notes of the chats with no picture first, and reads no
   picture before that. A chat with no kept clip it leaves alone, as before. A note of clips alone is byte for
   byte what it was before this section.

   **`enigma-night stages`** runs it after the captions stage. It waits for the lock until its stop and, when
   it cannot have it, prints `picture notes: not written: the transcribe step is running` and leaves the work
   to that step's own pass and to the next night. It reads the switches again once it has the lock. The
   transcribe step alone writes what was heard: the stages write only pictures. For each chat that has a
   picture, or whose note names one:
   - when there is no note, or the note's heard part (the note with its pictures taken out, step 4) is, byte
     for byte, what the kept hearings give for the chat (§5.3: nothing for a kept file that is missing, of
     another model or cannot be read), the note is written from the kept hearings and the pictures, when its
     bytes differ;
   - otherwise nothing that was heard is written anew: the pictures are taken out of the note as it stands, a
     note with no picture to take out is left byte for byte, and the note gets its pictures when the transcribe
     step has written it. That is so while a new model's hearing has not reached the chat, after a clip was
     heard again, moved or deleted, and for a note of what was said that was typed or changed by hand;
   - a note that names a picture and is not in the shape is left whole and counted.

   It does not touch the note of a chat with no picture that names none. Every other note under
   `Claude/Transcripts/` (not a chat's own in other letters, on a disk that takes both for one file, TR-59)
   that names a picture (a stray copy of §1.5, the note of a chat that is gone or was
   moved) has its pictures taken out the same way, whether the words are on or off; one that is not in the
   shape is left whole and counted. A note that is not on this machine is not fetched, and it, a note that
   cannot be read and a note whose bytes are no text are counted with those that could not be written: such a
   note is no missing note, and it is never written over. A folder under `Claude/Transcripts/` that cannot be
   listed counts as one such note. They are counted only where something hangs on them: kept words exist (27
   §7.5), or the note's chat has a picture; in a vault that never had the words switched on, nothing is said
   of a note that cannot be read. A note that cannot be written is counted, and the pass goes on with the next (the
   transcribe step, as before, ends with the error of a note it cannot write). No note is deleted: one whose
   last part is taken out is its frontmatter alone.

   **Switched off.** With the words switched off (27 §7.5), `enigma-night stages` runs the pass before
   anything else, also under `lite` and before it looks at its own lock: it takes the pictures out of every
   note. Only when no note under `Claude/Transcripts/` names a picture any more, none was left as not in the
   shape and none could not be read or written, are the kept words removed (27 §7.5); until then the next run
   tries again. It reads the notes of that folder and, when none names a picture, nothing else: it takes no lock and prints
   nothing.

   **Lines.** They hold counts only: `picture notes: {a} picture(s) linked, {b} with words, {c} cut short`
   (with the words on), `picture notes: {n} note(s) written` (the stages; the transcribe step counts them in
   its own line), `picture notes: the pictures were taken out of {n} note(s)`, `picture notes: {n} note(s)
   get their pictures when their clips are heard again`, `picture notes: {n} note(s) left as they are: not in
   the shape this program writes`, `picture notes: {n} note(s) could not be written`; each only when its count
   is not 0. A pass that fails prints `picture notes: {reason}`, a fixed sentence with the path of the file it
   failed on, as the other stages do. The stages print no count of spelled words (§6.4).
6. **What stays shut.** The rules of §1 to §3 hang on the note's path and hold for its pictures' words as for
   what was heard: no cloud stage reads the note (§3), so no prompt holds a word that was read in a picture;
   the note is never a picture's parent (§2.5); no hit's path is the note (§2), and what a picture said is
   found as the conversation it stands in; and no line that a program prints holds a word that was read.
7. **Named limits.**
   - The words in a note are those of the latest pass. A picture that is held, kept back or changed after it
     keeps its words in the note until the next pass. The stages' pass covers every note; the transcribe
     step's covers the notes of chats with a kept clip alone. Where the stages do not run (the `librarian` job alone; a night with its stages step turned off) nothing takes words out of the notes and nothing removes the kept
     words: `enigma-night stages VAULT --attended` does it once.
   - The night's snapshot (17 §3.1) copies the vault and the state folder before the stages run. So the
     snapshot of the night in which a picture was held or kept back, or the words were switched off, still
     holds the note and the kept file as they were, until it is removed (14 dates by default; a pinned one
     stays). A sync service's versions and a backup of the vault hold a note as it was, too.
   - A note names the vault path of every picture of a numbered turn, also of one that is held or not
     released, and also where the chat names the file only by an asset pointer. `read_note` and
     `get_backlinks` show it. That is a note's text, not a search's `file` (27 §4).
   - A note that names a picture and is not in the shape keeps the words it holds, the chat's own note and a
     stray copy alike: the stages never guess at a note that may hold its owner's words. It is counted every
     night while one of its headings names a picture, until it is put right or removed; the transcribe step
     writes the note of a chat with a kept clip anew, as it always did.
   - A note whose heard part is not what the kept hearings give gets no pictures until the transcribe step
     has written it. With `transcripts` off that can last: a clip that was deleted after it was heard, a note
     typed by hand, and a change of `spelled_words`, which changes what the kept hearings give for a note with
     a spelled word. One night with `transcripts` on, or removing the note, lets it be written anew.
   - A note's lines are embedded with its exchange and leave the passage store when they leave the note, at
     the next embedding (TR-54). Under `lite` nothing embeds, so rows an earlier night under `full` stored
     stay until an embedding runs again.
   - A copy of a note that lies outside `Claude/Transcripts/` (a note the owner moved) is the kind its new
     path gives it: the night's cloud readers read it as any note, so its words, heard or read in a picture,
     can reach an agent. No rule here follows a note the owner moved.
   - With several pictures in a turn, a block is its picture's by the order and the line counts in the
     heading alone. A picture in a turn of another role than the user's or the assistant's is written into the
     note and adds nothing to the exchange's text (18 §2).
   - A bare web address in a picture's words can be clicked in the note; lists, emphasis and tables in them
     are drawn as such by a Markdown viewer.
   - A line of a picture's text that alone is longer than a cap is not written, nor any line after it; the
     heading says `0 lines of {n}` or fewer lines than the text has.
   - While the stages' pass holds `transcripts.lock`, a transcribe run that starts prints that another run is
     hearing clips and ends (§5.1). The night runs the two one after the other; only a run by hand can meet
     the pass.
   - The pass is not held by the stages' stop: with the words on it reads each note of the vault and hashes
     each placed picture once a night, after the gate.
