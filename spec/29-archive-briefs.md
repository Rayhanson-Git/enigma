# 29 — Release V5: the archive, the profile in onboard, repository briefs

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/archive.yaml` (AR cases),
`acceptance/briefs.yaml` (BF cases).

## 1. The archive

Nothing is ever deleted: an archived exchange stays in its note and in the passage store; it is only left out of
normal search, at read time.

- **The list** is `Claude/Archive.md`, one line per archived exchange: `- [ ] [[{path without .md}#{anchor}]]
  {YYYY-MM-DD}`. No word of the exchange is written there. A ticked line (`- [x]`) restores the exchange. The
  list is derived (18 §1 rule 2; passage rules version 3) and a caretaker note: never extracted, never embedded.
- **Ticks** are read from the list and from any conflict copy beside it (a file in `Claude/` whose name starts
  with `Archive` and ends `.md`): a tick in any copy restores. Regenerating keeps every existing line and tick:
  the list's text stays word for word, each line with its own date, and the new lines are appended to it in one
  atomic write (03 §5.2). A line or tick that stands only in a conflict copy keeps counting from there. A list
  file that exists but cannot be read refuses the run and nothing changes; so does one that is not, right before the
  write, what it was when the run read it (AR-13). A tick saved in the instant between that look and the write is lost
  and has
  to be set again. A search goes on without it, and since its
  exchanges then show again, the list counts in the search's notice as a note that could not be read (24 §2).
- **Who is listed** (`enigma-mcp archive VAULT [--apply]`): a chat exchange whose first-family value (27 §5) and
  second-family value (28 §3) are both 2 or lower, or that the owner approved in `archive-approved.txt` in the
  state folder (one `path#anchor` a line: the path without the Codex lane). Never: an exchange of a profile
  source (`Claude/Concepts/Harvey*`), an instruction or root guide (kind `instruction`), `Claude/Decisions.md`,
  or an exchange whose text names a well-connected entity (10 or more mentions in the graph cache). A list that
  would archive more than 10% of all chat exchanges is refused and nothing changes. Without `--apply` the
  command prints the new lines and changes nothing (the first list is shown before anything is hidden).
- **The filter.** An archived exchange's passage rows, key rows and media whose parent it is never score in the
  passage lane; the keyword and substring lanes and excerpts read the note without its archived exchanges. The
  note's own small-model vector still carries the whole note (it is keyed by the note's bytes); a note that is
  only archived exchanges is left out of search altogether. An exchange archived in a chat is archived in the
  chat's transcript note under the same anchor (36 §2.4).
- **`scope=archive`** finds archived exchanges on purpose, by their words, within the folder, the tags and the days asked
  for as any search (AR-14): each hit is the note, the anchor and an
  excerpt, with `archived: true`. A listed note that is there but cannot be read, or is not downloaded, is left
  out and counts in the search's notice (24 §2, GD-13); a line whose note is gone is passed over. The
  count covers every listed note, also outside the folder asked for.
- Entity lookup, related notes and context bundles count mentions per note, not per exchange: an archived
  exchange's mentions still count there until a re-read (27 §6) records which exchange a mention came from.

## 2. The profile in onboard

With the switch `onboard_personal` on, a published profile, and a server whose own environment has no
`ENIGMA_CHILD` and no `OPENCLAW*` variable and whose `ENIGMA_AGENT_NAME` is in the switch `onboard_agents`
(default empty), `onboard` adds `personal_profile`. This is Desktop chat's only channel. Anything else: no field.

## 3. Repository briefs

With the switch `repo_briefs` on, for each repository in the switch `repos` (absolute paths) the night
(`enigma-night stages`) writes `briefs/{name}-{key}.md` in the state folder, at most 1,200 characters, with no
model call: name, path, branch, last commit subject, the README's opening lines and the top-level names. `{key}`
is the first 8 hex digits of the SHA-256 of the listed path, so two repositories with the same folder name (or
names that differ only by case) keep separate briefs; the first-touch stamp uses the same key. The stage's line is
`briefs: N written`. A brief that cannot be written is not counted and gets a line of its own after it,
`briefs: not written: {file}: {reason}`; the other briefs are still written.

- **First touch.** The hook `enigma-mcp hook first-touch` (a tool hook, after a read or edit) reads the payload's
  `tool_input.file_path` (or `path`). A path in no listed repository → no output, before anything else is read.
  Otherwise, once per session id and repository, it prints (the session's marker `briefs/seen/{session}-{key}` is
  created first, exclusively; when it cannot be created, or another touch created it first, nothing is printed; a
  session id that is empty or holds `/`, `\` or `:` gets no brief, because it could name a file outside
  `briefs/seen/` (BF-07))
  `{"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": "Enigma brief: …"}}`. The JSON shape
  is round 7's reading of the harness docs and is **unverified** until the cutover canary; installing the hook
  entry is a harness change and waits for the release.
- **Session start** inside a listed repository adds the brief after the profile (23 §3).
