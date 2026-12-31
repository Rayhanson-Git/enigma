# Changelog

## 2.1.3

A clean-up: small fixes, shorter waits and less code. Search finds the same results in the same order. Nothing you have
written changes, and no setting changes. Restart running servers after the update.

- **Faster: a search after a pause.** The shared model server keeps its model loaded for 5 minutes after the last search.
  It was 30 seconds, and the next search then waited while the model loaded again. The model uses about 680 MB while it is
  loaded, and the reranker about 340 MB more if you turned it on. To go back, set `ENIGMA_EG2_IDLE_SECONDS=30`.
- **Faster: the first search of a session** reads only the notes that can take a place in the results. Before, it read
  nearly the whole vault a second time.
- **Faster: `related_notes` and `context_bundle`** on a large graph.
- **Fixed: the night's own steps skip a note they cannot read**, such as one iCloud has not downloaded, as the day's tools
  do. Before, one such note could cost the graph cache.
- **Fixed: Obsidian's plugin list is replaced whole**, so a stop in the middle leaves the old one.
- **Fixed: three private files in the state folder** can be read by you alone from their first byte. Before, that came a
  moment later.
- **Fixed: a wrong option of `enigma-mcp search`** gives an error line that names the command.
- **Removed:** seven measuring programs for finished releases. They were never part of the installed programs.

## 2.1.2

One new part, off until you turn it on, and fixes. Nothing you have written changes, and no setting changes. Restart
running servers after the update.

