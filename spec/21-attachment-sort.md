# 21 — Attachment inventory and sort

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/attachments.yaml` (AS cases).

A chat export leaves its files in one pile. This gives every file its conversation, moves the loose ones into
one folder per conversation, and rewrites every link, with one command that puts everything back. It is part of
`enigma-night`, not of the MCP server. It is the one place where Enigma moves files it did not write, so it
never runs by itself: the default is a dry run, the real run is one attended sitting, and nothing is deleted.

---

## 1. The export

EXPORT is a folder in the vault, named by `--export` (vault-relative). Inside it:

- a **conversation note** is a note anywhere under EXPORT whose frontmatter has `conversation_id`; that id
  names the conversation;
- SOURCE is `EXPORT/_source-export`: the files of the export;
- **export data** are the `.json` files directly in SOURCE. A file there named `conversations*.json` is a JSON
  array of conversations, each with `conversation_id` or `id`.

## 2. Links

A **link** is a Markdown link `[text](target)` or image `![text](target)` in a note. The target runs from `](`
to the matching `)` on the same line; parentheses inside it must balance. Enclosing `<` `>` are dropped.

- A target that starts with `#`, or with a scheme (`https:`, `mailto:`, `sandbox:` …), is **external**.
- Any other target **resolves** when it names a file in the vault walk: taken as written, then
  percent-decoded, then without a trailing ` "title"`, then without a `#fragment`; relative to the note's
  folder, or to the vault root when it starts with `/`. A target that leaves the vault does not resolve.

The **link table** of a vault is every (note, resolved file) pair, with repeats. Pasted text that only looks
like a link does not resolve and is not in it.

`enigma-night links VAULT [--list]` prints `links: {n} resolve, {n} do not` and, with `--list`, one line
`{note}: {target}` per link that does not.

## 3. Inventory

Every file under SOURCE gets a class, its parents and, when it is to move, a destination. A symbolic link under
SOURCE that leads to a file of the vault makes the plan refuse with its name: moving it would move the file it leads to
(AS-31). One that leads out of the vault is not seen by the walk (04 §2) and stays where it is.

| Class | Rule (first match) | Sort |
|---|---|---|
| `data` | a `.json` file directly in SOURCE | stays |
| `voice` | `SOURCE/{id}/audio/…` where `{id}` is the id of a conversation note | stays |
| `sorted` | under `SOURCE/{id}/…` for such an id, or under `SOURCE/_shared/` or `SOURCE/_no-live-conversation/` | stays |
| `loose` | anything else | moves |

**Parents** of a file are conversation notes, found in this order; the first source that gives any wins:

1. `link`: the conversation notes that link to it (§2);
2. `folder`: the conversation note whose id is the file's first folder under SOURCE;
3. `data`: the export data. The file's id is the start of its name matching `file[-_][A-Za-z0-9]+`; a
   conversation of the export data that mentions that id, and that has a conversation note, is a parent;
4. none.

**Destination** of a loose file named NAME:

| Parents | Destination |
|---|---|
| exactly one, with conversation id ID | `SOURCE/ID/files/NAME` |
| two or more | `SOURCE/_shared/NAME` |
| none | `SOURCE/_no-live-conversation/NAME` |

When the destination is taken (by an existing file or an earlier move of this plan, in path order), ` (2)`,
` (3)` … is put before the extension. Names are compared without case, because most disks would treat
`Photo.PNG` and `photo.png` as one file. The plan never has two files with one destination.

A conversation id is used as a folder name, so only an id of letters, digits, `-` and `_` makes a note a
conversation note. Two notes with one id are both parents of what they link.

## 4. The plan (dry run)

`enigma-night attachments VAULT --export EXPORT [--catalog FILE]… [--state-dir DIR]…`

Prints the inventory and what a sort would do, and changes nothing:

- counts per class, per parent source and per kind of destination, and the name of every file without a
  parent (the set that would go to `_no-live-conversation`);
- **rewrites**: in every note of the vault, every link (§2) that resolves to a file that moves gets a new
  target: the path from the note's folder to the destination, percent-encoded if the old target was, in `<`
  `>` if the old one was. Nothing else in the note changes, not even a line ending;
