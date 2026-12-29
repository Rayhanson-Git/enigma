# 18 — Kinds and passages

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/passages.yaml` (KD, PS cases).

A long note is found by its beginning only when it is embedded whole (01 §8: 512 tokens). This file defines the
unit that meaning search works on instead: the **passage**. It also defines the **kind** of a file, which
decides whether the file is embedded at all. Both are pure functions of a path and a text: no model, no state.
Nothing in the server uses them yet; the passage store (a later spec) is built on them.

---

## 1. Kind

**kind(path, text)** → one of `chat`, `entity`, `session`, `instruction`, `derived`, `media`, `note`, `transcript`. `path` is
vault-relative with `/` separators; `text` is the note text when it is known. The first matching rule wins:

| # | Rule | Kind |
|---|---|---|
| 1 | the path does not end in `.md` (00 §2) | `media` |
| 1a | the path is a transcript note's (36 §1.1) | `transcript` |
| 1b | the path starts with `Claude/Transcripts/` and is no transcript note's (36 §1.5) | `derived` |
| 2 | the path is `Claude/Evals.md`, `Claude/Organizer.md`, `Claude/Librarian.md` or `Claude/Archive.md` (since rules version 3, 29 §1); or a folder in the path is named `dreaming`, `skills` or `snapshots`; or the file is named `DREAMS.md`; or its name starts with `Attachment Inventory` | `derived` |
| 3 | the path starts with `Claude/Graph/` | `entity` |
| 4 | the file is named `CLAUDE.md`, `AGENTS.md`, `SOUL.md`, or is `Claude/README.md` | `instruction` |
| 5 | `text` is given and holds two or more turn headings (§2) | `chat` |
| 6 | the path starts with `Claude/Sessions/`, or a folder in the path is named `daily` | `session` |
| 7 | anything else | `note` |

Folder and file names in rules 2, 4 and 6 are compared exactly. A `derived` file is written by a program from
other notes (reports, eval sets, an agent's dream files, copies of skills, backups, generated listings).
**embedded(kind)** is false for `derived` and true for every other kind. `media` files are embedded by a model
that takes the file itself, not by the passage rules below. A `transcript` is split as a `chat` is (§2, §4), and
search gives its hits as its chat's (36).

## 2. Turn headings and exchanges

A **turn heading** is a line of the form `### {n}. {role} - {YYYY-MM-DD HH:MM:SS}` (n = decimal digits; role =
any text; trailing spaces allowed). The **base role** is the role up to a ` (`: `Tool (web.run)` → `Tool`.
A turn is its heading plus the lines up to the next turn heading; its **body** is that text without the heading,
stripped (00 §3.3).

An **exchange** starts at every turn whose base role is `User` and runs up to the next such turn. Turns before
the first `User` turn form a leading exchange. An exchange's:

- **anchor** is `t{n}`, n taken from its first turn's heading as written;
- **date** is the timestamp of its first turn's heading;
- **text** is, for each of its turns whose base role is `User` or `Assistant` and whose cleaned body (§2.1) is
  not empty, in order: `{base role}: {cleaned body}`, joined by one blank line. Turns of any other base role (`Tool`, `System`, …)
  belong to the exchange but add nothing to its text: tool output is bulky, repeats itself and is not what
  was said.

### 2.1 What was said

An export writes records into `User` and `Assistant` turns that nobody said: stored profile instructions, the
model's thoughts, tool calls written as code, pointers to voice recordings. They made up most of the text of
some chats and none of it is something a person would search for. Before a `User` or `Assistant` turn's body is
used for an exchange's text it is **cleaned**:

1. A body whose first line starts with `_Content type: ` (the export's mark for a message that is not plain
   text: `user_editable_context`, `thoughts`, `code`, `reasoning_recap`, …) adds nothing.
2. Otherwise, outside fenced code blocks (§3), these are removed:
   - a line that is an asset pointer and nothing else: `[asset: {scheme}://{anything}]`;
   - a JSON object that has a top-level `content_type` key, written on one line, or as a block from a line
     that is exactly `{` to the next line that is exactly `}` (a voice pointer, an audio transcription
     record, a `{"content_type": "text"}` stub).
   A line or block that only looks like it stays: text that is not valid JSON, JSON without that key, an asset
   pointer inside a sentence.
3. The result is stripped. Nothing left → the turn adds nothing.

The turn still belongs to its exchange, and a `User` turn still starts one: only the text changes. An exchange
whose text is empty is dropped as before (§4 step 3).

## 3. Sections

For a note that is not a chat. The frontmatter (03) is left out. A **heading line** is a line of one to six `#`
followed by a space, outside a fenced code block (a fence opens and closes on a line starting with three
backticks or three tildes). A **section** is a heading line plus the lines up to the next heading line; text
before the first heading line is a section too. A section whose text is empty after stripping is dropped.
Sections are numbered from 1 in order, after dropping.

## 4. split(path, text, max_chars) → passages

Each passage is `{anchor, date, text}`; `date` is null outside chats. `max_chars` counts characters (Unicode
scalar values) and must be at least 1.

1. kind = kind(path, text). Not embedded, or `media` → no passages.
2. `chat`: the text before the first turn heading, without frontmatter, is one unit with anchor `head` and no
   date; then one unit per exchange (§2). Any other kind: sections (§3) are packed in order into units: a unit
   takes following sections while its text (sections joined by one blank line) stays within `max_chars`; its
   anchor is `s{number of its first section}`. A note that fits is therefore one passage.
3. A unit whose stripped text is empty is dropped.
4. **Windows.** A unit within `max_chars` is one passage. A longer one is cut into windows of at most
   `max_chars`, in order, without overlap: paragraphs (text between blank lines) are packed greedily; a
   paragraph that is itself too long is cut at line ends; a line that is too long is cut at `max_chars`
   characters. Each window is stripped; empty windows are dropped. The first window keeps the unit's anchor,
   window k (from 2) has anchor `{anchor}.{k}`; every window keeps the unit's date.

5. **Unique anchors.** A chat that writes a turn number twice (a merged or continued export) would give two
   units one anchor. The k-th unit with an anchor already used (k from 2) gets `~{k}` appended before it is
   cut into windows: `t2`, `t2~2`, and that one's windows `t2~2.2` ….

Anchors are unique within a note and stable while the text above them keeps its turn numbers or section order.

## 5. Acceptance map

| Cases | Section |
|---|---|
| KD-01…KD-04 | §1 |
| PS-01…PS-09 | §2–§4 |
| PS-10…PS-13 | §2.1 |
| PS-14 | §4 step 5 |
