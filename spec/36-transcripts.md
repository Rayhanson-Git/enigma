# 36 — Transcripts: what was said in a voice clip, kept as a note

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/transcripts.yaml` (TR cases).
Code: `src/transcripts.rs`, `src/passages.rs`, `src/lane.rs`, `src/search.rs`, `src/archive.rs`,
`src/media_map.rs`, `src/indexer.rs`.

The words heard in a conversation's voice clips are kept in the vault, one note per conversation (the owner's
decision of 7 Dec 2026). This file says what that note is and how search and the night treat it.

These rules hang on the note's path, never on a switch: a transcript note that exists is treated this way in
every mode, also when the part that writes such notes is off. In a vault that holds no transcript note every
answer and every file is exactly as before this file.

## 1. The transcript note

1. **Path.** The transcript note of the chat `{chat}.md` is `Claude/Transcripts/{chat} (transcript).md`, `{chat}`
   being the chat's vault-relative path without `.md`. **chat_of(path)** gives the chat's path for such a path
   and nothing for any other; **path_of(chat)** is its inverse. The name differs from the chat's, so a link by
   name to the chat still means the chat.
2. **Kind.** Its kind is `transcript` (18 §1 rule 1a). It is embedded.
3. **Shape.** After the frontmatter the note holds turn headings (18 §2) and nothing before the first. For every
   exchange of the chat that holds a clip, in the chat's order:
   - the exchange's first turn, under the chat's own heading for it, whether or not it holds a clip;
   - then every later turn of the exchange that holds a clip, under the chat's heading for it.

   A turn that holds clips names them in its role: `### {n}. {base role} ({clips}) - {date}`, where `{clips}` is
   one `[clip]({link}), {seconds} s` per clip, joined by `; `. The link is relative to the transcript note. The
   turn's body is what was heard in its clips, one paragraph per clip in the clips' order. A turn written only
   to open its exchange has the chat's base role, no clips and no body.
4. **Passages.** A transcript note is split as a chat is (18 §2, §4). Its base roles are the chat's, so an
   exchange of the transcript has the anchor and the date of the same exchange of its chat, and its text is the
   words heard, each turn under `User:` or `Assistant:`.

## 2. Search

No hit's `path` is ever a transcript note: what a clip said is found as the conversation it was said in.

1. **Candidates.** A transcript note is a candidate (04 §3) like any note, so a tag filter or a folder that
   does not hold it leaves it out. Under a `scope` list (22 §5) it is kept exactly where `chats` is; a date
   window (27 §3) reads its turn dates as a chat's.
2. **Every lane.** In each lane (words, meaning, passages, keys, phrase) a transcript stands as its
   conversation: the conversation takes the better of the two places, and the lane holds it once. A transcript
   whose chat is not a candidate of this search is dropped from every lane.
3. **The passage lane** (22 §2). In the passage ranking's candidate list the conversation stands once, at the
   first of the two places, and it is fresh (22 §2 step 4) when the note that took that place is. A transcript
   changed since the night read it takes no place in this ranking. The
   conversation's anchors are those of the note that placed it; a fresh second note adds its own that are not
   there yet, up to three in all. A transcript's anchors are its chat's (§1.4), so they point into the chat.
4. **The archive** (29 §1). An exchange archived in a chat is archived in its transcript under the same
   anchor: its rows never score and the keyword lanes read the transcript without it. `scope=archive` lists
   the chat's exchange only.
5. **Media.** A transcript note is never a media file's parent (27 §4 step 1): its links to the clips do not
   make it the conversation the clip belongs to.
6. Tools that show notes by path, date or link (`read_note`, `query_notes`, `list_recent`, `get_backlinks`)
   show a transcript note as the note it is.

## 3. The night's other readers

- **The graph step** never reads a transcript note (06 §3, 24 §4 rule 1): its conversation is read already,
  and nothing a clip said goes to an agent a second time.
- **Search keys** (27 §5), **code memory** (30 §5) and **the archive's list** (29 §1) read chats, sessions and
  notes as before. A transcript note is none of these.