- **catalogs**: in each `--catalog` file (vault-relative; a JSON file that names vault files by path, such as
  a listing kept by an agent or a plugin's settings) every JSON string, a value or a key (AS-32), that is exactly the vault-relative path
  of a file that moves is replaced by its new path, and so is every such path that is one item of a
  comma-separated list in a string (Smart Connections keeps its `file_exclusions` that way). Where an object already
  has the new path as a key, the plan refuses (AS-33). A longer path is replaced before a shorter one that it begins
  with (AS-34). A catalog is
  planned under the name its folders list it by, read folder by folder from the vault's root: a part typed in
  another case is the entry of its folder that is the same file (the same device and inode), so on a volume
  that takes the two spellings for one file it is that one entry, alone or beside its listed spelling,
  whatever other names the file has elsewhere; a `.` part goes. (Windows gives no such identity: there a part
  stays as typed.) A catalog named twice is rewritten once. Two hard-linked names of a catalog are two entries and two files to rewrite, since a
  rewrite replaces one name;
- the link table: how many links resolve today and how many do not.

The plan is refused, with the reason, when a note links a moved file in a way the rewriter does not handle
(a wikilink `[[…]]` that names it by path, or a Markdown link that carries a title or a fragment), when a note
with such a link is not valid UTF-8, when a loose file is a Markdown note with a link that resolves (once moved,
its own links would point elsewhere and its rows in the link table would change), or when a catalog still names an old path after the rewrite (a path
written with `\u` escapes).

**Nothing left behind.** It is also refused, naming the files, when after the rewrites any text file of the
vault (`.md`, `.json`, `.canvas`, `.base`, `.txt`, `.yaml`, `.yml`, `.html`, `.htm`) outside `.obsidian` and
the export data files still holds `_source-export/{old place}` of a moved file, as written or
percent-encoded: a reference-style link, an HTML `src`, a bare path or a setting the sort would not rewrite.
Such a file is fixed first or passed as a catalog. `.obsidian` holds the app's own state, such as the
recently opened files, which Obsidian drops by itself.

State folders default to the one of 01 §4; `--state-dir` may be given several times when several agents keep
separate state for this vault.

## 5. The sort

`… --apply`. Steps:

1. The maintenance lock (03 §10) of every state folder is taken and held to the end, so no index run, sweep
   or organizer of any agent can start in between. Busy → nothing happens.
2. The plan of §4 is made and the link table recorded, with the SHA-256 of every file that will move.
3. **Journal first.** `attachment-sort/{run}/journal.json` in the first state folder records every move,
   every rewrite (the file's SHA-256 before and after, its modification time), every folder that will be
   created; `attachment-sort/{run}/before/…` holds a copy of every file that will be rewritten. `{run}` is
   the local time, `YYYYMMDD-HHMMSS`. Its status is `applying`.
4. Files are moved by rename, and never onto an existing file: a destination that exists stops the sort.
   The move itself refuses a destination (an exclusive rename on macOS, else a hard link then the old name's
   removal), so a file a sync client or an editor makes there after the check is never replaced. The same holds
   for the source: after the hard link the old name is removed only while it is still the linked file (same
   device and inode); a file put there in between is left, and the moved file is at its destination. (Windows
   gives no such identity: there the old name is removed unchecked.)
   Notes and catalogs are rewritten through a temporary file, synced to the disk, and a rename (the file is staged beside the
   original as `.enigma-sort-RUN-DIGEST`, RUN being the run's own id and DIGEST the first 16 hex digits of the
   SHA-256 of the original's name, so the staged name fits wherever the original's does; a stop between the
   staging and the rename leaves it. Nothing is taken away there on the name alone. A retry stages under the
   run's next free name (`-1`, `-2`, up to 16 names) and never writes through what stands at a taken one;
   once the file is in place it takes away what its earlier stops left, known as its own by the bytes: the
   bytes it staged, whole or cut short, and not an empty file. The undo of a stopped sort takes away the
   sort's rewrite, known by the hash in the journal. Any other file at such a name, an empty one and one that
   cannot be read stay, and so does a staged file cut short that the undo cannot know), and keep their permissions and
   their old modification time: a sort must not make sixty old chats look as if they changed today. A file
   that changed since the plan read it is not rewritten: the sort stops before anything moves. Each file is
   looked at once more right before its rename: one that changed after the first look is not replaced, and
   the sort is undone (§6) with that change kept. The undo looks the same way before it restores a file. A save that
   lands between that last look and the rename is still replaced: the look and the rename are two steps, and
   no call on all three systems makes them one.
5. Folders under SOURCE that the moves left empty are removed (recorded in the journal). Nothing else is
   ever removed.
6. **Note hashes.** In `manifest.json` (06 §2) of every state folder, the hash of each rewritten note is
   replaced by its new hash when it was the old one. The next index run then sees nothing to do: no note is
   read by a model again because its links moved.
7. **Check.** The link table is made again. It must be the old one with every moved file replaced by its
   destination, each moved file must have the SHA-256 recorded for it, and as many links as before must fail
   to resolve. If not, the run is undone (§6) and the command fails.
8. Journal status `applied`. The summary is printed.

A second sort of a sorted export plans nothing.

## 6. Undo

`… --undo` shows what would be put back; `… --undo --apply` does it, under the same locks. It takes the
newest run whose status is not `undone`, also one that stopped half way (`applying`), and for each entry looks
at what is there now:

- a moved file that is at its destination and not at its old place is moved back; one already back is left;
  one at both places as two names of the same file (device and inode: a move stopped between its hard link and
  the old name's removal) loses its new name; two different files there stop the undo, and nothing of theirs is
  touched (Windows gives no such identity, so there both names always stop it);
- a rewritten file whose bytes are still the ones the sort wrote gets its saved copy and its old
  modification time back: byte for byte what it was. One that was changed since keeps the change: only its
  links are pointed back, and the summary names it. Its new bytes are staged and it is looked at once more right before the rename, as in §5: a
  save made while the undo worked on it stays, and the undo stops there, before any file is moved back; run
  again, it takes that save as the change to keep. One with a link to point back that is not valid UTF-8 stops the
  undo in the same way (AS-30). One that is gone is left. One that cannot be read stops
  the undo before any file is moved back; once it can be read, the undo is run again and finishes;
- folders the sort created are removed when empty, folders it removed are made again;
- note hashes in each `manifest.json` are put back where they are still the ones the sort wrote.

The undo of a finished sort (`applied`) looks at every moved file before it puts anything back: two different
files at the places of one stop it there, with nothing changed and the status still `applied`. It then sets the
status to `applying`, so an undo that stops later leaves a run that refuses a new sort, as a sort that stopped
half way does, until the undo is run again.

Status `undone`. After an undo with no file changed in between, every file has the bytes, the place and the
modification time it had before the sort, and the folders are the same folders. (A folder's own modification
time is not put back.)

A run folder without a journal is a sort that stopped before anything moved; it is ignored.

## 7. Acceptance map

| Cases | Section |
|---|---|
| AS-01, AS-02 | §2 |
| AS-03…AS-05, AS-14…AS-16 | §3, §4 |
| AS-06…AS-09, AS-19 | §5 |
| AS-10…AS-13, AS-18, AS-20 | §6 |
