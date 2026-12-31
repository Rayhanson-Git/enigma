# 31 — Release V7: slow brain layers

Author: Harvey Rayhanson (Rayhanson-Git). A section is normative once it says so and names its acceptance file.
No tool is added, renamed or removed. Every part is off until `switches.json` (22 §1) turns it on. Nothing here
writes into a note: facts, counts, queues and the profile's reference live in Enigma's state folder, which the
nightly snapshot keeps (17 §3).

## 1. Gates and pass bars

**Normative.** Written before anything below was measured. Measured numbers live in the results files of the
data folder, never in this spec.

- **The knowledge-update and multi-hop sets** (at least 40 and about 30 questions) are drafted from changed facts
  in his chats and sessions and checked by the owner in one sitting. They are not drafted in this release: the
  ledger has nothing real to answer them with until the keys stage (27 §5) has run on his notes, which waits for
  his yes to the cloud calls.
- **Bar 1 (exit test 1).** Plan v7.1 states no pass rate. The default proposed here, for the owner to confirm
  before it is measured: on at least **75%** of the knowledge-update questions the newer fact comes first among
  the facts of the hits. The number is borrowed from an older round's trigger for building claims (25% or
  more of a knowledge-update slice still failing); v7.1 itself sets none. The `replaced` flag is the supersession job's (§3); without it, exit test 1 cannot
  pass, and it is reported as such.
- **Bar 2.** The ledger and the self-test make no cloud call: a recording stand-in on `PATH` sees none.
- **Bar 3.** No note's bytes change because of any V7 stage, on a clone of the vault copy.
- **Bar 4.** V5's archive test passes again with facts and keys included: on a clone, claim rows seeded on
  archived exchanges surface under no router mode, no scope and in no hit's `facts`.
- **Bar 5.** On a 30-night replay with a stand-in model, the edited profile states at least 16 of 20 facts
  (string match) and is never more than 20% shorter than the pinned reference (§5).

## 2. The fact ledger

**Normative.** Acceptance: `acceptance/slow_brain.yaml` (SB cases). Code: `src/facts.rs`. Switch: `facts`.

- **Source.** The `claim` rows of the keys table (27 §5), written by the keys stage as `YYYY-MM-DD: {claim}`. The
  ledger replays them with no model call. A claim that `redact` (24) would change, or that is empty after its
  date, never becomes a fact.
- **A fact** is the claim's text without its leading date. Two claims are the **same fact** when their texts are
  equal after casefolding, dropping punctuation and collapsing spaces. Each fact keeps its **sources**: one per
  exchange that states it (`path`, `anchor`), each with the exchange's date (the passage row's date, 18 §2), the
  claim's own stated date when it parses as a date, and the night it was first seen. The fact's **evidence** is
  the number of its sources. Restating a fact in another exchange adds a source; it never adds a fact.
- **Dates.** A source keeps its exchange's full date and time. A fact is ordered by its newest source: by that
  date and time, then by turn number. A source without an exchange date is undated; a fact whose sources are
  all undated sorts last and can neither replace nor be replaced (§3). Hits show the date's first 10 characters.
- **Where.** `facts/ledger.json` in the state folder, written whole each night (temporary file synced to disk,
  mode 600, rename). A ledger that exists but cannot be read or parsed stops the stage and is left untouched.
- **Edits.** The keys stage records, as key row `passage`, the SHA-256 of the exchange's text it keyed (the whole
  exchange, 27 §5; never embedded, never scored), and the ledger compares it with the same text. With `facts` on, it keys again an exchange whose text no longer matches. The ledger
  does not count a claim whose exchange's text has changed since it was keyed: until the exchange is keyed
  again its source is `removed`, so text the owner edited out is never shown.
- **History is never lost to a bad night.** A source stays in the ledger when tonight cannot see its claim. It is
  marked `removed` only when its note and exchange are still in the passage store, that exchange has key rows,
  and none of them states the fact any more, or its text changed since it was keyed. A source whose exchange is
  no longer in the passage store (its turn deleted, its note moved) is `gone`: kept, not shown, shown again if
  it comes back. A store rebuilt without keys, a note that cannot be read, or an exchange that is archived
  changes nothing in the ledger.