- **New, and off until you turn it on: a reranker.** A small model on your machine reads the first eight results of a
  search with your question and puts them in order. It adds no result and drops none, and the order it finds counts for
  half. I tested it once, on 160 of my own questions that I had not used before. 135 of them had something useful in the
  first ten results: the first five got better for 49 and worse for 1. It adds about 0.17 seconds to a search on a Mac mini
  and uses about 390 MB of memory while it is loaded. The README says
  [what it needs](README.md#what-some-parts-need).
- **Fixed: the night.**
  - When the night could not write its lock file, for example on a full disk, a second night could start beside it. Such a
    night is skipped now, and its last line says why.
  - A state folder that cannot be made is named, with the reason. The night's log no longer lands in the folder you
    started it from.
  - The step that writes down voice clips stops in time to save its notes. Before, it could run past its end and be
    cut off.
  - An empty `ENIGMA_EXTRACTOR` counts as not set.
  - `enigma-night stop` says when it left a model server running because it could not check it.
  - On Linux, `schedule install --job index` and `--job librarian` are refused with a line that names the job to use.
    They need launchd, which only macOS has.
- **Fixed: snapshots and going back.**
  - Two snapshots at the same moment no longer delete each other's unfinished folder.
  - `--keep 0` is refused when you schedule the night. Before, it was accepted and then every night failed.
  - A linked settings file that leads into a folder for credentials is not copied.
  - `restore` refuses to set a whole folder aside for one settings file.
  - Before `restore` puts back older answers about pictures, it warns that a no you gave since then no longer holds.
  - The snapshot script refuses what the program refuses: a snapshot folder inside the vault, and a note behind a linked
    folder. It puts a linked settings file back where the link leads.
  - The rollback script gives its warning about transcripts before it changes anything, also when the vault has moved.
- **Fixed: damaged files.**
  - Four files of the state folder were taken for empty when they were damaged: the index's list of notes, the links to
    code, the proposals for your profile and the text your profile is measured against. Enigma stops at such a file now
    and names it. A damaged list of notes could send every note to your agent again.
  - The Librarian's report names entity notes whose properties cannot be read. They get no alias and no merge until you
    repair them. A note whose properties are just `{}` is fine.
  - A search with `scope=archive` says how many listed notes it could not read.
- **Fixed: smaller things.**
  - `enigma-mcp switch` names a misspelled setting in `switches.json`.
  - The `switch` lines that `fetch` and `mode` print name your vault, so you can paste them as they are.
  - `read_note` says so when you ask for a place in a note that has none.
  - A picture found in a chat no longer points to an archived exchange with the same number.
  - A suggestion of the organizer stays when only the limit on moves held it back, and a box you tick while the
    organizer runs counts.
  - Two agent checks at the same time both keep their result.
  - A sheet column named `No` or `Yes` can be changed when its name stands without quotes.
  - `hook-sync` ends with 2, as documented, when it may not read `settings.json`.
  - On Windows, saving a state file is tried again when another program holds the file for a moment.

## 2.1.1

Fixes only. Nothing you have written changes, no setting changes, and there is no new part. Restart running servers after
the update.

- **Fixed: data that could be lost or kept from you.**
  - The nightly repair took an entity note it could not read, or one that iCloud had not downloaded, for a deleted one. It
    then removed the relations that point to it and retired the short notes that redirect to it. It leaves both alone now.
  - Two agents that updated the same sheet row at the same moment could each write their own copy, and the first change was
    gone. The second one waits now. Two `enigma-mcp switch` commands at once no longer lose a setting the same way.
  - The attachment sort moved the file behind a link that lay loose in an export, and left the link pointing at nothing. It
    refuses such an export now and names the link.
  - `provision` wrote over a `community-plugins.json` that is valid JSON but no list. It stops and says so.
- **Fixed: what is sent or shown.**
  - The full re-read (off unless you start it) also sent notes in the ignored `copilot` folder and notes that iCloud had not
    downloaded. The search keys had the same gap. Both skip them now.
  - A profile you withdrew while the night was writing it could come back as published. The withdrawal waits its turn now,
    and it stands.
  - `Claude/Tasks.md` and `Claude/Decisions.md` are read for the current focus only when they are ordinary files in their
    place, never through a link.
  - A link in a sheet's folder that leads to a file somewhere else is no longer read as a row.
- **Fixed: search.**
  - A folder typed in other letters (`claude/sessions`) found notes by their words only, and showed archived exchanges. It
    is the same folder now.
  - `scope=archive` ignored the folder, the tags and the dates you gave it.
  - In Lite, one note that could not be read turned meaning search off for a whole filtered search.
- **Fixed: moves, merges and the graph.**
  - An undo of a move now turns the links back in notes that were moved themselves since then, and an undo that was cut off
    by a power loss can be asked for again.
  - After an undo, and after a re-read that added something, the graph is rebuilt, so `related_notes` knows the change at once.
  - A merge could pick a note that carries the name only as an alias in place of the note with that name, and then nothing
    was merged. `merged_entities` counts only merges that were made.
- **Fixed: smaller things.**
  - A date that does not exist (`2026-02-30`) in a sheet row is written in quotes, so the row can still be read. A column
    whose name you wrote with an escaped letter in quotes is changed in its place.
  - Notes that wait for an agent no longer hold back the notes behind them in the index queue.
  - A usage limit of an agent without the seal is seen as one, and the run stops instead of trying each note.
  - A catalog that names files only in its JSON keys is rewritten with the sort.
  - A chat renamed in its letters only (`Trip` to `trip`) keeps the pictures in its transcript.
  - A WAV recording whose header was never finished is handed to the converter, not kept as "no sound".
  - `mcp-sync --vault .` registers the full path. Before, each session looked for the vault in its own folder.
  - A line for the profile that came with its own list mark no longer gets a second one.
  - A state folder that `enigma-night` is the first to make is open to you alone.
  - The first-run commands that `schedule` prints now work for a vault whose path has a space.

## 2.1.0

**If you upgrade.** Nothing you have written changes, and the settings recorded in `switches.json` keep their values.
Restart running servers after the update. Read these before you start:

- Under Full two new parts are on: time search and spelled-out words. Lite gets no new engine part. Everything that
  would send a picture, a clip or more of your text to an agent is off until you switch it on.
- `search_keys`, if you had recorded it as `on`, now ranks keys in a lane of their own (below).
- Notes that already lie under `Claude/Transcripts/` are treated differently, in Lite too. One whose name ends in
  ` (transcript).md` is shown as its conversation, or not at all. Any other note there is still found by its words, but
  the night never sends it to an agent, and under Full it is not embedded. Move such notes first if you want them
  treated as before.
- If you use Hermes and `reach.json` lacks its `hermes` entry or `cron_dir`, the next `enigma-mcp reach check --apply`
  takes a personal block marked `quiet_hermes` out of Hermes. Add the missing line and run it again: the block comes
  back when Hermes has no messaging platform and no scheduled job.
- `gate/cleared.txt` is no longer read. A picture named there is released by nothing until you say yes to it at the
  look.
- An installed Librarian job keeps its old text until you install it again with `--force`. A new one passes
  `--max-moves 0`, so it moves no note; an older one has no limit.
- The command that Enigma prints for a vault's first tidy-up now ends in `--max-moves 0` too, so it moves no note.
  Without that, a first run by hand in Lite moves every note it is sure belongs in another folder, notes you have
  already filed included. The README's Lite steps now schedule the whole night, not the Librarian alone.
- If you run the night from your own copy of `dev/night/`, copy the new scripts over it. Or remove your old scheduler
  entry and use `enigma-mcp schedule install --job night VAULT`.
- If you ever go back to an older version, move `Claude/Transcripts/` out of the vault first. An older program takes
  the notes there for ordinary ones and sends them to your agent. `dev/cutover/rollback.sh` reminds you. Close your
  agents before you run it. It now refuses while a night runs, and says where the replaced files are. It keeps a no to
  cloud calls (`extractor_lane none`) and sets `daily_calls` to 0 with it, because the 2.0 versions do not ask the lane
  everywhere. Before, it put the earlier lane back without a word. A 1.x version reads no settings file, so there your
  no does not hold; the script warns you.
- If your vault's path is a link, snapshots taken by the old `dev/night/snapshot.sh` hold no notes. Take a new one with
  `enigma-night snapshot take VAULT`.

What is new, and what was wrong:

- **Fixed: data that could be lost.** These faults were in 2.0.3 too.
  - `sheet_upsert` dropped a property you had added to a row yourself when it stood right under a changed column and its
    name held a space, began with a digit or was not plain English letters (`Date Applied`). Any name is kept now, and
    so are the comments and empty lines above it.
  - A note whose frontmatter does not parse, for example after a slip in an edit by hand, was treated as one with no
    properties. When the night then found a new alias for an entity note like that, it wrote the frontmatter anew and
    everything in it was lost; retiring or merging such a note did the same. These notes are left as they are now, until
    the frontmatter is repaired. Mentions and relations are still added below it.
  - `sheet_upsert` could take lines out of a row like that, and could make a row unreadable whose frontmatter stands in
    braces or is indented. It changes nothing there now and names the row. Of a property that stands twice it changes the
    last one, which is the one that counts.
  - An alias that ends in a dash after a space (`O -`) made an entity note's frontmatter unreadable at the next new alias.
  - Merging into an entity note without frontmatter lost the aliases of the note that was merged. Such a merge is left out.
  - The repair of relations dropped bytes that are not valid UTF-8 from a note it wrote back. It leaves such a note alone.
    The undo of an attachment sort did the same to a note saved since the sort; it stops there now and names the note.
  - A line you ticked in `Claude/Archive.md` while `enigma-mcp archive --apply` was reading the vault was written over. The
    run stops now, and can be run again.
  - A second `enigma-mcp shed --undo --apply` of the same copy wrote over what the first had set aside. Each keeps its own.
  - A line added to a file whose last line had no line break was joined to that line. Tasks, captures, the session
    index and the organizer's log now start on a line of their own.
  - The mover reads each note again right before it rewrites its links, so a save made during a move stays. A move that
    fails at its last step is taken back, and so is an undo that fails.
  - `write_note` refuses to overwrite `Claude/Decisions.md`, which is only ever added to. It also refuses a new name
    with a colon: on Windows the text went into a hidden stream of another file.
  - `hook-sync`, the delivery check and the mover keep a file's permissions and write through a link. Before, they could
    make the file readable to others or replace the link. `hook-sync` refuses a settings file that is not UTF-8.
  - `dev/night/snapshot.sh` saved only the link when the vault, the state folder or a settings file was one, and ended
    with exit code 0. It now saves what the link leads to, and skips a link to a credential file.
  - A lost end marker in an agent's instruction file no longer lets the delivery check take your own lines out with the
    old block. A line of the move journal that was cut short no longer blocks `undo_move` for every other move.
  - State files are on the disk before they replace the old ones, so a power loss leaves no empty file that stops every
    later night. `provision` writes a plugin's manifest last, so the next run repairs an install that was cut short.
- **Fixed: what could reach an agent or the graph.**
  - A `switches.json` that could not be read was replaced by its last good copy, lane included. If you had just written
    `extractor_lane` as `none` by hand and slipped a comma, notes went out anyway. Now nothing is sent by itself until you
    set the lane again, also after the night has put the copy back. The night's alert says so.
  - Up to 2.0.3 the redaction of text sent to Codex let four shapes of secret through: a password in a link, a value
    under a `pw` or `_pass` label, an `Authorization` value and a cookie. All four are taken out now. Text sent to
    Claude is not redacted. Section 1 of `spec/27-powerhouse.md` lists what it still lets through, for example a label
    in bold (`**Password:** …`).
  - Each text of a model's reply is put on one line, without its heading marks, before it goes into a graph note. A line
    break in a reply could write mentions and relations nobody had read.
  - An inline picture whose data starts on the line after the comma is kept out of a cloud call as well.
  - The profile's focus reads session notes only by where they really are, so a link to an inbox note is left out. A
    change the model proposes to your profile is kept only when its source is really outside `Claude/Inbox/`.
  - The delivery check counts Hermes as busy when `reach.json` is incomplete. A personal block that cannot be taken out
    is reported, and the second time `reach check --apply` fails on it the alert is raised. A variable in
    `personal_deny` counts as set when it is empty.
  - `profile publish` says which agent reads the profile each night. It always said Claude.
- **Fixed: failures that said nothing.**
  - A usage limit met by the focus or the keys stage rests that agent: Claude until the next day, Codex until
    Monday. Each later step used to spend one more call.
  - An `Archive.md` that cannot be read is counted in the search's notice as a note that could not be read, since its
    exchanges then show again. A fact ledger that cannot be read stops the `archive` command, because nothing then says
    which exchanges to protect.
- **Search.**
  - *Time search* (`time_search`, on under Full). A question that names a time in English (`last week`, `in March`,
    `three days ago`) also ranks what is dated in that time. No result is removed for its date. On 66 questions that
    name a time, the right note came first 52 times instead of 30, and was in the top ten all 66 times instead of 63.
    Two found their note lower. `spec/39-time-search.md` lists the phrases.
  - *Search keys* (`search_keys`, off) rank a conversation by short sentences and questions written about it. In 2.0 a
    key could push better results out of the first ten; keys now rank in a lane of their own. It is a trade. On 1,130
    test questions with every conversation keyed, 55 more had the right result first. On 147 questions I had really
    asked, where the right result is a saved note, 22 found it lower and none higher. Writing the keys (`keys_stage`)
    is off as well, because it sends chat exchanges to your agent.
  - The `scope` of `search_brain` takes one kind or several joined by commas: chats, notes, sessions, entities,
    documents, pictures, clips, videos.
  - A search with no hits still shows its notices.
- **Voice clips as text** (`transcripts`, off). A speech model on your machine writes what was said in a conversation's
  clips into a note under `Claude/Transcripts/`, and search finds the clip as its conversation. Nothing is sent.
  `enigma-mcp fetch speech` gets the model (1.6 GB). A names file tells the model which names to expect, and a word
  spelled out letter by letter is written as one word (`spelled_words`, on under Full). With my clips written out, the
  right result came first for 758 of the 1,130 questions instead of 741. Two or three seconds of music can come out as
  a word nobody said. A note in which nothing was said changes no search result.
- **How a clip sounds** (`media_files`, off). With the setting on, a search for clips gives your agent the whole path of
  each one it finds, so you can ask about its tone. The agent has to be one whose model takes sound, and opening the
  clip sends it to the company behind that model. An agent that cannot hear is told to say so and not to guess from the
  words. No agent has been tried with this yet.
- **Pictures are checked before anything could be sent.** With `captions` and `ocr` on, the night starts the text reader
  on this machine for every picture it has embedded and keeps a verdict for each in `gate/`. Nothing is sent.
  - A picture in which the check found something is held for good. One that could not be read well enough is checked
    again when the reader or the rules change.
  - The night puts the pictures the check let pass on a page, 24 at a time. `enigma-night look VAULT` says where the
    page is, and with the page's code it asks for your answers. Only your yes there releases a picture, by the hash of
    its bytes, and it counts from the next night on. With `media_files` on, a search for pictures then gives a connected
    agent the picture's whole path. An agent that opens it sends it to the company behind its model.
  - The check does not catch everything. Of 46 made-up private screens in other languages it held 21, and it lets text
    it cannot judge through: `spec/27-powerhouse.md`, section 7.1.
  - `picture_notes` (off) writes the words of every picture the check let pass into the conversation's note, without
    your look, and links every picture there by its path. It missed the bar I set for it, so it stays off.
- **The night is a program.** `enigma-night run` does the whole night on macOS, Linux and Windows: snapshot, Librarian,
  stages, embedding and, when switched on, the clips. `enigma-night morning` checks that it finished.
  `enigma-mcp schedule install --job night VAULT` puts both into launchd, systemd or Task Scheduler.
  `enigma-night snapshot` takes, lists, pins and restores snapshots. `restore` first says which files differ. It changes
  nothing without `--apply`, and it keeps the present file beside the snapshots. The scripts still work.
- **The first run.** An agent sets Enigma up by asking up to twelve questions, one at a time (`AGENTS.md`). A no stays
  off. `enigma-mcp fetch` downloads the model files over HTTPS and keeps a file only when its size and SHA-256 match
  the built-in list. `extractor_lane none` records that no note may be sent. `enigma-mcp search --vault VAULT "words"`
  runs one search from the command line.
- **An agent is tested before the night uses it** (`agent_check`, off). `enigma-mcp agent-check` makes one sealed call
  with a planted file and a planted instruction. An agent that reads the file, follows the instruction or uses a tool
  is not used. Claude passed. Codex CLI 0.173.0 fails, because it still offers tools.
- **Two new tools,** 27 in all: `finish_task` ticks one open task, and `add_decision` adds one dated line to the
  decision log.
- **Extraction** is told to keep lasting things. Programs have a type of their own, `tool`, with their notes in
  `Claude/Graph/Tools/`, and a thing of an unknown type is left out instead of being filed as a topic. On notes it had
  not seen, it filed one thing under a wrong type, where my bar was none. I kept it.
- **Under the hood.** Dates use `jiff`, and `chrono` is gone. A lock is given up by an explicit unlock. Two servers take
  turns on the tasks file. The model server's lock records when it was started, so another program with its number is
  never stopped.
- **Tried and left out.** Three local rerankers and a search lane over the graph. Two of the rerankers helped on my own
  questions, but the three took between half a second and 13 seconds a search on the processor. A faster one is the next
  piece of work.
- README: rebuilt. It opens with one question answered from a small vault, has a short start and one section on what can
  leave your machine, and folds the long tables. The illustrations are redrawn and readable on a phone. What was tested
  on which system is in `docs/platforms.md`.

## 2.0.3

One build now has two modes, Full and Lite, and Full is the default. This is the first 2.x version published as a
release: 2.0.0 to 2.0.2 were never released, so an install of the 1.3.1 release gets everything in the four
sections below at once. **If you upgrade:** a 1.3.1 or 2.0.2 install with no settings file (1.3.1 never had one)
becomes Full. It then searches by words only until a model is set up, and sends no note to the
cloud until you record a lane. To keep the small model and the earlier engine, run
`enigma-mcp mode --vault VAULT lite` once. An install that already has a settings file keeps the values recorded
in it. The seven on/off settings that the mode now sets are still read from that file until you set the mode.
Until a model is set, a Full install's first night ends with exit code 6 (needs attention), because the embedding
step has no model; `EMBED_NIGHT=off` in the night's settings, or `mode lite`, avoids that.

- **Full and Lite.** Full runs the 2.0 engine: passage search, meaning from the passage store, the router, the
  night's embedding and stages, sealed cloud calls and the new housekeeping. Lite runs the engine of a 2.0.2
  install with no settings file: words and the small model `bge-micro-v2`, and a night of the snapshot and the
  Librarian. Three rails are on in both modes: the read guards, the drawers that keep instruction files and
  generated notes out of the scan and the cloud, and the search cache. Switching modes deletes nothing. The
  passage store stays on disk while Lite runs, and both modes share one graph.
- **Settings.** `switches.json` has a new key, `mode`, with the values `full` (the default, also with no file or a
  damaged one without a good copy) and `lite`. The mode picks the default of each setting, and a value written in
  the file still wins. `enigma-mcp switch` refuses the seven settings the mode sets: `search_lane`, `note_lane`,
  `router`, `seal`, `guards`, `drawers` and `search_cache`. Setting `mode` removes them from the file. In Full,
  `query_server`, `documents`, `facts`, `self_test`, `profile_refresh` and `focus_edits` are on, the organizer and
  merge settings start at `propose`, and the eleven measured organizer and merge settings have built-in values
  (`unset` returns one to its built-in value). The daily limit `daily_calls` is 60 unless you set another. Full
  has no built-in cloud lane: with no `extractor_lane` recorded, nothing is sent and notes wait. Two new settings,
  `eg2_mmproj` and `eg2_mmproj_sha256`, name the model's media file and its pin.
- **The `mode` command.** `enigma-mcp mode [--vault V]` prints `full` or `lite`. `enigma-mcp mode [--vault V]
  full|lite` sets the mode, removes the seven settings from the file and prints what changed and what to do
  next. While no lane is recorded, Lite's output warns that waiting notes go out unsealed, and Full's last line
  gives the daily limit in effect. Running servers pick up the change on their next call. The CLI now has 22
  commands.
- **The night.** In Lite, `enigma-night embed` and `enigma-night stages` print `lite: nothing to do` and exit 0.
  Both read the model settings from the settings file; an environment variable is used only where the file sets
  nothing. Without the media file the embedding embeds the text and reports pictures, audio and video as
  waiting. `librarian-nightly.sh` now runs the stages and the embedding by default (`STAGES_NIGHT=off` and
  `EMBED_NIGHT=off` leave them out), and `night.conf` no longer needs a state folder line: the folder is derived
  from the vault as the servers derive it. Without that line, a vault the script cannot resolve ends the night
  with exit code 2 before anything runs. With no `enigma-night` beside `ENIGMA_BIN`, and no `ENIGMA_NIGHT_BIN`,
  every night ends with exit code 6. `enigma-mcp schedule install --job librarian` now warns that its job runs the Librarian
  only, without the night's embedding and stages.
- **Windows on Full.** Enigma starts, checks and stops the model server on Windows too. It starts the server in
  its own process group with no window, checks it by its command line, which it reads once per process, and ends
  it with its whole process tree. A server whose command line cannot be read is never queried, and no second
  server is started beside it. The sealed cloud command gets a Windows environment: it keeps `SystemRoot`,
  `TEMP`, `USERPROFILE`, `APPDATA` and the other names Windows programs need, and its `PATH` is the program's
  folder, `System32` and the Windows folder. Set `claude_bin` to the native `claude.exe`: the npm `claude.cmd`
  needs `node`, which that `PATH` leaves out, so it is expected to fail. The night on Windows is
  `dev/night/night-windows.cmd`, for Task Scheduler. It runs `switch --restore`, the Librarian, the stages, the
  embedding and `stop`, logs to `nightly.log`, and exits with the code of the first step that failed. It has no
  snapshot, night lock, attention code or `ALERT_CMD`, so back up the vault some other way. `enigma-mcp schedule`
  on Windows now names that script. The tests of the model server, the query server, the passage lane, the night
  embedding and meaning search through the server now run on Windows too, with a stand-in server; a few that
  need POSIX signals, file modes or shell stubs stay POSIX only. These tests pass in CI on Windows, and a second
  Windows job (`windows-proof.yml`) runs the release programs end to end with the real llama.cpp server and model,
  the night script by hand and through the README's `schtasks` command, and the sealed call with a stand-in
  `claude.exe`. 39 of its 41 checks pass. Two do not run there: another account's or an elevated process
  reading as ended, and an agent harness that ends its job object along with the shared server, because that
  machine has one administrator account and no such harness. I ran the same checks once on a Windows 11 Pro
  laptop, from an elevated session and from a desktop session that is not elevated: they passed in both, with
  the elevated-process check run for real, and the sealed call worked with a real, signed-in `claude.exe`. Not
  tried: a standard account that is not in the Administrators group, and a process of another account. The setup
  commands (`install-conventions`, `provision`, `mcp-sync`, `skill-sync`) were not run on that laptop either, and
  Obsidian was not installed on it; on Windows the test suite covers them with stand-ins. This
  work found two faults, both fixed. A model server started by a search held the MCP server's output open after
  it exited. And the night's stages step could not save its fact ledger: it synced the new file through a handle
  opened for reading, which Windows refuses, so each night printed `Access is denied` for `facts/ledger.json`,
  wrote no ledger, and still ended with 0.
- **Changed behaviour.**
  - With no settings file, or a damaged one without a good copy, Enigma runs Full. In 2.0.2 that was the earlier
    engine with every 2.0 part off.
  - Under Full, the organizer and the merge choice only propose until you set `organizer_model` or `merge_model`
    to `on`. Until then the Librarian moves no note, whatever `--max-moves` says.
  - Under Full, `index` with no recorded lane and no `--backend` makes no call and exits 0 with
    `no cloud lane is recorded; N notes wait`. `--backend` is used only when no lane is recorded.
    `ENIGMA_EXTRACTOR` is read only under Lite. The merge judge uses
    only a recorded lane, so `consolidate` and the Librarian's consolidate step report
    `stopped: no cloud lane is recorded` and their batches wait. The night's own Claude calls wait for a lane
    too: the profile's current focus and the keys stage each print
    `no cloud lane is recorded; no call was made` until one is recorded.
  - Under Full, the night's re-read stops once half the daily limit is used, which is 30 calls with the built-in
    60.
  - `enigma-mcp switch NAME VALUE` exits 2 for any of the seven settings the mode sets.
  - Lite differs from a 2.0.2 install with no file where its rails act. With the drawers on, instruction files and
    generated notes are never sent for extraction, so fewer notes go to the cloud, and they count half in search.
    In one measured pass over 1,130 questions the right note ranked higher for 162 and lower for none.
    With the guards on, `librarian_status` is cut to 2,048 bytes.
  - An existing `night.conf` without `EMBED_NIGHT` or `STAGES_NIGHT` lines now runs both steps.
- **Switching from Full to Lite sends waiting notes.** Notes that waited for a lane under Full go out at Lite's
  next `index` through Lite's default lane: `codex`, or `ENIGMA_EXTRACTOR`, unsealed and with no daily limit. To
  stop that, record `extractor_lane claude` or set `daily_calls` before you switch. `enigma-mcp mode lite`
  prints this warning while no lane is recorded.

## 2.0.2

Fixes from the recheck of 6 December 2026 and from the review of them.

- **Your profile.** The focus heading is found only as a line of its own, so a line that names it is left
  alone. A proposals ledger that cannot be read stops the focus and the apply with a line that names the
  file, and the ledger is written whole. A focus item added under a heading that ends the profile gets its
  own line. A checked edit that holds a carriage return is refused. A focus published over its limits can be
  shortened; only growth past a limit is refused. A focus section whose last line ends in a lone carriage
  return ends there, so the section after it is left alone. A focus item or a proposal that holds any line
  break, such as U+2028, is skipped. A tick or an untick made while the night reads and saves the proposals
  is no longer saved over: the night and the command take turns.
- **The night's embedding step.** A vault folder that is not a folder when a walk begins is not a complete
  walk, so nothing is forgotten after it. The stamp is stored only on the pass that forgets what is gone. The
  report says when a walk met an entry it could not read. **Changed behaviour:** the night no longer opens a
  note that is not downloaded; it is counted unreadable and keeps its rows until it is on the Mac again. A
  note that an older macOS holds as a placeholder file keeps its rows too. After a pass under another model
  that could not finish, no note is skipped unread until a pass has read them all.
- **Health.** With `drawers` on, a tracked note that exists is not listed as deleted, whatever its kind. With
  `guards` on, no note is shown as deleted on a night when a folder could not be listed. Without `guards` a
  folder that cannot be listed still makes its notes look deleted, as in 1.3.1.
- **Search.** A hit lists one anchor per unit, so the windows of one long exchange no longer push out a
  second exchange. Ranks and scores are unchanged.
- **The attachment sort.** The sort looks at a note or catalog again right before replacing it, so one
  saved meanwhile is not rewritten. Undo of a finished sort looks at every moved file before it puts anything
  back, and stops on a rewritten note it cannot read. For a note changed after the sort, undo looks once more
  before it points the links back, so a save made before that look stays; one that lands between the look
  and the rename is still replaced, so do not edit the notes of a sort while its undo runs. A catalog named twice is planned once, also
  when the two names differ only in case and are one entry of their folder, whatever other names the file has;
  a catalog typed in another case than its folder lists it by, or with a `./` in its path, is planned under the listed name.
  A run that stopped right after it staged a file can be finished by the same command: the staged file is
  named by its run, `.enigma-sort-RUN-DIGEST` (short enough for the longest note name); the retry stages under
  the run's next free name and then takes away what its own stop left. Nothing is taken away on the name alone:
  somebody's file there, an empty one and one that cannot be read stay.
- **Windows.** The night's stages step can take its lock: the lock file was opened in a way that cannot be
  locked there, so every run took it for held and did nothing. A lock that fails for any reason other than
  being held is now an error on every system.
- **The cutover kit and the commit guard.** An install or night folder written with a slash at its end, or
  with a `.` or `..` folder in it, is refused. A backup folder that cannot be made says why. The rollback's last line says that the stale gate does not find
  servers of the new build, and to restart the agents that started them. The commit guard refuses a commit when it cannot
  make its temporary file.

## 2.0.1

- **Runs on Linux and Windows as well as macOS.** CI builds and tests on all three. Windows: the call
  allowance can be locked, and the build lints clean. Linux: the self-test reads file modes the Linux way.
- **Fixes from the later review rounds.** A night lock still being made is not taken over as stale; the
  night's step deadlines count from its own start; a picture read cut by the night's deadline waits for the
  next night; undo finishes a sort's move that stopped halfway and never removes a file put in its place
  meanwhile; taking a block out of a harness file keeps every other byte.
- **Changed behaviour.** When `allowance.json`, `reread/state.json` or `selftest/queue.json` cannot be read,
  that job now stops each night with a named problem until the file is repaired, instead of starting over
  from empty.
  The passage rules version is now 4: a block from a line that is exactly `{` to one that is exactly `}`,
  or one line that is such an object by itself, is taken for an export record when it names its content type. With the embedding step on, the first night splits every note again; a window
  whose text is the same keeps its vector, so only changed windows are embedded.

## 2.0.0

2.0 keeps every tool of 1.x and adds no new one. `search_brain` and `read_note` gain optional arguments.

- **Fixes from a review of the whole build** (a second model read every part against the four guarantees: no
  switch file is 1.3.1, nothing private leaves the Mac except sealed and counted Claude calls, nothing is
  deleted, a refusal changes nothing). Each has its specification sentence and acceptance case.
  - Privacy. The embedding helper's client goes to loopback directly: a proxy named in the environment
    (`ALL_PROXY`, `HTTP_PROXY`, `HTTPS_PROXY`) is no longer used, and no redirect is followed (19 §3, EH-13). A
    sealed call leaves out the payload of an inline base64 picture, sound or film, in any letter case and with
    or without type parameters; the note itself is unchanged (24 §1 rule 8, SL-12). A Hermes platform key
    written in quotes counts as a platform (25 §5, RE-11). A passage store that an earlier build made with
    another mode is made owner-only when opened (32, ST-12).
  - The daily allowance. `daily_calls` and `codex_week_calls` are whole numbers: `switch` refuses anything
    else, and a value typed by hand that is not one is a named problem (22 §1, SW-21); a JSON whole number typed
    by hand is read as that number (SW-22). A reservation on a resting lane is refused under the count's lock,
    whichever job asks, the profile's focus included (27 §2, LN-32). A counted merge judge's batch whose call
    failed is no longer recorded as checked, so the next sweep asks again (08 §3.5, LN-31).
  - The profile. A publication that cannot be written leaves the profile published (23 §2, FC-12). When the
    owner withdraws or publishes the profile while the nightly focus call runs, nothing of that reply is kept:
    no profile, no proposal, no pinned reference (28 §1, FC-13). A checked focus edit cannot reach the section
    under an empty focus (31 §5, SB-29).
  - Nothing deleted, a refusal changes nothing. A cutover makes its backup folder once and refuses a second one
    in the same second (26 §1, CO-13). The stale gate finds an old server under a path with a space, and one
    started in the swap's own second (26 §3, CO-14). `SNAPSHOT_KEEP=00` is refused like 0 (17 §3, SN-10). A
    snapshot restore whose copy fails leaves the target as it was (SN-12). The night removes its lock as a pid
    file and an empty folder, never a folder with what is in it, and skips the night when `NIGHT_LOCK` holds
    anything else (17 §3.2, NW-27). Reach leaves a harness file it cannot read as text (25 §3, RE-12).
    `index --force` leaves out the notes the read guards set aside (24 §2, GD-09).
  - Build tools. The guarded test runner denies the marker's last path when the file has no final line break
    (17 §1, SG-13). Rebuilding the commit guard leaves out what is committed, not an uncommitted edit (17 §2,
    CG-09). The self-test stops when no temporary folder can be made, and removes nothing.
  - Known limit added: a merge-check batch whose call fails every night is asked again every night, and its
    calls count against the day.

- **A damaged switch file is reported, and its last good copy is put back** (spec 22 §1, 17 §3.2, 26 §1;
  `enigma-mcp switch --restore`). A `switches.json` that could not be read as a JSON object switched every part
  off, and said so only in the `problems` list that `enigma-mcp switch` prints. Now `enigma-mcp switch NAME
  VALUE` also writes the bytes it wrote to `switches.good.json` in the state folder. A damaged file is read
  from that copy, with one line in `problems` that says so, and no read writes anything. `enigma-mcp switch
  --restore` keeps the damaged bytes as `switches.damaged-{YYYYMMDD-HHMMSS}.json` and puts the copy's bytes in
  place. It prints one line that says what it found, and after it `settings not allowed: N` when a readable
  file holds N values that are not allowed. It exits 1 when the file is damaged and was not put back: there is
  no usable copy, or the copy could not be put in place. A set on a damaged file is refused as before, and its
  message now names `--restore`. The night script (`dev/night/librarian-nightly.sh`) asks for the restore once
  before the sweep. When a file was put back, when a damaged file has no good copy or could not be put back,
  or when a readable file holds settings that are not allowed, the night still runs and then exits 6 with a
  line that says which, and that also says so when the stages step or the embedding step needs attention on
  the same night. An installed binary that does not know `--restore` runs the night as before. The
  cutover's backup keeps `switches.good.json` and the rollback puts it back. The copy is as old as the last
  `switch NAME VALUE`: what was changed in the file by hand is not in it. A missing file is never put back,
  because removing it is how every part is switched off. With no switch file nothing changes.
- **The merge judge follows the daily allowance and a resting lane** (spec 27 §2, 07 §3.3, 08 §3.5; switches
  `daily_calls`, `codex_week_calls`, `extractor_lane`). The model that judges merge candidates was not counted
  against `daily_calls` or `codex_week_calls`, and it went on calling while its lane rested after a usage limit,
  though the other night jobs stop in both cases. Now, when a lane is recorded, or `daily_calls`, or
  `codex_week_calls` for a Codex judge, each of its calls and its one retry is reserved before it starts. A
  spent cap, a resting lane, or a reply that is a usage limit (which rests the lane, as it does for index) ends
  the pass at that batch: no further program starts, the merges already judged are kept, and the run exits
  0. The result then has `stopped`, the sentence that says why (`cap reached: 2 of 2 calls today`,
  `the claude lane rests until DATE after a usage limit`), and `waiting_batches`, the number of batches not
  judged. The Librarian keeps both in its stored summary and ends its report line with them. The stop and the
  two keys hold for `enigma-mcp consolidate` with and without `--apply`, `consolidate_graph` and the
  Librarian's consolidate step, with `merge_model` off, `propose` or `on`. A dry run asks the judge too, so its
  calls are counted. Only a Librarian sweep that applies records what it checked: it does not record the
  entities of a waiting batch, so the next sweep takes them up again, and under a cap it is the nightly
  sweeps that work through the whole graph. `consolidate` and `consolidate_graph` keep no record of what
  they judged: each run starts at the first batch again, so under a cap smaller than the number of batches it
  does not reach the later ones, and one run can use all that is left of the day's allowance. With no lane
  and no cap recorded, or with no switch file, nothing changes.
- **`index` checks a name in `ENIGMA_EXTRACTOR` under a cap** (spec 27 §2, 06 §5.4; switches `daily_calls`,
  `codex_week_calls`). With a cap recorded and no `extractor_lane`, `enigma-mcp index` without `--backend` took
  the name in `ENIGMA_EXTRACTOR` unchecked: `both` was taken as a lane and the batch ran, a mistyped name was
  refused as `extractor_lane must be claude, codex or both, got NAME` though no lane is recorded, and an empty
  value ran Codex. Now the name is checked as it is without a cap: one that is not `claude` or `codex`, the
  empty one too, is refused as `Unknown backend: NAME` before any program starts. The Librarian's index step
  and `index_brain` build their extractor the same way and refuse the same names. Under a recorded lane the
  variable still chooses nothing and is not checked. With `claude`, `codex` or no value in the variable, with
  no cap recorded, or with no switch file, nothing changes.
- **The picture text check says a model server it cannot start as a fixed sentence** (spec 33 §7;
  `examples/picture_text_check.rs`). When its model server could not be started, the check ended with the
  fault's own words on standard error. Those words hold a path: of the state copy when `helper.start.lock`,
  `helper.log` or `helper.lock` cannot be used there, of the model file on a wrong pin, of the server program
  when it cannot be run. Now the check ends with `the model server cannot be started: start fault` or
  `… pin fault`: the fault's kind and none of its words. Only the check changes: the model server, the night
  and their own error texts are as they were.
- **The settings to record can be run as printed, whatever the model file is called** (spec 34 §10;
  `examples/housekeeping_check.rs`). The check prints `settings to record: enigma-mcp switch …` lines for the
  owner to run. A model id begins with the model file's name and was printed as it stood: with a space or a
  shell character in that name the line could not be run, the id was not recorded, and the job stayed not
  ready. Now a value that is not a plain word is printed in single quotes, and after `--` when it starts with
  `-`. A line whose value is a plain word (letters, digits and `.`, `_`, `:`, `+`, `-`) is printed exactly as
  before. Only the check's lines change: the switch command and the jobs are as they were.
- **The housekeeping check refuses a chosen K the organizer cannot read** (spec 34 §5, §10;
  `examples/housekeeping_check.rs`). `notes-explore` with a chosen method took any K from 1 up and printed an
  `enigma-mcp switch organizer_model_k` line for it, though the organizer reads only 1 to 50. Recorded, a
  higher K left the organizer not ready with `organizer_model_k is missing or unreadable`, and it moved nothing
  until the setting was recorded again. Now a chosen K above 50 is refused with the usage line, as a merge K
  above 5 already was. Only the check changes: the jobs read their settings as before.
- **A night started to ignore a signal is not ended by it** (spec 32 §2 step 6; switches `documents`,
  `picture_text`). With either switch on, `enigma-night embed` ends its converter or reader first when it gets
  an interrupt, a hang-up or a termination signal, and then dies of that signal. It did so also for a signal
  it was started to ignore: a night script run under `nohup` lost its embedding step to a hang-up that the
  step would otherwise never have noticed, and the rest was embedded another night. Now a signal that is
  ignored when the step starts stays ignored, and the night and its converter go on. The converter still ends
  with its conversion, at its time limit, or by the guard when the night's starter is gone. A signal that is
  not ignored ends the converter and then the night, as before. With both switches off, or with no switch
  file, no handler is set and nothing changes.
- **A file too short to be a picture is not given to the picture reader** (spec 33 §1; switch `picture_text`).
  The reader is started only for a file that begins with a picture's signature, because it takes any other
  file as a list of files to read, which could lie outside the vault. It knows a file's type by its first 12
  bytes, so a shorter file was still a list to it whatever it began with: a vault file of the 10 bytes
  `GIF89a.png` passed the check, and the reader then looked for a picture of that name in the folder the night
  ran in. Now a file shorter than 12 bytes is a failed picture and the reader is not started for it; no
  picture is that short. The rules version stays 2, so a text stored for such a file by an earlier night is
  kept until the file changes. With `picture_text` off, or with no switch file, no picture is read and
  nothing changes.
- **`index --backend` checks its name under a lane or a cap** (spec 14 §2, 27 §2; switches `extractor_lane`,
  `daily_calls`, `codex_week_calls`). With `extractor_lane` recorded, `enigma-mcp index --backend NAME` took
  any name: a mistyped one ran the batch on the recorded lane and exited 0, where the specification asks for
  `error: ExtractorError: Unknown backend: NAME` and exit 1. With only a cap recorded the name was refused, but
  as `extractor_lane must be claude, codex or both, got NAME`, and `--backend both` was taken as a lane. Now a
  `--backend` name that is not `claude` or `codex` is refused as `Unknown backend: NAME` before any program
  starts, whatever lane or cap is recorded. A recorded lane still decides who reads a note, so a known name
  chooses nothing there. A name in `ENIGMA_EXTRACTOR` has its own entry above. With no lane and no cap
  recorded, or with no switch file, nothing changes.
- **A passage store that changes under a housekeeping read fails that read** (spec 34 §2; `organizer_model` or
  `merge_model` `propose` or `on`). With no `-wal` file beside it, the housekeeping reader opens `passages.db`
  immutable, which takes no lock and sees no change. It looked for the `-wal` once, before the open. A writer
  that came after that look, such as a night step started while `organize` or `consolidate` ran by day, could
  write its pages into the file under the read; SQLite then promises neither whole rows nor an error. Now the
  reader notes the file's length and modification time before it looks for the `-wal`, and reads them again
  after its last row. When either differs the read fails as `the passage store cannot be read`, so the job is
  not ready that run and acts on nothing. The reader still changes no file. A change of the same length within
  one tick of the file's clock is not seen. The harness reads the same way. With both switches off, or with no
  switch file, the jobs do not read the store and nothing changes.
- **`organize_vault` no longer moves notes and then fails on the small model** (spec 34 §7.4; `organizer_model`
  `on`, `note_lane` off). A server loads the small model only when a call first asks it. With the organizer on
  the Google model and `note_lane` off, an applying run asked it only after its moves, in the refresh of
  search's vectors. A server that could not load it, with `ENIGMA_MAX_MOVES` above 0, moved notes up to the cap,
  journalled and logged them, rebuilt the graph and then answered `cannot load embedding model`. The answer
  held no list of moves, the suggestions block was not updated, and a retry moved the next batch and failed
  again. Now such a run asks the model, with no text, before it first tries to move a note, so a missing model
  fails the call before anything moves. A dry run, a run in `propose`, a run that tries no move and any run
  with `note_lane` on do not ask it. One more run fails early now: one whose only confident candidates are
  held back by links from sheet rows needed no model before. The `organize` and `librarian` commands load the
  model at their start in this setup and are unchanged. With `organizer_model` off, or with no switch file,
  nothing changes.
- **An open filing suggestion stays when its note was not judged** (spec 34 §7.1, 09 §3.1; `organizer_model`
  `on`). With the organizer on the Google model, an applying run dropped the open suggestion of every candidate
  that had no vector in that run, and logged `suggestion dropped (no longer applies)` in `Claude/Organizer.md`,
  although the note was never judged. A note changed since the night's embedding is in that state, and so is
  one whose embedding did not finish. The next run that judged it opened the suggestion again, at the end of
  the list and with a new date. Now such a suggestion keeps its place, reason and date and nothing is logged;
  it still leaves by a tick or after 15 days. A note with a vector and no winner was judged, and its suggestion
  is dropped as before. A kept suggestion is not among that run's `proposals`, so the night's count of
  proposals leaves it out, as it did. With `organizer_model` off or `propose`, or with no switch file, nothing
  changes.
- **The publish confirmation names the night call that reads the profile** (spec 23 §2, 28 §1). Before its
  question, `enigma-mcp profile publish` said that Enigma's own night calls never get the profile. With
  `profile_refresh` on that was wrong: the nightly focus call, a sealed Claude call, is given the whole profile,
  so that it can name the lines to replace. The confirmation now says that no group chat, scheduled job,
  headless run or Enigma child process starts with the profile, and that with `profile_refresh` on a sealed
  Claude call each night reads it whole. It says so whatever the switches are, because that one can be turned
  on after publishing. Only these words change: no call, prompt or file does, with or without a switch file.
- **`librarian_status` shows what each step did with the guards on** (spec 24 §2 rule 5; switch `guards`). With
  `guards` on, the short status looked for the step summary under a key that no sweep writes, so it held no
  `steps`: nothing of what a step did, and none of the `vectors`, `would_move` or `would_merge` of a job on the
  Google model (spec 34 §7). A job that was not ready gave no sign in the status; its reason stayed in the
  report line of `Claude/Librarian.md`, in the digest of `recall_bundle` and in `librarian_state.json`. Now the
  short status holds `steps` as the sweep stored it, read the same way as with the guards off, and still
  returns at most 2,048 bytes. With `guards` off, or with no switch file, nothing changes.
- **A changed merge rule reaches the entities the Librarian already checked** (spec 34 §7.3; `merge_model`
  `propose` or `on`). The nightly consolidate step kept its record of checked entities when `merge_model_min`,
  `merge_model_shape`, `merge_model_k` or `merge_model_mutual` was recorded anew under the same model and mode.
  The next sweep then said `nothing to check` (in `propose`: `would merge 0`), and pairs of entities already
  checked met the new rule only at the backstop's pace. Now the step keeps the rule it ran with in its state
  (`consolidation.google.rule`) and begins that state again when the recorded rule differs, as it does for
  another model or mode; the same value written another way (`0.90` for `0.9`) is the same rule. The first
  sweep after this update begins the state again once, because the stored state names no rule. `consolidate`
  and `consolidate_graph` always used the recorded rule and are unchanged. With `merge_model` off, or with no
  switch file, nothing changes.
- **The Librarian no longer records an entity it could not compare as checked** (spec 34 §7.3; `merge_model`
  `propose` or `on`). The nightly sweep's consolidate step chose its slice from every live entity and recorded
  each one as checked, also an entity with no stored vector that night, which was compared with nothing. A new
  or edited entity is in that state, because the sweep runs before the night's embedding. Later sweeps passed
  it over, so its pair with a duplicate waited for the backstop or a full `consolidate` run, while the report
  line read as if it had been checked. Now the slice is chosen among the entities that have a vector in that
  run, and only those are recorded. One without a vector stays unchecked and is compared on the first ready
  sweep after the night has embedded it, one night late at the earliest. With `merge_model` off, or with no
  switch file, nothing changes.
- **The merge judge follows the recorded lane** (spec 27 §2). The model that judges merge candidates, for
  `enigma-mcp consolidate`, `consolidate_graph` and the Librarian's consolidate step, took its program from
  `--backend`, else `ENIGMA_EXTRACTOR`, else codex, and never read the switch `extractor_lane`. In a sealed
  setup without that variable it chose codex, every batch was counted as skipped and the run still reported
  success. Now a recorded lane decides: `claude` or `both` use claude, whatever the flag and the variable say;
  `codex` uses codex only with the seal on, `codex_home` set and a passed preflight, and is refused otherwise.
  With `merge_model` set and no lane recorded the judge is refused too, with an error that says to record
  `extractor_lane` first. A refusal makes no call. With no lane recorded and `merge_model` off, or with no
  switch file, nothing changes.
- **Search without the small model** (spec 35; switch `note_lane`, off by default). With the switch on, the
  `meaning` lane and the places of the notes the passage ranking did not place come from the passage store: a
  note scores the mean of its stored passages, as the night read it, against the query vector the passage lane
  already has. `search_brain`, `context_bundle` and similar notes on write never ask the old small model then,
  never load it and write no vector cache; nor do the index step (`enigma-mcp index` and `evals` do not load it) and the
  organizer's refresh after a move, which worked out those vectors only for search, and the Librarian's
  `stale_embeddings` reads `not applicable`; the lanes line says `meaning from the store`. A note written or changed since the night has no meaning place until
  the next night (its words still find it); without the Google model's query vector or its store there is no
  meaning search, and the first note says so in one notice. The release runs on the Google model only, by the
  owner's decision; he accepted that this misses the written marks by small margins, and the marks stay as
  written. With the switch off nothing changes.
- **Housekeeping on the Google model** (spec 34; switches `organizer_model` and `merge_model`, `off`, `propose`
  or `on`, off by default, each with its measured settings). With a switch set, its job reads the Google model's
  vectors from the passage store and never the old small model: the organizer votes with the recorded method
  (note shape, how many neighbours, centred or raw scores, the fewest neighbours and the share needed), and the
  merge job pairs each entity with its nearest of its type by the recorded rule (shape, how many, minimum
  cosine, mutual or not). Both use the very code the measuring harness ran. `propose` reports `would_move` or
  `would_merge` and acts on nothing; `on` acts with today's caps, journal, undo, judge and rules. A job without
  its settings, measured on another model, or with too few vectors is not ready: it acts on nothing that run,
  never falls back to the old model, and says why in its result, in `librarian_status` and in the Librarian's
  report line. The Librarian keeps the new space's consolidation state apart (`consolidation.google`). A
  command does not load the old model where it has no use for it (spec 34 §7.4): `organize` with `note_lane`
  on and `organizer_model` set, `consolidate` with `merge_model` set, `librarian` with all three. Otherwise
  each loads it at its start as before. `examples/housekeeping_check.rs` prints the `enigma-mcp switch` lines
  that record a chosen method. The owner saw the measurements and chose to release with the Google model only,
  though the organizer missed the written bars by small margins and the merge candidates on volume; the bars
  stay as written. With both switches off nothing changes.
- **Pictures found by the words inside them** (spec 33; switch `picture_text`, off by default). At night a
  program on this Mac (`tesseract`; `ENIGMA_TESSERACT`, `ENIGMA_TESSERACT_LANGS`) reads the text inside each
  picture; the text is embedded as units of the picture and kept owner-only in the state folder, like a
  document's. An unchanged picture is not read again, a picture without text is remembered as such, a failed
  one is tried again another night, and a run with the switch off removes all of it from the store. A nightly
  snapshot of the state folder keeps its copy of the text, as for a document (spec 32 §4). A plain `search_brain`
  uses the text only once a threshold is recorded (`picture_text_min`, with `picture_text_model`, the model
  it was measured on): the picture is replaced by the conversation that holds it, which gains `media`; a
  picture's path and its text are never returned, and no other hit is moved. No picture and no picture's text
  leaves the Mac: the switch is not `ocr`, the upload gate clears nothing because of it, and no cloud stage is
  given either. Two bars were written before anything was measured; `examples/picture_text_check.rs` measures
  them on a vault copy, counts only, and until one is met a plain question still brings back no picture.
- **An extractor outage no longer uses up a note's attempts.** When two or more notes are tried and every one
  fails on the extractor (a dead login, no network, a missing CLI), `index` now fails with
  `index outage: …` (exit 1) and takes back the attempt it counted. Before, one bad night could set notes aside
  for good. The Librarian stops draining at once and reports it as the index step's error.
- **Staged builds.** A binary that has a `.enigma-staged` file in a parent folder refuses every path listed in
  it: vault, state folder and agent settings. A build under test cannot reach a live install.
- **Kinds and passages** (spec 18): every file gets a kind, and notes are cut into passages (one per chat
  exchange, sections packed for other notes, long ones windowed). Pure functions; nothing in the server uses
  them yet. `examples/bakeoff.rs` measures passage search with EmbeddingGemma 2 against today's search.
- **`dev/` scripts** (not part of the binary): a sandboxed test runner, a commit guard that keeps vault
  material out of history, a nightly snapshot with restore, a night wrapper that exits non-zero only for
  run-level failures, and a morning check for unfinished nights and set-aside notes.
- **A second program, `enigma-night`**, built beside `enigma-mcp`. The server binary is unchanged by everything
  below, and nothing in the server reads the new store yet.
- **Passage store** (spec 19 §1): one rebuildable SQLite file, `passages.db`, in the state folder. A vector
  belongs to the hash of what was given to the model, so an edit to one exchange of a long chat embeds one
  window, and a file that moves keeps its vectors.
- **Embedding helper** (spec 19 §3): starts, attaches to and stops `llama-server` on loopback. Model files are
  pinned by SHA-256, there is one instance, the model unloads when idle, every call has an absolute deadline,
  and a guard leaves no server behind when the night script is killed.
- **Night embedding** (spec 20): `enigma-night embed` embeds every chat exchange, note section, image, audio
  file and video with EmbeddingGemma 2, locally. The media part of the model is loaded only when there is media to do. Audio is cut into 300-second windows at 16 kHz mono, video
  into 50-second windows at one frame a second plus its sound track. It checks known inputs against stored
  vectors before writing anything, stops at its deadline or on critical memory pressure, continues the next
  night, prints one coverage line per file type, and reports a failure once. The night script runs it last and
  only with `EMBED_NIGHT=on`.
- **Passages leave out what an export wrote into a turn** (spec 18 §2.1): stored profile blocks, the model's
  thoughts, tool calls written as code and voice pointers no longer count as something that was said.
- **Attachment sort** (spec 21): `enigma-night attachments` gives every export file its conversation, moves the
  loose ones into one folder per conversation and rewrites every link. Dry run by default; `--apply` checks
  every link afterwards and puts everything back if one differs; `--undo --apply` restores the vault byte for
  byte. `enigma-night links` counts the Markdown links that resolve.
- `dev/night/snapshot.sh pin` keeps one snapshot beyond the 14 days.

- **Every part below is off until `switches.json` in the state folder turns it on** (spec 22 §1;
  `enigma-mcp switch NAME VALUE`). With no switch file the server answers exactly as 1.3.1 does, apart from the
  always-on items marked so.
- **Passage search** (V2, spec 22): `search_brain` gains a meaning lane over EmbeddingGemma 2 passages from the
  night's store, through one shared local model server; a hit can carry `anchors`, and `read_note` opens an
  anchor as a short excerpt (always on, optional arguments). Optional `scope` (`chats`, `media`, `archive`,
  `code`) and `after`/`before` dates. The small model loads on the first search (always on).
- **Session start** (V2, spec 23): reads only the tasks, sessions and decisions files (always on); a health line
  when the night has a problem; the personal profile only for sessions the switches allow (fail-closed).
- **Rails** (V2, spec 24): unreadable or not-downloaded notes are never counted as deleted; sealed cloud calls
  carry none of the owner's instruction files; drawers by file kind; maintenance tools hand work to the night.
- **The powerhouse night** (V3, spec 27): `enigma-night stages` runs the profile focus, a bounded re-read and
  search keys under one daily allowance (the re-read takes at most half), with Claude, Codex or both. Codex stays
  off until its preflight passes; secrets are always stripped before Codex (always on). Pictures stay on the Mac
  until a gate clears them. The night script runs the stages before the embedding step with `STAGES_NIGHT=on`.
- **A profile that keeps itself current** (V4, spec 28): the current focus refreshes nightly; time-bound facts
  update after seven nights unless unticked; identity and rules change only by a tick.
- **Archive and briefs** (V5, spec 29): a never-delete archive list (`Claude/Archive.md`, links only, a tick
  restores) hidden from normal search at read time; `onboard` adds the published profile for an agent listed
  in `onboard_agents`, never in an Enigma child process or under OpenClaw (switch `onboard_personal`);
  repository briefs on first touch, for the repositories listed in `repos` (switch `repo_briefs`).
- **The toolshed** (V6, spec 30): a router picks the lanes and says why each hit matched; code memory per
  listed repository (`scope=code`); `librarian_status` names the lanes that are on.
- **Slow brain layers** (V7, spec 31): dated facts with evidence beside search hits; a fact stated again protects
  its exchange from the archive; write tools can name similar notes; the profile's focus changes by small checked
  edits; a nightly self-test queues exchanges search misses for new keys.
- **Release-candidate checks**: the night script now runs `enigma-night stages` before the embedding step
  (`STAGES_NIGHT=on`); before, none of the V3 to V7 night parts would have run. A review of V2 to V5 as shipped
  fixed 25 defects, among them: the cutover's stale-server gate failed open; redaction missed secrets under
  longer or quoted names; the re-read saved its progress only at the end; search keys went unembedded when the
  stages hit their stop; profile proposals could rewrite identity lines untick'd; refreshes could publish over
  the profile's size cap; a day-path start could race the night's model server.
- **Search is faster than 1.3.1, with and without a switch.** A search counted every word of every note
  again on each call; it now counts only the query's words, and a note that is plain UTF-8 is read without
  being copied three more times. Scores and results are unchanged (spec 04 §4, 00 §3.1). The new switch
  `search_cache` (spec 04 §9, off by default) goes further: the server keeps each note's text, word counts
  and hash in memory while its file is unchanged, with the same answers bit for bit; what is kept is bounded,
  follows edits, deletions and renames, and is dropped after 15 minutes without use. On Windows the
  switch keeps nothing, since a file there has no change time to tell a quiet rewrite by.
- **A routed search asks the small model only when it uses it** (spec 30 §2). With `router` on and the passage
  lane used, the small model's lane is not fused; it still places the notes the night has not read as they are
  now. It is now worked out only when such a place is taken: a search whose every candidate is a fresh note
  among the passage lane's first 50 hashes no note for it, embeds no query with it and does not load it.
  Results are unchanged; any larger search still asks it.
- **PDFs and other documents are embedded and found** (spec 32; switch `documents`, off by default). The
  night takes the text out of PDFs (`pdftotext`), of Word, RTF, OpenDocument, HTML and web-archive files (macOS
  `textutil`) and of plain text files such as txt, csv, json and source code, cuts it into units and embeds
  them with the local model. A converter is run without a shell, under a time limit and a cap, and is ended
  with whatever it started when its conversion ends or its night is ended or interrupted; a missing
  program, a failure or a scanned PDF without text is counted and tried again another night. `search_brain`
  then finds a document by meaning (`kind: "document"`, with anchors and an excerpt from the stored text) and
  `read_note` reads a unit by its anchor. A document that changed since the night is not returned. An export's
  data files and the derived folders are not documents, so an archived exchange is not found again there. A
  document takes no note's place in the passage lane and moves no note in a result: the notes, their order
  and every field of theirs are those of a search without documents, a document is put between them by a
  place of its own, and the limit cuts the list after that (so a document inside the limit takes a slot). A
  night with the switch off removes every document's stored text and rows; the vectors stay, so
  switching it on again converts but does not embed again. Document
  text stays on this machine: no cloud stage reads it. Known limit: a nightly snapshot of the state folder
  holds the text that was stored when it was taken, until that snapshot is removed (spec 32 §4). Known limit:
  documents are found by meaning only, not
  by the keyword lane. `examples/documents_check.rs` counts what a vault copy holds and what search finds.

## 1.3.1

- `related_notes` and `context_bundle` stop as soon as there is nothing left to follow, so a very large `hops`
  value returns at once. Results are unchanged.
- `manifest.json` and the organizer's suggestions file are replaced through a temp file and a rename, so a crash
  cannot leave them half written.
- Adding aliases to an entity note that has no frontmatter no longer rewrites text above a `---` rule.
- Windows: a running `enigma-mcp.exe index` is now recognised by the nightly runner.
- Very large frontmatter mappings parse in linear time.
- Docs: the minimum Rust version is 1.89 (now also set in `Cargo.toml`); the quick start shows the real install
  commands after each preview; the state folder section says what is lost with it; the shared-index and
  `evals` instructions match the code; `uv` and the default extractor are listed as prerequisites.
- CI runs with a read-only token.

## 1.3.0

- **Windows support.** Enigma builds and passes its tests on Windows as well as macOS and Linux. Behaviour on
  macOS and Linux is unchanged.
- On Windows: the vault path is shown without the `\\?\` prefix; paths inside `Claude/` and the `.md` ending are
  matched in any case; access-denied, sharing and lock violations are retried as lock errors; programs are found
  through `PATHEXT`, so a `claude.cmd` or `codex.cmd` works as the extractor; `mcp-sync` prints commands with
  Windows quoting; the owner name comes from the account's display name.
- `schedule` stays macOS only. On Windows it says so at once and points to Task Scheduler.
- Text files are checked out with LF on every system, because the binary embeds prompts, skills and guides.
- CI runs on macOS, Ubuntu and Windows.
- README: the graph time-lapse is now a recording of Obsidian's own graph animation on a real vault, sped up, with a live node and link counter.
  Banner, feature strip and badges use a blue scheme that matches the graph; the banner's emblem keeps the logo's
  colours. The three diagrams give each kind of part its own colour.
- Diagram labels are no longer cut off at the right edge: the diagrams use the page's default font.
- Proofread: three garbled sentences and two ungrammatical phrasings in the spec, a stale version number,
  and a few mixed spellings.

## 1.2.1

- Search: entity notes under `Claude/Graph/` count half in the final ranking, so the note a person or agent
  wrote comes before the entity extracted from it. On the real-vault test set MRR rises from 0.66 to 0.84.
- README: a time-lapse of a real vault's graph, built from Obsidian's own layout and ending on a real screenshot,
  and a brushed-metal emblem in the banner.

## 1.2.0

- The extractor's model now runs with its tools switched off unless `ENIGMA_EXTRACTOR_NO_TOOLS` is explicitly off.
- `organize_vault(apply=true)` called by an agent moves at most `ENIGMA_MAX_MOVES` notes; the default is 0.
- New wording for the tool descriptions, the server instructions, the model prompts and the nine skills.
- The skills moved to a top-level `skills/` folder.
- `undo_move` takes the maintenance lock, so it cannot run in the middle of a sweep.
- The organizer checks that the undo journal is writable before it moves a note.
- The undo journal and Claude's settings file are replaced through a temp file and a rename.
- Error messages for dates, times and invalid UTF-8 say what is wrong in plain words.
- Empty values and booleans print as `null`, `true` and `false`.
- CI runs on macOS and Ubuntu.
- Keyword ranking corrected: a note's score levels off as a word repeats, and title words weigh more.
  On a real 1,570-note vault this lifts the right note into the top five for 94% of test questions.
- After the organizer moves a note, its vector is refreshed in the same run.
- Vector cache files and a newly created state folder are readable by their owner only.
- `AGENTS.md`: setup instructions an AI agent can follow from the repository link.
- `install-conventions` fills in the owner's name by itself: `ENIGMA_OWNER`, else the system account's full name.

## 1.1.0

- `schedule` command: install, remove or print one nightly launchd job.
- `Claude/Organizer.md` keeps one block of current suggestions; tick a box to dismiss one, and unticked ones
  expire after 15 days.
- An error in one note never stops an indexing run; the note is recorded and retried.
- The Librarian's own notes no longer count as stale in the health check.

## 1.0.0

- First release: 25 MCP tools, hybrid search, the knowledge graph, the organizer, the Librarian, typed sheets,
  hooks, provisioning and nine skills.