- **Read time.** Archived exchanges (29 §1) and `removed` sources are left out; a fact with no source left is
  not shown. With the switch on, a search hit whose note holds facts gets `facts`: at most 3, first the facts
  stated in the exchanges the hit points at (its anchors, in their order), then the note's other facts newest
  first, each `{fact, date, source, evidence}` (`source` is `path#anchor` of its newest shown source; `date` is
  that source's exchange date). The hit's text, excerpt and anchors are unchanged: facts never replace what was
  said. A server reads and parses the ledger again only when its file changed (its modified time, size and,
  where the system has them, change time, device and inode), and works out the facts of the hits' notes only.
  Only a ledger that was read and parsed is remembered: when the read or the parse fails, that search shows no
  facts and the next search reads the file again, changed or not.

## 3. Supersession and the `replaced` flag

**Decision, not built.** The plan builds the labelling job (contradicting, refining, repeating) only if the
knowledge-update questions still fail after the ledger. That cannot be measured until real claims and a checked
slice exist, and the job itself needs cloud calls. A wrong `replaced` on a true fact is worse than no flag, so no
rule of similarity sets it: `replaced` waits for the labelling job.

## 4. Restatements and the archive

**Normative.** Acceptance: `acceptance/slow_brain.yaml`. Code: `src/archive.rs`. Switch: `facts`.

With the switch on, an exchange that states a fact with evidence 2 or more (stated again in another exchange) is
never listed by the archive (29 §1). The count only protects; it never lists an exchange. A ledger that is there and
cannot be read says nothing about what to protect, so the archive refuses: `refused: facts/ledger.json cannot be read; nothing changed`.

## 5. The profile's focus by small checked edits

**Normative.** Acceptance: `acceptance/slow_brain.yaml`. Code: `src/focus.rs`. Switch: `focus_edits`.

With `focus_edits` on, the nightly focus call (28 §1, same sources, same seal and allowance) returns edits instead
of a whole section: `{"edits": [{"op": "add" | "remove" | "replace", "old"?, "new"?, "source"}]}`.

- **Checked.** An edit applies only when: its op is one of the three; `old` (remove, replace) is a line of the
  current focus (compared without surrounding spaces and a leading `- ` or `* `); `new` (add, replace) is one
  line of at most 240 characters without a leading `- ` or `* `, which is taken off (SB-34) (every line break of 00 §3.2 ends a line, so a text that holds one is no line); `source` is an
  approved note (28 §2: exists, not `Claude/Inbox/`, not derived). At most 3 edits a night. The focus is held
  to 5 non-empty lines and 1,200 characters: an edit is refused when it would leave the focus over one of the
  two and larger by that count than it was, so an add to a full focus is refused and a focus the owner published
  over a limit can still shrink. An added or replacing line is written `- {new}`; every untouched line, the blank
  lines of the section and every other section stay byte-identical. The focus is the lines from its heading
  to the next `## ` heading; when the section is empty and that heading stands on the very next line, the
  focus has no line, and neither that heading nor a line under it can be an edit's `old`. When the focus's own
  heading is the profile's last line and has no line break, an added line still starts on a line of its own.
- **Pinned reference.** `profile/reference.md` holds the profile as the owner last published it (`enigma-mcp
  profile publish` writes it while `focus_edits` is on; the first edit night pins the published profile when
  there is none; a publish while `focus_edits` is off removes the reference, so it never goes stale). A night
  that changes the profile and would leave it more than 20% shorter than the reference is refused as a whole,
  so small nightly shrinks cannot compound; a night that changes nothing is never refused. The proposals applied
  the same night (28 §2) are held, pending, when they would cross the same line. A reference that exists but
  cannot be read is not a missing one: it is left as it is, the focus stops before its call and due proposals
  wait, each with a line naming the file (SB-35).
- Each applied night keeps the previous build in `profile/history/` (28 §1) and appends one line per edit to
  `profile/notices.log`.

## 6. Similar notes on write

**Normative.** Acceptance: `acceptance/slow_brain.yaml`. Code: `src/server.rs`. Switch: `similar_on_write`.

With the switch on, `capture`, `log_session` and `upsert_concept` write first, exactly as today, then search the
written content (04 §7, no `scope`) and append to their reply one line `Similar notes: {path}; {path}; {path}`
naming at most 3 other notes. A search that fails or finds nothing adds nothing: the write's reply and its result
never depend on it. With the switch off the reply is byte-identical to today's.

## 7. Nightly self-test

**Normative.** Acceptance: `acceptance/slow_brain.yaml`. Code: `src/selftest.rs`, `src/keys.rs`. Switch:
`self_test`.

Inside `enigma-night stages` and its one deadline, after the keys are embedded: at most **20** probes a night
and at most **5** per note, from chat exchanges of notes whose passages changed since the last self-test (by
note hash). Its model server works until the stages' stop or, when that has passed (a stage ran up to it), until
the same end as the new keys' vectors: at most 2 minutes taken from the EG2 slice (27 §6), never past the
deadline. A note keeps its place: the next night goes on from its next unprobed exchange, and the note counts
as tested once its last exchange is probed. An error from the model server stops the night's probes; what was
found so far is still written. A probe is the
exchange's first key `question` when it has one, else the first 12 words the user said there. It is searched
through the passage rows (22 §2 steps 1-3, the night's model server) and, with `search_keys` on, the key rows
beside them, each scoring for its note: the self-test asks whether the store's rows find the note, not where a
search's fusion places it (27 §5). The probe passes when its own note is among
the first 10. A failed probe's exchange is queued in `selftest/queue.json` (`path#anchor`, date), at most once.
Probes come only from the store, never from a question set, and are never written into the vault. With the
switch on, the keys stage takes queued exchanges first and writes them new keys even when they have some; each
leaves the queue once keyed. A pack (27 §6) never holds two exchanges with the same anchor, so a reply item is
matched to exactly one exchange.

## 8. The association lane

**Decision, not built.** It is built only if the multi-hop questions show misses the other lanes cannot fix; that
slice does not exist yet. `context_bundle` already follows the graph a few hops.
