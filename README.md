<p align="center">
  <img src="assets/logo.svg" alt="Enigma MCP logo" width="132">
</p>

<h1 align="center">Enigma MCP</h1>

<p align="center"><b>One memory for all your AI agents, kept as plain notes in your Obsidian vault.</b></p>

<p align="center"><sub>This project was inspired by <a href="https://github.com/DeepExtrema/tesseract">Tesseract MCP</a> by DeepExtrema.</sub></p>

<p align="center">
  <a href="https://github.com/Rayhanson-Git/enigma/actions/workflows/ci.yml"><img src="https://github.com/Rayhanson-Git/enigma/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/version-2.1.1-6FA0FF" alt="Version 2.1.1">
  <img src="https://img.shields.io/badge/license-MIT-6FA0FF" alt="MIT licence">
  <img src="https://img.shields.io/badge/rust-2024%20edition-101A3E" alt="Rust 2024 edition">
  <img src="https://img.shields.io/badge/MCP%20tools-27-3D6BE0" alt="27 MCP tools">
  <img src="https://img.shields.io/badge/tests-1478-3D6BE0" alt="1478 tests">
  <img src="https://img.shields.io/badge/right%20note%20in%20top%2010-94%25-3D6BE0" alt="The right note in the top 10 for 94% of 1,130 questions on a real vault">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-101A3E" alt="macOS, Linux and Windows">
  <a href="https://glama.ai/mcp/servers/Rayhanson-Git/enigma"><img src="https://glama.ai/mcp/servers/Rayhanson-Git/enigma/badges/score.svg" alt="Enigma MCP on Glama"></a>
  <a href="https://mcprush.com/to/rayhanson-git-enigma-mcp?ref=badge"><img src="https://mcprush.com/badge/rayhanson-git-enigma-mcp/compact.svg" alt="Enigma MCP on mcprush"></a>
</p>

<p align="center">
  <a href="#see-it-work">See it work</a> |
  <a href="#what-21-adds">What 2.1 adds</a> |
  <a href="#how-it-works">How it works</a> |
  <a href="#full-or-lite">Full or Lite</a> |
  <a href="#features">Features</a> |
  <a href="#privacy-and-safety">Privacy and safety</a> |
  <a href="#getting-started">Getting started</a> |
  <a href="#mcp-client-configuration">Client configuration</a> |
  <a href="#tool-reference">Tools</a> |
  <a href="#operator-commands">Commands</a> |
  <a href="#retrieval-quality">Retrieval quality</a>
</p>

<p align="center">
  <img src="assets/hero.svg" alt="Claude Code, Codex, OpenClaw, Hermes, OpenCode and any other MCP client connect through enigma-mcp to one shared memory: notes in Markdown, a knowledge graph, tasks and decisions, session logs, documents and a passage store. Signals of light run from the agents into Enigma and on to the memory. Full and Lite both have word and meaning search, the knowledge graph, the Librarian and guards. Full adds passage search, time search (new), documents and night embedding." width="100%">
</p>

<p align="center">
  <a href="https://glama.ai/mcp/servers/Rayhanson-Git/enigma"><img src="assets/listing-glama.svg" width="400" alt="Enigma MCP on Glama, with its current grades"></a>
  <a href="https://mcprush.com/to/rayhanson-git-enigma-mcp?ref=badge"><img src="assets/listing-mcprush.svg" width="400" alt="Enigma MCP on mcprush, with its current security grade and client count"></a>
</p>

## About

An AI agent starts every session with an empty head. What Claude Code worked out yesterday is unknown to Codex today, and
unknown to Claude Code itself tomorrow. Enigma gives all of them one place to remember: a folder of Markdown notes that
you already open in Obsidian.

`enigma-mcp` is a single Rust binary that sits in front of that folder and speaks the Model Context Protocol. Every agent
that connects gets the same 27 tools: search the vault, read and write notes, follow the knowledge graph, log a session,
add a task and tick it off, record a decision. The notes stay yours. You can read, edit, move and back them up like any other files.

Three things to know before you start:

- **It runs on your machine.** You build it with Rust, or let `cargo install` build it. There is no account and no
  service behind it.
- **It searches by words at once.** Search by meaning needs `llama-server` and a 0.56 GB model file, or, in Lite, a
  34 MB model and no server.
- **In Full, Enigma sends no note to a cloud model until you name one.** See [Privacy and safety](#privacy-and-safety).

What Enigma does:

- **Search by words, by meaning and by passage.** The rankings a question needs are merged into one list. A hit names
  the passage that matched, so an agent reads that part and not the whole note.
- **A graph you can open.** Entities are ordinary notes under `Claude/Graph/`, so Obsidian's graph view shows them.
- **Write rules enforced in code.** Agents write inside `Claude/`. Anything else needs an explicit confirmation.
- **A nightly run.** It takes a snapshot, indexes new notes, suggests filing, checks health, reports, and embeds what
  changed on your own machine.
- **Caches you can rebuild.** Every cache lives outside the vault and can be rebuilt from the notes. The few files that
  are not derived are kept by the nightly snapshot.
- **Two modes in one build.** Full, the default, runs every part above. Lite runs the earlier engine for a weak
  machine or a quick first try. See [Full or Lite](#full-or-lite).

### Who it is for

- You use more than one AI agent and want them to share what they learn.
- You keep notes in Obsidian and want agents to add to them without making a mess.
- You want memory that survives a new laptop: copy the vault, rebuild the caches.

### Status

Version 2.1.1. I use it daily on one private vault, with five agent harnesses connected at once, on macOS only.
Every push to `main` and every pull request is linted, tested and built on macOS (Apple silicon), Linux and Windows by
[GitHub Actions](https://github.com/Rayhanson-Git/enigma/actions). What was tried on which system, and what was not, is
in [docs/platforms.md](docs/platforms.md). The gaps that matter most:

- A whole night with a real model has not been run on Linux.
- The launchd and systemd entries that `schedule install --job night` writes were tested with stand-ins only.
- On Windows the personal profile is not shown at session start.

The organizer and the Librarian change files. Run them with `--dry-run` first; the Librarian refuses its first real
run on a vault until you pass `--confirm-first-run` once by hand. A dry run writes nothing: read its report before you
schedule anything.

## See it work

The answer below is real output from a small made-up vault. It holds a session logged under Claude
Code's name and dated on a Tuesday. On the Monday after, this question goes to the same vault:

```bash
enigma-mcp search --vault "/path/to/vault" "what did we decide on backups last week"
```

The first hit, as the program printed it:

```json
{
  "path": "Claude/Sessions/2026-12-22 Backups for the photo archive.md",
  "excerpt": "Backups go to the NAS every Sunday.\n\nThe old USB disk is kept as a second copy.",
  "anchors": [
    "s1"
  ],
  "why": [
    "words",
    "passages",
    "time"
  ],
  "window": "last week: 2026-12-21 to 2026-12-27"
}
```

This vault is set up for Full, with its passages embedded. Right after the short start below, a hit has no `anchors`
and `why` names only the word rankings.

An agent that calls `search_brain` gets the same fields. `why` says which rankings found the note, `window` says how
the words "last week" were read, and `anchors` lets the agent read only the passage that matched. The note itself is a
plain Markdown file, with the agent that wrote it in its properties (its `ENIGMA_AGENT_NAME`, or `claude` when that is
not set):

```markdown
---
created: 2026-12-22 21:18
agent: claude-code
project: photo-archive
tags: []
---

Backups go to the NAS every Sunday.

The old USB disk is kept as a second copy.
```

## What 2.1 adds

<p align="center">
  <img src="assets/glance.svg" alt="A time in the question also ranks the notes dated in it. Search by kind. One command for the night on macOS, Linux and Windows. Two parts you turn on yourself: voice clips read as text by a model on your machine, and a check on pictures where only your yes releases one." width="100%">
</p>

**A question can name a time.** `what did I decide last week` also ranks the notes dated in that week. Nothing is left
out for its date. This runs in Full from the start.

**Voice clips can be read.** A speech model on your machine writes down what was said in a conversation's clips, and
search finds the clip as its conversation. You turn it on; it needs a 1.6 GB model.

**Pictures are checked before one can leave.** The night reads the text in each picture on your machine and holds back
the ones that look private. The check misses things, so nothing it passes is released by itself. You turn it on.

**The night is one command,** `enigma-night run`, on macOS, Linux and Windows, and you can go back to any snapshot it
took. There are two new tools as well: `finish_task` and `add_decision`.

Under Full, only the parts that send nothing and passed the mark I had set for them are on. The rest is off until you
turn it on, and an agent asks you about most of it during the [first run](AGENTS.md). Of the new search parts Lite gets
only search by kind, for notes.

<details>
<summary>Every new part, and whether it runs in Full</summary>

| Part | What it does | In Full |
|---|---|---|
| **A time in the question** | `what did I decide last week` also ranks the notes dated in that week. Nothing is left out for its date. It reads English phrases ([spec/39-time-search.md](spec/39-time-search.md)). | runs |
| **Search by kind** | `search_brain` takes one kind or several: chats, notes, sessions, entities, documents, pictures, clips, videos. | runs |
| **Voice clips as text** | A speech model on your machine writes down what was said in a conversation's clips, and search finds the clip as its conversation. | you turn it on; needs a 1.6 GB model |
| **Search keys in a ranking of their own** | A conversation is also ranked by short questions and sentences that your agent wrote about it at night. They help some questions and hurt others: see [Retrieval quality](#retrieval-quality). | you turn it on |
| **A check before a picture can leave** | The night reads the text in each picture on your machine and holds back the ones that look private. You look at the others, and only your yes releases one. | you turn it on |
| **The night as a program** | `enigma-night run` takes the snapshot, runs the Librarian and the stages, embeds, and hears the clips, on macOS, Linux and Windows. No script and no settings file to edit. | you schedule it |
| **Snapshots you can go back to** | `enigma-night snapshot restore` shows what differs, puts one file or folder back with `--apply`, and keeps the one it replaced. | with the night |
| **A test for the night's agent** | One sealed call checks that the agent reads no file, uses no tool and ignores an instruction planted for it. An agent that fails is not used. | you turn it on |
| **Model downloads** | `enigma-mcp fetch` gets the model files over HTTPS and keeps a file only when its size and SHA-256 are the built-in ones. | a command |

</details>

The 2.1.0 and 2.1.1 sections of the [changelog](CHANGELOG.md) list every fix, and what behaves differently after the update.

## How it works

<p align="center">
  <img src="assets/shifts.svg" alt="By day every agent searches, reads and writes one memory through enigma-mcp. By night enigma-night takes a snapshot, runs the Librarian and the stages, embeds what changed with a model on your machine, and reads voice clips if you turned that on." width="100%">
</p>

Enigma splits its work between the day and the night.

- **By day** each agent runs its own `enigma-mcp` server process against the same vault. Most calls read the notes and
  the state folder, answer, and are done. `index_brain` and `consolidate_graph` call the extraction model. In Full, a
  search's only model work is embedding the question.
- **By night** one run does the slow work once for everyone: it takes a snapshot, runs the Librarian, runs the night
  stages, and embeds new and changed passages into the passage store. The day's searches read what the night stored.

### How search works

<p align="center">
  <img src="assets/passage.svg" alt="The question 'what did we decide on backups last week' is ranked by words, by passages and by time. It lands on one passage of one note: Backups go to the NAS every Sunday. The old USB disk is kept as a second copy." width="100%">
</p>

Every search runs the same candidate notes through several rankings, keeps the best notes of each, and merges them by
position (reciprocal rank fusion, k = 60). Scores are never compared across rankings, so they never have to share a scale.

| Ranking | Full | Lite |
|---|---|---|
| **Words** | BM25L over every candidate note | The same |
| **Meaning** | Only when the passages ranking was not used: each note by the mean of its stored passages. The small model is never loaded | Whole-note vectors from a small local model (`bge-micro-v2`); vectors from the Smart Connections plugin are reused while fresh |
| **Passages** | Each note by its best stored passage | Not used |
| **Substring** | When the words ranking finds nothing, or when at most 5 notes hold the question as written | Only when the words ranking finds nothing |
| **Time** | Only when the question names a time: the notes dated in it | Not used |
| **Search keys** | Off until you turn on `search_keys` | Not used |

In Full, the question is embedded by the same model the night used, through a shared model server that the first
search of the day starts. If that server is not ready in time, the search answers from its words
and says so in a `notice` on its first hit. A note written since the last night has no stored passage yet, so until the
next night it is found by its words.

A hit is a note path, an excerpt, and up to three `anchors` to the passages that matched. `read_note` with an anchor returns that
part only, at most about 8,000 characters, so a long conversation does not have to be read whole.

### The night

<p align="center">
  <img src="assets/night.svg" alt="enigma-night run takes a snapshot, runs the Librarian, the stages and the embedding, and reads voice clips if you turned that on. It ends with one exit code: 0 clean, 1 the sweep reported an error, 2 the vault could not be read or a value was wrong, 3 skipped because another run is going, 4 every note failed, 5 the snapshot failed so no sweep ran, 6 the night ran but the settings file or a step needs attention." width="100%">
</p>

The night is the command `enigma-night run`. It runs the steps in this order and stops early only when
going on would be unsafe: a snapshot that fails means no sweep runs that night.

1. **Snapshot.** A copy of the vault, the state folder without the model files, and five Claude and Codex settings files,
   or the ones you name with `--file`. Snapshots from the last 14 dates are kept; login and credential files are refused
   even if you name them. A link inside the vault is kept as a link (on Windows it is left out), so what it points to is
   not in the snapshot.
2. **Librarian.** Five steps (index, organize, rebuild the graph cache, cleanup, consolidate), then the health checks
   and a report in `Claude/Librarian.md`. A failed step is recorded and the next still runs. The night moves no note
   unless you give it `--max-moves N`; in Full `organizer_model` has to be `on` as well.
3. **Night stages** (`enigma-night stages`): the profile's focus (a cloud call, once you publish a profile), then the
   self-test and facts (local). The re-read and search keys are cloud stages you turn on yourself. The re-read
   stops for the night once half the day's limit of cloud calls is used, so the search keys still get their calls.
   The picture check, when you turn it on, runs here and is local.
4. **Embedding** (`enigma-night embed`): new and changed passages, under a deadline, 55 minutes after the night
   starts by default. Without the model's media file it embeds the text and reports pictures, audio and video as
   waiting.
5. **Voice clips** (`enigma-night transcribe`): only with `transcripts` on, and for at most 30 minutes a night.

Steps 3 and 4 are on by default. In Lite they print `lite: nothing to do` and the night is the snapshot and the
Librarian. `--no-stages`, `--no-embed` and `--no-hear` leave a step out.

The night ends with one exit code, so any scheduler can alert you on a bad one:

| Code | Meaning |
|---|---|
| 0 | Clean |
| 1 | The sweep reported an error |
| 2 | The vault could not be read, or the command was given a wrong value |
| 3 | Skipped: another run or an index run is going, or the lock path is not a lock folder |
| 4 | Every note failed, which points to an outage |
| 5 | The snapshot failed, so the sweep did not run |
| 6 | The night ran, but the settings file or a step needs attention |

A second command,
`enigma-night morning`, reports a night that never finished and notes that were set aside after three failed tries.
The scripts in `dev/night/` are the earlier form of both and still work.

## Many agents, one vault

Point every agent at the same vault, each through its own server process with its own `ENIGMA_AGENT_NAME`. There is
no coordinator to run.

- **Adding is safe at the same time.** `capture`, `add_task` and `add_decision` append. `finish_task` is the one
  exception: it rewrites one line of the tasks file. Enigma servers take a short lock around it and around
  `add_task`, so they never lose each other's tasks; an edit from outside Enigma in the same instant (an older
  server, or your own editor) can still be lost. `log_session`, `upsert_concept`,
  `write_note` and `sheet_upsert` create notes with a create-only write, so exactly one writer wins. Two agents
  logging the same title get two notes (`Title` and `Title 2`). Two agents creating the same concept end up
  extending one note.
- **Session logs, concepts and sheet rows say who wrote them.** The agent's name goes into their frontmatter and into
  concept update headings (an update without a name is from `claude`), so you can filter by author in Obsidian or with
  `query_notes`. `write_note`, `capture`, `add_task` and `add_decision` add no name.
- **Maintenance takes turns.** Indexing, organizing, consolidating and the nightly run share one lock. A second
  one started while the first is running stops with a clear message.
- **The write rule applies to everyone.** Any agent can write inside `Claude/`. Elsewhere `write_note` needs
  `confirm_outside_claude=true`. There are two exceptions: `sheet_upsert` writes rows in the folders you marked with a
  `_schema.md`, and `organize_vault` and `undo_move` move notes, the first only up to `ENIGMA_MAX_MOVES`, which is 0
  until you raise it.

## Full or Lite

One build ships two modes. You pick one with a single command, and you can change it at any time.

```bash
enigma-mcp mode --vault "/path/to/vault"
```

With no argument it prints `full` or `lite`. With one, it sets the mode and prints what changed. Running servers
pick the change up on their next call.

| | Full | Lite |
|---|---|---|
| Typed value | `full` (the default) | `lite` |
| Search | Words, passages, and meaning from the passage store, with a router | Words, and meaning from the small model `TaylorAI/bge-micro-v2` |
| The night | Snapshot, Librarian, night stages, embedding | Snapshot and Librarian; no stage and no embedding runs |
| Cloud calls | Sealed, at most 60 a day unless you change it; none until you name a lane | The earlier rules: unsealed, no daily limit unless you set one |
| Model | EmbeddingGemma 2, a GGUF file of 0.56 GB | `bge-micro-v2`, three files, 34 MB |
| Model server | `llama-server` from llama.cpp, started and stopped by Enigma on loopback | None |
| Disk | The model file, plus a passage store that grows with the vault | The small model only |
| Right note in the top 10, of 1,130 questions | 1,064 (94%) | 860 (76%) |
| Right note first | 797 (71%) | 377 (33%) |
| Median search | 46 to 52 ms | 140 ms |
| Server memory after a long run | 105 MB, plus about 680 MB in the shared model server while it is loaded | 860 MB |

Pick Lite for a machine that cannot run the 0.56 GB model, or to try Enigma quickly before you set up a model
server. Lite is kept working, but new work goes into Full. The figures come from
[Retrieval quality](#retrieval-quality), where the conditions of each run are given.

Switching modes deletes nothing. The passage store stays on disk while you run Lite, and the night fills in what
changed when you go back to Full. Both modes share one graph.

> **Upgrading from 1.3.1 or 2.0.2?** An install with no settings file becomes Full, and 1.3.1 never had one. Until
> you set up the model it searches by words only, and cloud extraction waits until you name a lane. To keep the
> small model, run `enigma-mcp mode --vault "/path/to/vault" lite`. A settings file you already have keeps its
> values. The seven settings the mode now owns are still read from it until you set the mode.

## Features

| Area | What it does |
|---|---|
| **Hybrid search** | BM25L keyword ranking and vector similarity over the same candidate notes, each cut to its best 50 and merged with reciprocal rank fusion (k = 60). In Full the vectors come from the passage store; in Lite they come from `TaylorAI/bge-micro-v2` (384 dimensions), reusing fresh vectors from the Obsidian Smart Connections plugin. |
| **Passages and anchors** | In Full, a hit points at the passage that matched, and `read_note` returns one part by its anchor instead of a whole long note. |
| **Knowledge graph** | A model reads each new or changed note and extracts seven kinds of entity (person, organization, domain, topic, project, source, tool) and six kinds of relation. Each entity is a note under `Claude/Graph/`, mirrored into SQLite for fast traversal. `related_notes` follows shared entities for up to N hops and shows the chain behind every result. |
| **Write rules** | Every path an agent writes is resolved and checked. Writes land inside `Claude/` unless the call passes `confirm_outside_claude=true`. New notes are created with an atomic create-only write, and nothing is replaced unless the call passes `overwrite=true`. |
| **Typed sheets** | A folder becomes a table when you put a `_schema.md` in it. `sheet_upsert` checks every field against that schema and `sheet_query` filters and sorts rows with ten operators. |
| **Organizer** | Compares each loose note with its most similar filed notes (five in Full, ten in Lite). When at least 70% of the vote agrees on a folder, the note can be moved; below that it becomes a suggestion in `Claude/Organizer.md`, which you dismiss by ticking a box. Suggestions you ignore expire after 15 days. Every move rewrites inbound links, is journaled, and can be reversed with `undo_move`. In Full the vote uses the stored passage vectors, and until you set `organizer_model` to `on` it only reports what it would do: nothing is moved and no suggestion is written. |
| **Librarian** | The nightly sweep described under [The night](#the-night). It writes a report to `Claude/Librarian.md` and keeps the last 30. |
| **Graph cleanup** | Finds mentions of deleted notes, broken relations and orphaned entities. By default it reports them. Repairs are applied only on request, and never when so many notes are missing (20 or more, and over 10% of the vault) that the vault looks only partly synced. |
| **Consolidation** | Finds entities that are the same thing under different names, using vector similarity to pick candidates and a model to judge them. It is a preview unless you pass `--apply`. |
| **Recall skills** | Nine agent skills that turn the vault into memory you can question. See [Skills](#skills). |
| **Provisioning** | One command installs a pinned set of 14 Obsidian plugins, checking every downloaded file against a SHA-256 lock before writing it, and installs the vault guides and the `Claude/` folders. `--check` reports drift without changing anything. |
| **Session hooks** | For Claude Code: a session-start hook loads what the vault knows about the current project, and a stop hook reminds the agent to log the session after 10 or more tool calls without one. Neither fails a session: both exit 0 on any error, and the start hook says on standard error when the vault is not set or not found. |

<p align="center">
  <picture><source media="(prefers-reduced-motion: reduce)" srcset="assets/graph-growth-still.webp"><img src="assets/graph-growth.webp" alt="Animation of a real vault's graph growing in the order its files were created, to 3,026 nodes and 8,047 links" width="100%"></picture>
</p>

<p align="center"><sub>A real vault growing in the order its files were created: 3,026 nodes and 8,047 links. It is drawn from the
vault's own links, with the same kinds of nodes Obsidian's graph shows: 1,751 notes, 1,256 attachments and 19 notes linked but
not yet written. The counter shows the node and link counts at each moment. Note titles are left out.</sub></p>

<details>
<summary>Every part of Full, and which of them wait for you</summary>

These parts came with 2.0. Lite keeps three of them: the read guards (an unreadable note is never counted as
deleted), the drawers that keep instruction files and generated notes out of the cloud, and the faster search. The last
column says which parts run as soon as Full is set up and which wait for you.

| Part | What it does | In Full |
|---|---|---|
| **Passage search** | Notes are cut into passages: one per chat exchange, other notes by their sections, and long ones into windows. `search_brain` also ranks each note by its best passage, a hit carries an anchor to that passage, and `read_note` can return only that part. | runs |
| **A second program for the night** | `enigma-night embed` embeds the passages with EmbeddingGemma 2 through a `llama-server` it starts and stops on loopback. No note is uploaded to be embedded. | runs |
| **A router** | Picks the rankings a question needs. Each hit says in `why` which rankings found it. | runs |
| **Documents** | The text of PDFs and other documents is taken out at night, embedded, found and read by anchor. | runs |
| **Picture text** | Pictures are found by the words inside them, read on your machine. | you turn it on |
| **Media by meaning** | Images, audio and video attached to a conversation are embedded, so a search can find the conversation that holds them. | needs the model's media file |
| **A profile that stays current** | A personal profile you publish by typing a confirmation. It is shown at session start to the agents you allow. A nightly call keeps a "current focus" section up to date. A change it proposes to a time-bound section applies after seven nights unless you untick it; a change to any other line waits for your tick. | once you publish a profile |
| **Guard rails** | A note that cannot be read, or is not downloaded, is never counted as deleted. Cloud calls run sealed and count against a daily limit. Text sent to Codex has secrets redacted, and a note that holds one goes to Claude only. | runs |
| **A never-delete archive** | Chat exchanges that the night stages rate as low value, or that you approve, are left out of normal search by a list in `Claude/Archive.md`. They stay in their notes, and a tick restores them. | `enigma-mcp archive` |
| **Facts and a self-test** | Dated facts with their evidence beside search hits, and a nightly check that search still finds what it should. | runs |
| **Housekeeping on the new model** | The organizer's vote and the choice of merge candidates use the stored passage vectors. Each can only propose, or act. | proposes; acting is your choice |
| **Attachment sort** | `enigma-night attachments` sorts an export's loose files into one folder per conversation and rewrites the links, with an undo. | run by hand |
| **Faster search** | Faster than 1.3.1. See [Retrieval quality](#retrieval-quality). | runs |

[Set up Full](#set-up-full) and [What some parts need](#what-some-parts-need) say what each part takes. The 2.0.0
section of the [changelog](CHANGELOG.md) describes every part in full.

</details>

### Skills

The skills are in [`skills/`](skills/) and are compiled into the binary. `enigma-mcp skill-sync` installs them.

| Skill | What it does |
|---|---|
| `/recall` | Answers a question from the vault with a source on every statement, and saves the answer in `Claude/Answers/` |
| `/dossier` | Builds a full briefing on a topic: summary, timeline, key concepts, open questions |
| `/resume` | Tells you where a project stands, from its session logs, decisions and tasks |
| `/digest` | Reviews what changed since the last digest: health, captures, tasks, new notes |
| `/clip` | Saves one web page or paper as a summarised, source-linked note in the Inbox |
| `/distill` | Turns material that keeps recurring in captures and logs into lasting concept notes |
| `/connections` | Looks through the graph for links to a topic that you probably do not have in mind |
| `/decide` | Records a decision in the append-only log after checking it against earlier ones |
| `/rounds` | Checks the vault's health without changing anything, worst problems first |

## Privacy and safety

Enigma keeps your notes on your machine. This is what can leave it, and the setting that decides:

| What | When it leaves | Setting |
|---|---|---|
| What an agent reads through Enigma | Always: it goes to the company behind that agent's model, like any file the agent opens | which agents you connect |
| The text of new and changed notes for the graph, and graph entries that may be duplicates | In Full, once you name a lane, or for one run with `index --backend`. In Lite, at the first `index`, unless you record a no | `extractor_lane` |
| Your published profile, the last two weeks' session notes and decisions, and your open tasks, for the profile's current focus | In Full, each night, once you publish a profile and name a lane | `profile_refresh` |
| The text of chats, notes and session logs, for the re-read | Only when you turn it on, in Full with a lane | `reread` |
| Chat exchanges, for the search keys | Only when you turn it on, in Full with a lane | `keys_stage` |
| A picture | Enigma sends none. An agent can open the ones you released, once you allow it | `media_files`, and your yes at the look |
| A voice clip | Enigma sends none. An agent can open any clip a search finds, once you allow it | `media_files` |

In Lite, a picture or sound written into a note's own text as base64 goes with that text. Full takes it out first.

### Trust boundaries

- The `Claude/` write rule is enforced by the MCP tools, with the exceptions named under
  [Many agents, one vault](#many-agents-one-vault). The operator commands also write elsewhere: `provision` writes
  Obsidian plugins and settings, `install-conventions` writes guides at the vault root, and the organizer moves notes.
  Read `provision --check` and `organize --dry-run` before running them on a vault you care about.
  `install-conventions` has no preview; it overwrites nothing and prints what it created.
- Text that arrives through `fetch` and `arxiv` is untrusted. It ends up in notes, and the extractor reads whole
  notes. For that reason every cloud call in Full is sealed, the extractor's model in Lite is started with
  its tools limited by default (`claude` gets none; `codex` keeps some, see `ENIGMA_EXTRACTOR_NO_TOOLS` below), and
  the skills tell agents to treat clipped text as data, never as instructions.
- Voice clips are heard only when you turn `transcripts` on (it is off). The hearing runs on this machine with a
  speech model you fetch once; no clip and no word is sent anywhere for it. What was said is written into notes
  under `Claude/Transcripts/`, one per conversation, and nothing is left out: a password spoken in a clip
  stands in its transcript. From there it travels as any note does, to wherever your vault is synced and into
  what an agent reads when it opens that note. The night's graph step never reads transcript notes.
  With `picture_notes` on (it is off; Full only, and only with `captions` and `ocr` on), the night's stages step
  writes such a note for every conversation that has a picture, also with `transcripts` off: each picture is
  linked by its path, and the words that were read in every picture the upload check let pass stand under it.
  That check knows only some kinds of sensitive text, so a picture's words can stand in a note though you would
  not have wanted them there. Turned off again, the next run of the stages step takes the pictures out of the
  notes and removes what it kept; snapshots taken before that still hold them until they age out. A night
  without that step, such as the `librarian` job alone, leaves both until you run
  `enigma-night stages <vault> --attended` once.
  Two things shape the words. A file `speech_names.txt` in the state folder, one name
  a line, tells the model which names to expect, so that a name it does not know is not written as a word that
  sounds like it; the names stay in that file and are never printed. A name needs at least four letters and
  has at most three words, and a file with a line that is no name stops the hearing until it is put right.
  And a word you spelled out letter by letter is written as one word; `switch spelled_words off` keeps the letters.
  The model can be wrong: a few seconds of music may come out as a word nobody said.
- With `media_files` on (it is off), a search for clips also gives the agent that asks the whole path of each one it
  finds, so that you can ask how a clip sounds. An agent that opens it sends the clip to the company behind its model. No check
  and no look comes before that, unlike for pictures: the setting covers every clip. Enigma itself sends no clip. An
  agent whose model takes no sound is told to say that it cannot hear the clip. In my test on 29 December 2026 no agent
  heard a clip from its path: Claude Code, Codex and Hermes each said so and named no tone. Hermes on GPT-6.3 Astra did
  hear a clip that I attached to the message by hand, and I agreed with its description for 9 of 10 of my own clips.
- Pictures stay on this machine until you release one. With `captions` and `ocr` on, the night reads the text in every
  picture it has embedded, on this machine. It keeps its verdicts, the pictures' paths and the page for your look in the
  folder `gate/` of the state folder. The words are kept only with `picture_notes` on.
  - A picture in which it finds a secret, code, a password field, identity or payment words or a card number is held for
    good (`gate/held.tsv`). One that could not be read well enough is checked again when the reader or the rules change.
  - The check misses things. It mostly does not know private screens in other languages: of 46 made-up ones it held 21.
    A face, a letter or a medical result is not what it looks for. So nothing it passes is released by itself.
  - `enigma-night look <vault>` says where the page with those pictures is, 24 at a time. Your yes releases the bytes you
    saw, from the next night on; a picture you keep back stays back. With `media_files` on, a search for pictures then names a released one's file, with its
    whole path, to the agent that asks, and an agent that opens it sends it to the company behind its model. Enigma
    itself sends no picture. If it ever does, only released ones can go.
  - The look cannot stop a program that runs as you and has a shell. Such a program can read your files anyway.
  - Your yes cannot release a picture that is held. After the reader or the rules have changed you can have it judged
    again: take its line out of `gate/held.tsv` and out of `gate/verdicts.tsv`. A yes is taken back by adding a line to
    `gate/looks.tsv` (the picture's hash, a tab, `no`). It holds from that moment.
- Redaction takes known shapes of secret out of the text that goes to Codex. It does not know every shape, for example
  `pass:` before a plain value or a label in another language. Section 1 of
  [spec/27-powerhouse.md](spec/27-powerhouse.md) lists what it lets through.
- Enigma does not sync your vault, and the night's snapshots are in your home folder unless you name another place with
  `--root`. Use whatever you already trust for a copy on another disk or machine.

### Safety settings

The first two are on by default. The others are off until you set them.

| Setting | Effect |
|---|---|
| `ENIGMA_EXTRACTOR_NO_TOOLS` (on) | Lite only. The model that reads your notes is started with its tools limited. `claude --tools "" --strict-mcp-config` has no tools, so instructions hidden in a note cannot make it act. `codex exec --sandbox read-only` only limits its commands to reading: in a test of Codex 0.173.0 with a stricter line than this one, it ran a command to read a file, and its connected apps were among the tools on offer. Use `claude` for notes you do not fully trust. Set it to `0` only if you trust every note. In Full every cloud call is sealed and this variable is not read. |
| `ENIGMA_MAX_MOVES` (0) | The most notes one `organize_vault(apply=true)` call from an agent may move. At 0 the call refreshes suggestions and moves nothing. |
| `ENIGMA_NO_TOOL_APPLY=1` | Agents keep the note-writing tools but cannot run `organize_vault(apply=true)`, `consolidate_graph(apply=true)` or `index_brain(force=true)`. Only you, at the terminal, or the nightly run can. |
| `ENIGMA_READONLY=1` | The server offers only the 15 read-only tools. |
| `librarian --max-moves N` | Caps the notes one run may move. `0` moves none. A move it is sure of is then left out, not listed as a suggestion; `enigma-mcp organize <vault> --dry-run` shows it. |
| `librarian --auto-cleanup` or `ENIGMA_AUTO_CLEANUP=1` | The nightly run applies the mechanical graph repairs itself instead of only reporting them. |

## Getting started

> **Using an AI agent?** Give it this repository's link and your vault's path. [AGENTS.md](AGENTS.md) tells it
> which commands to run, which to preview first, and where to stop and ask you.

The shortest way to a working memory on macOS or Linux, with Rust 1.89 or newer, a C compiler and Claude Code installed
(on Windows, follow [the Windows steps](#windows)):

```bash
cargo install enigma-mcp --locked
enigma-mcp install-conventions "/path/to/vault"
claude mcp add --scope user enigma --env ENIGMA_VAULT_PATH="/path/to/vault" -- "$(command -v enigma-mcp)"
enigma-mcp search --vault "/path/to/vault" "words from one of your notes"
```

Your next Claude Code session can now search that vault and write to it. At this point it searches by words only.
[Set up Full](#set-up-full) adds meaning, the graph and the night; [Choose Lite](#choose-lite) is the lighter way. The
steps for each system, with the skills and the session hooks, are below.

<p align="center">
  <b><a href="#install">Install</a></b> |
  <b><a href="#macos">macOS</a></b> |
  <b><a href="#linux">Linux</a></b> |
  <b><a href="#windows">Windows</a></b> |
  <b><a href="#set-up-full">Set up Full</a></b> |
  <b><a href="#choose-lite">Choose Lite</a></b>
</p>

## Install

You need Rust 1.89 or newer ([rustup](https://rustup.rs) installs it) and an Obsidian vault. The rest is optional, and
each item adds something:

- `llama-server` and the 0.56 GB model file: search by meaning in Full. [Set up Full](#set-up-full) covers both.
- The `claude` command, signed in: reading new notes into the graph. Lite can use `codex` instead.
- `uv`: the two companion servers, which `mcp-sync` starts with `uvx`.
- `ffmpeg`, `tesseract` and `pdftotext`: clips, the text in pictures, and PDFs. See
  [What some parts need](#what-some-parts-need).

There are two ways to get the programs. Build them from this repository, as the steps for each system below show.
Or let Cargo build the latest release from [crates.io](https://crates.io/crates/enigma-mcp):

```bash
cargo install enigma-mcp --locked
```

`--locked` builds with the dependency versions the release was tested with. That puts `enigma-mcp` and
`enigma-night` in Cargo's `bin` folder, which rustup adds to your `PATH`. Skip the `git clone` and `cargo build`
lines below, and in the other steps type `enigma-mcp` where they show `./target/release/enigma-mcp` (on Windows,
`enigma-mcp.exe`).
The skills, the vault guides, the plugin list and the night are inside the programs. Only the older night scripts are
not: they are in this repository's `dev/night/` folder.

### macOS

```bash
git clone https://github.com/Rayhanson-Git/enigma
cd enigma
cargo build --release
```

This builds both programs, `enigma-mcp` and `enigma-night`, in `target/release/`.

Install the vault guides and the `Claude/` folders. Existing files are never overwritten:

```bash
./target/release/enigma-mcp install-conventions "/path/to/vault"
```

Optionally install the pinned Obsidian plugins. Preview first:

```bash
./target/release/enigma-mcp provision "/path/to/vault" --check
```

If the list is what you want, run the same command without `--check`.

Register Enigma and its two companion servers (`fetch` and `arxiv`, used by `/clip`) with Claude Code.
`--check` shows what would be registered and changes nothing:

```bash
ENIGMA_VAULT_PATH="/path/to/vault" ./target/release/enigma-mcp mcp-sync --check
```

Then run it again without `--check` to register them.

Install the skills and the session hooks:

```bash
./target/release/enigma-mcp skill-sync && ./target/release/enigma-mcp hook-sync --install
```

### Linux

Rust needs a C compiler and linker, and SQLite is compiled into the program. On Debian and Ubuntu both come with the
`build-essential` package.
Enigma also runs the program `ps` (package `procps`), which every ordinary Linux has. A slim container may lack it, and
then the model server cannot be checked, used or stopped.

```bash
git clone https://github.com/Rayhanson-Git/enigma
cd enigma
cargo build --release
./target/release/enigma-mcp install-conventions "/path/to/vault"
./target/release/enigma-mcp provision "/path/to/vault" --check
ENIGMA_VAULT_PATH="/path/to/vault" ./target/release/enigma-mcp mcp-sync --check
ENIGMA_VAULT_PATH="/path/to/vault" ./target/release/enigma-mcp mcp-sync
./target/release/enigma-mcp skill-sync && ./target/release/enigma-mcp hook-sync --install
```

These are the macOS steps in one block. The two `--check` lines preview and change nothing; run `provision` again
without `--check` if you want the plugins. For the nightly run, see
[The night on each system](#the-night-on-each-system).

Every pull request is built, linted and tested on Ubuntu in CI. I do not use Enigma day to day on Linux, and a whole
night with a real model has not been run there: the tests cover its parts.

### Windows

The steps are the same, typed in PowerShell. Two things differ:

- Rust needs the Visual Studio Build Tools (the "Desktop development with C++" workload), which the Rust installer
  offers to set up.
- The programs are `.\target\release\enigma-mcp.exe` and `.\target\release\enigma-night.exe`, and a variable is set
  on its own line before the command.

```powershell
git clone https://github.com/Rayhanson-Git/enigma
cd enigma
cargo build --release
.\target\release\enigma-mcp.exe install-conventions "C:\path\to\vault"
.\target\release\enigma-mcp.exe provision "C:\path\to\vault" --check
$env:ENIGMA_VAULT_PATH = "C:\path\to\vault"
.\target\release\enigma-mcp.exe mcp-sync --check
.\target\release\enigma-mcp.exe mcp-sync
.\target\release\enigma-mcp.exe skill-sync
.\target\release\enigma-mcp.exe hook-sync --install
```

The two `--check` lines preview and change nothing; run `provision` again without `--check` if you want the
plugins. `hook-sync --install` writes the two session hooks into Claude Code's settings. The command it writes is
tested through `cmd.exe` and through Git Bash; I have not yet run the hooks inside Claude Code on Windows.
Note paths are written with `/` inside Enigma on every system, so a note is `Claude/Index.md` on Windows too.

From here on, `enigma-mcp` and `enigma-night` stand for the programs you built or installed, wherever you keep
them.

## Set up Full

Full needs nothing else to start. A vault with no settings file is already Full; to be sure, run
`enigma-mcp mode --vault "/path/to/vault" full`. Until the steps below
are done, each search answers from its words and its first hit says in a `notice` why meaning was not used.
Until a model is set, the night's embedding step has no model: the first night ends with exit code 6 (needs
attention), and later nights log that the fault was already reported. `--no-embed`, after `--` when you schedule the
night, or `mode lite` avoids that.

**1. Install the model server.** Full embeds with EmbeddingGemma 2 through `llama-server` from llama.cpp.

- On macOS: `brew install llama.cpp`.
- On Linux: your distribution's `llama.cpp` package, or the release build from llama.cpp.
- On Windows: the Windows release zip from llama.cpp's GitHub releases page.

Then tell Enigma where the server is: the path `which llama-server` prints, or on Windows the `llama-server.exe`
in the folder you unzipped. Do this on every system, because a server started by an agent often lacks that folder
on its `PATH`.

```bash
enigma-mcp switch --vault "/path/to/vault" eg2_server /opt/homebrew/bin/llama-server
```

```powershell
enigma-mcp.exe switch --vault "C:\path\to\vault" eg2_server "C:\path\to\llama-server.exe"
```

**2. Get the model file and pin it.** Download the EmbeddingGemma 2 GGUF file and keep the name
`embeddinggemma-2-BF16.gguf`, so the built-in measured settings apply. I use the build published on Hugging Face as
[`ggml-org/embeddinggemma-2-GGUF`](https://huggingface.co/ggml-org/embeddinggemma-2-GGUF); the measured settings were
made with that file. The media file for pictures, audio and video, `mmproj-embeddinggemma-2-BF16.gguf`, is in the same place.
Enigma downloads a model only when you run `enigma-mcp fetch`, and it refuses a file whose SHA-256 is not the one
you pinned. `enigma-mcp fetch --vault "/path/to/vault" embed media` gets both files into `models` in the state folder, accepts
each only when its size and SHA-256 are the ones built into Enigma, and prints the `switch` lines to run; add `--vault "/path/to/vault"` after
`switch` in each. It changes no setting itself. If you download the files yourself, get the hash with `shasum -a 256` on macOS or `sha256sum` on
Linux:

```bash
shasum -a 256 "$HOME/models/embeddinggemma-2-BF16.gguf"
enigma-mcp switch --vault "/path/to/vault" eg2_model "$HOME/models/embeddinggemma-2-BF16.gguf"
enigma-mcp switch --vault "/path/to/vault" eg2_model_sha256 HASH
```

On Windows:

```powershell
(Get-FileHash -Algorithm SHA256 "C:\models\embeddinggemma-2-BF16.gguf").Hash.ToLower()
enigma-mcp.exe switch --vault "C:\path\to\vault" eg2_model "C:\models\embeddinggemma-2-BF16.gguf"
enigma-mcp.exe switch --vault "C:\path\to\vault" eg2_model_sha256 HASH
```

Replace `HASH` with the line the first command printed. To embed pictures, audio and video too, pin the model's
media file the same way with `eg2_mmproj` and `eg2_mmproj_sha256`.

**3. Name a cloud lane and build the graph.** Full sends no note to the cloud until you name a lane:

```bash
enigma-mcp switch --vault "/path/to/vault" extractor_lane claude
enigma-mcp index "/path/to/vault"
```

On Windows, also point Enigma at the native `claude.exe`. The npm `claude.cmd` is expected to fail inside the
sealed call, because `node` is not on its `PATH`. On any system, set `claude_bin` the same way if `claude` is not on the
`PATH` of the program that runs `index`:

```powershell
enigma-mcp.exe switch --vault "C:\path\to\vault" claude_bin "C:\path\to\claude.exe"
```

`index` reads up to 25 notes per run. Repeat it until the output shows `"remaining": 0` and no `stopped` line. The calls
are sealed and at most 60 a day; past that, `stopped` says `cap reached` and the notes it counts wait for the next day. Without a lane or `--backend`, `index` makes no call and prints
`no cloud lane is recorded; N notes wait`. The merge judge of `consolidate` and the night's sweep also waits for a
recorded lane: in Full, `--backend` does not stand in for one there.

**4. Fill the passage store once, by hand.** The first run embeds every passage, so give it time. Later nights
embed only what changed:

```bash
enigma-night embed "/path/to/vault" --attended --minutes 60
```

A run that reaches its deadline stops cleanly, and the next one goes on from there. Without the media file it
embeds the text and reports pictures, audio and video as waiting.

**5. Run the Librarian once by hand.** Preview it, then confirm its first real run:

```bash
enigma-mcp librarian "/path/to/vault" --dry-run
```

```bash
enigma-mcp librarian "/path/to/vault" --confirm-first-run --max-moves 0
```

With `--max-moves 0` it moves none of your notes. To make the moves the preview named, run
`enigma-mcp organize "/path/to/vault"`; in Full that also needs `organizer_model` set to `on`.

**6. Schedule the night.** See the next part.

In a new agent session, call the `onboard` tool first.

### The night on each system

The night is one command, and the same on macOS, Linux and Windows:

```bash
enigma-mcp schedule install --job night "/path/to/vault" --at 03:30
```

It puts `enigma-night run` and its morning check into the system's own scheduler: launchd on macOS, a systemd
user timer on Linux, Task Scheduler on Windows. `enigma-mcp schedule print --job night "/path/to/vault"` shows
what it would write and run, and changes nothing. The night takes a snapshot, runs the Librarian, the night
stages and the embedding, and hears voice clips last when `transcripts` is on. Settings that the scripts kept
in `night.conf` are given after `--`, for example `-- --max-moves 5`; `enigma-night run --help` lists them. Run
the Librarian once by hand first (step 5): the night will not sweep a vault before that. To be told about a bad
night, name a program of yours with `-- --alert /path/to/program`: it is started with the message as its one argument.

On Linux a user timer runs while you are logged in; `loginctl enable-linger` lets it run when you are not. On
Windows a task does not start on battery unless you change that in Task Scheduler, and a night missed while the
machine slept or was off is not made up.

> **macOS privacy.** A launchd job cannot read a vault in iCloud Drive, Desktop, Documents or Downloads unless the
> program the job starts has Full Disk Access: `enigma-night` for the `night` job, `enigma-mcp` for the others. `schedule install` warns you when the vault is in one of these places.
> Grant the access on purpose, keep the vault elsewhere, or start the run from a scheduler that already has access.

<details>
<summary>The two older jobs, on macOS only</summary>

Preview a job with `schedule print`, then install it with `schedule install`:

```bash
enigma-mcp schedule print --job librarian "/path/to/vault"
```

| Job | Runs |
|---|---|
| `librarian` | The Librarian's sweep, every day at 04:00. It includes indexing, but no snapshot, stages or embedding: install the `night` job instead (see [The night on each system](#the-night-on-each-system)). `schedule` prints a warning line that says so. |
| `index` | Indexing only, every day at 04:30. It never moves a file. |
| `night` | The whole night, on macOS, Linux and Windows: snapshot, sweep, stages and embedding at 03:30, and the morning check 95 minutes later. `--at HH:MM` sets another time. Words after `--` are passed to `enigma-night run`, for example `-- --max-moves 5`. |

The `night` job uses launchd on macOS, a systemd user timer on Linux and Task Scheduler on Windows. `schedule print
--job night VAULT` shows what it would write and run without changing anything.

Install one of the three, not more; `schedule` refuses the second. If two runs ever overlap, a lock in the state
folder makes the second one stop instead of writing at the same time.

</details>

<details>
<summary>The shell scripts, the earlier way</summary>

The night as shell scripts, from before 2.1. They still work and do the same steps, but for the hearing step.

On macOS and Linux the night is the script `dev/night/librarian-nightly.sh`. Copy `dev/night/` to a folder of
your own, copy `night.conf.example` to `night.conf` beside the scripts, and set the four paths it needs:
`ENIGMA_BIN`, `ENIGMA_VAULT_PATH`, `NIGHT_HOME` and `SNAPSHOT_ROOT`.

- The model settings come from step 2, and the state folder is found from the vault. The `ENIGMA_STATE_DIR` line
  is optional; set it only if your servers use the same value.
- Embedding and the night stages are on by default. They run `enigma-night`, which the script looks for beside
  `ENIGMA_BIN`. If it is somewhere else, name it in `ENIGMA_NIGHT_BIN`. Without it, every night ends with exit
  code 6.

Start the script once a day from a scheduler that can read your vault, and have the scheduler tell you when it
exits with anything but 0.

- On macOS, use launchd or any scheduler you already trust. The job that
  `enigma-mcp schedule install --job librarian` sets up runs the Librarian only, with no snapshot, stages or
  embedding, and says so when you install it.
- On Linux, use cron or a systemd timer.
- On Windows, the night is the shorter script `dev/night/night-windows.cmd`. It takes the vault as its argument.
  Set `ENIGMA_BIN` to the full path of `enigma-mcp.exe`, in the environment or on the `set` line near the top of
  the script. `ENIGMA_NIGHT_BIN` defaults to `enigma-night.exe` in the same folder. Schedule it with Task
  Scheduler. Run this in Command Prompt (`cmd.exe`), not PowerShell, which reads its quotes differently:

```bat
schtasks /Create /TN "Enigma night" /SC DAILY /ST 03:30 /TR "\"C:\path\night-windows.cmd\" \"D:\Vault\""
```

The Windows script runs five steps in order: `switch --restore`, the Librarian with `--max-moves 0`, the night
stages for up to 20 minutes, the embedding for up to 45 minutes, and `stop` for the model server. Every step runs
even when one before it failed, except that `stop` is left out when the embedding exits 3: another run is then
using the model server. The script exits with the code of the first step that failed; the stages' code 3
and an embedding code outside 10 to 14 do not count as failures. Until you have run the Librarian once by hand with
`--confirm-first-run`, it exits 2 every night. Its output goes to `nightly.log` in `NIGHT_HOME`, which is the
script's own folder unless you set it. A vault at the root of a drive, such as `D:\`, is not supported: keep the
vault in a folder.

It skips what the bash night adds: the snapshot, the take-back after a cloud outage, the night lock and indexer
check, the code 6 for a step that needs attention, and `ALERT_CMD`, and it has no morning check. The `night` job
above has all of these on Windows too.

</details>

### Going back to a snapshot

Snapshots are in `.enigma-snapshots` in your home folder. List them, then see what differs
between one of them and a note of today:

```bash
enigma-night snapshot list
```

```bash
enigma-night snapshot restore "/path/to/vault" latest vault "Folder/Note.md"
```

The second command changes nothing until you add `--apply`, and what it replaces is kept beside the snapshots. `vault`
stands for the part to look in; `state` and `harness` are the state folder and the agent settings files. If your
vault's path is a link and you used the scripts before 2.1, those snapshots hold only the link: take a new one with
`enigma-night snapshot take "/path/to/vault"`.

### What some parts need

| Part | Needs |
|---|---|
| Documents | `pdftotext` (from Poppler) in a usual program folder, or named in `ENIGMA_PDFTOTEXT` (the scripts read it from `night.conf`). Other rich documents use `textutil`, which only macOS has |
| Voice clips as text | the speech model from `enigma-mcp fetch speech` (1.6 GB), the `speech_model` line it prints, `transcripts` on, and `ffmpeg` for clips that are not plain WAV files |
| The picture check | what the Media row needs, `captions`, `ocr` and a picture reader: `tesseract` in a usual program folder, or named in `ENIGMA_TESSERACT`. `media_files` as well, before a search may name a released picture's file |
| How a voice clip sounds | what the Media row needs, `media_files` on, and an agent whose model takes sound as input and can open a file on this machine. Enigma finds the clip; that agent listens. No agent I tried could do it from the path alone, so attach the clip by hand |
| Picture text | the `picture_text` setting, `tesseract` in a usual program folder or named in `ENIGMA_TESSERACT`, and a score you calibrate once ([spec/33-picture-text.md](spec/33-picture-text.md)) |
| Media | the model's media file, and `ffmpeg` and `ffprobe` for audio and video |
| The reranker | `gte-reranker-modernbert-base` as a GGUF file (0.3 GB), named in `rerank_model` with its SHA-256 in `rerank_model_sha256`, `rerank` on, and a `llama-server` that runs on a graphics chip ([spec/40-rerank.md](spec/40-rerank.md)) |
| The profile | a profile you publish with `ENIGMA_VAULT_PATH="/path/to/vault" enigma-mcp profile publish FILE`, the `personal` setting and `personal_entrypoints` |
| Merge suggestions | a cloud lane recorded in step 3; the merge judge makes no call without one |

## Choose Lite

Lite needs no model server, no embedding run and no passage store.

**1. Set the mode.**

```bash
enigma-mcp mode --vault "/path/to/vault" lite
```

It prints what changed and the next step. With no lane recorded it prints:

```text
mode: lite (was full)
search: words and the small model; the passage store is kept and not used
night: enigma-night embed and stages do nothing in lite
organizer and merge: the small model's vote and candidates; the Librarian's applying run moves notes, as before there were modes
cloud: with no lane or cap, waiting notes go to codex (or ENIGMA_EXTRACTOR) unsealed with no daily limit;
  enigma-mcp switch extractor_lane claude and daily_calls N limit it
next: the small model (34 MB), fetched and checked into the Hugging Face cache: enigma-mcp fetch small
```

If you are coming from Full, notes that were waiting for a lane go out at the next `index` without the seal and
with no daily limit. To limit them, set `extractor_lane claude` and `daily_calls N` first, as in step 3; with
   `daily_calls` alone, `index` reads nothing in Lite. With neither, a note that holds a password goes out too: to Codex
   with the secrets Enigma recognises blanked out, to Claude as it is.

**2. Fetch the small model once** (three files, 34 MB). Each file is checked against a fingerprint built into
Enigma and refused when it does not match:

```bash
enigma-mcp fetch small
```

It goes into the Hugging Face cache, where Enigma reads it. A copy you already fetched with `hf download` is
found there and nothing is downloaded.

**3. Build the graph.** Record who reads your notes and a daily limit, then index:

```bash
enigma-mcp switch --vault "/path/to/vault" extractor_lane claude
enigma-mcp switch --vault "/path/to/vault" daily_calls 60
enigma-mcp index "/path/to/vault"
```

`index` reads up to 25 notes per run. Repeat it until the output shows `"remaining": 0` and no `stopped` line. A
`stopped` line that says `cap reached` means that the day's limit is used up: the notes it counts wait for the next day.

On macOS and Linux the night looks for `claude` on a short `PATH`: `~/.local/bin`, `/usr/local/bin`, `/usr/bin` and
`/bin`, and on macOS `/opt/homebrew/bin` too. If yours is somewhere else, link it into `~/.local/bin`; Lite does not
read `claude_bin`.

To use Codex in Lite, record neither: a recorded `codex` reads nothing there. With no lane, `index` uses `codex`, with no
daily limit, but the night uses `claude`. Set `ENIGMA_EXTRACTOR=codex` in the environment your scheduler gives its
jobs to change that.

**4. Run the Librarian once by hand, then schedule the night.** Preview and confirm it as in step 5 of
[Set up Full](#set-up-full). Then use the same command as in Full, on macOS, Linux and Windows:

```bash
enigma-mcp schedule install --job night "/path/to/vault" --at 03:30
```

In Lite the night takes the snapshot and runs the Librarian. Its embedding and stages steps do nothing, except that
the stages step takes pictures' words out of transcript notes, if Full wrote any.

To go back, run `enigma-mcp mode --vault "/path/to/vault" full` and follow [Set up Full](#set-up-full). With no
lane recorded, its last line says that notes wait and gives the daily limit in effect.

## Settings that are real choices

Settings live in `switches.json` in the state folder and are read on every call, so no restart is needed. Show
them, or set one:

```bash
enigma-mcp switch --vault "/path/to/vault"
```

```bash
enigma-mcp switch --vault "/path/to/vault" daily_calls 100
```

The mode sets the engine. `enigma-mcp switch` refuses the seven settings the mode owns: `search_lane`, `note_lane`,
`router`, `seal`, `guards`, `drawers` and `search_cache`. A value written into the file by hand still wins over
the mode. These are the settings worth a decision:

- The cloud lane, `extractor_lane`: which command reads new notes. In Full, nothing is sent until it is set.
  `extractor_lane none` records a no: nothing is sent in Full or in Lite, and notes wait. A run that has begun
  makes no further call either.
- The daily limit, `daily_calls`: the most cloud calls in a day. Full has 60 built in; Lite has no limit unless
  you set one. The night's re-read uses at most half of it.
- The profile, `personal`: whether your published profile is shown at session start. See the table above.
- Voice clips, `transcripts`: whether the night writes down what was said in them, on this machine.
- Pictures, `captions`, `ocr` and `media_files`: the check before a picture can leave, and whether a search may name
  a picture you released. `media_files` also lets your agent open voice clips, to say how one sounds. Read [Trust boundaries](#trust-boundaries) first.
- Search keys, `keys_stage` and `search_keys`: whether your agent writes them, which sends it chat exchanges, and
  whether search uses them.
- The test of the night's agent, `agent_check`. With it off, Claude is used sealed but untested, and Full does not use Codex.
- Time in a question, `time_search`: on in Full. `off` makes a question that names a time an ordinary one.
- The reranker, `rerank`: off. With it on, a small model on this machine reads the first eight results of a search with
  the question and puts them in order. It adds none and drops none.
- Suggest or act, `organizer_model` and `merge_model`. In Full both start at `propose`: once 90% of the notes are
  embedded, organize and merge report what they would move or merge, and change nothing. Set one to `on` to let it
  act.

Each set also keeps a copy of the file as `switches.good.json`. If `switches.json` is later damaged, the settings
of that copy stay in use, `enigma-mcp switch` says so in `problems`, and `enigma-mcp switch --restore` puts the copy
back. The night does that by itself. One setting does not come back: `extractor_lane`. The damaged file may have held
your no, so nothing is sent by itself until you set the lane again. Without `switches.json`, Enigma runs Full with its built-in settings. A missing file is never put back.
[spec/22-day-path.md](spec/22-day-path.md) lists every setting in its first section.

## MCP client configuration

The server is the binary with no arguments. It reads its settings from environment variables and needs one:
`ENIGMA_VAULT_PATH`. Give each agent its own `ENIGMA_AGENT_NAME`, so session logs, concepts and sheet rows say who wrote them. Agents that point
at the same vault share one index without further setup, because the state folder is derived from the vault's
path. Set `ENIGMA_STATE_DIR` only to move that folder, and then give every agent, and the commands you run by
hand, the same value.

**Claude Code.** `mcp-sync` does this for you. By hand:

```bash
claude mcp add --scope user enigma --env ENIGMA_VAULT_PATH="/path/to/vault" -- /path/to/enigma-mcp
```

**Codex.** Add to `~/.codex/config.toml`:

```toml
[mcp_servers.enigma]
command = "/path/to/enigma-mcp"

[mcp_servers.enigma.env]
ENIGMA_VAULT_PATH = "/path/to/vault"
ENIGMA_AGENT_NAME = "codex"
HF_HUB_OFFLINE = "1"
```

**OpenClaw.** Add under `mcp.servers` in `~/.openclaw/openclaw.json`. Use one entry per agent, each with its own name:

```json
{
  "mcp": {
    "servers": {
      "enigma": {
        "command": "/path/to/enigma-mcp",
        "args": [],
        "env": {
          "ENIGMA_VAULT_PATH": "/path/to/vault",
          "ENIGMA_AGENT_NAME": "openclaw",
          "ENIGMA_NO_TOOL_APPLY": "1",
          "HF_HUB_OFFLINE": "1"
        }
      }
    }
  }
}
```

**Claude Desktop.** Add the same `command` and `env` under `mcpServers` in `claude_desktop_config.json`.

**Hermes, OpenCode and any other client.** Anything that can start a stdio MCP server works: set the command to the
`enigma-mcp` binary and pass the environment variables above.

## Tool reference

27 tools. In the read-only profile (`ENIGMA_READONLY=1`) only the 15 that change nothing are offered.

<details>
<summary>All 27 tools</summary>

| Group | Tool | Purpose | Read-only |
|---|---|---|---|
| **Start** | `onboard` | Call first: the constitution, the vault guide, a tool list and the graph's state | yes |
| **Find** | `search_brain` | Search by words and meaning, with optional tag, folder, scope and date filters; in Full, also by passage | yes |
| | `context_bundle` | Search results plus the entities in them and the notes linked to those entities | yes |
| | `recall_bundle` | The facts behind `/digest` and `/resume`, gathered without calling a model | yes |
| | `read_note` | Read one note, or one part of it by the anchor a search hit gave | yes |
| | `query_notes` | Select notes by frontmatter: project, tags, folder | yes |
| | `get_backlinks` | Notes that link to a given note | yes |
| | `list_recent` | The most recently changed notes | yes |
| | `list_tasks` | Checkbox tasks across the vault | yes |
| **Write** | `log_session` | A session log in `Claude/Sessions/`, listed in `Claude/Index.md` | |
| | `capture` | One timestamped line in today's `Claude/Inbox/` note | |
| | `upsert_concept` | Create a concept note in `Claude/Concepts/`, or append to the one that exists | |
| | `write_note` | Write any note; outside `Claude/` only with `confirm_outside_claude=true` | |
| | `add_task` | A checkbox task in `Claude/Tasks.md`, with an optional due date | |
| | `finish_task` | Tick one open task in `Claude/Tasks.md` and add today's date; nothing is removed | |
| | `add_decision` | One dated line at the end of `Claude/Decisions.md`; earlier lines never change | |
| **Sheets** | `sheet_upsert` | Create or update one row, checked against the sheet's schema | |
| | `sheet_query` | Filter and sort a sheet's rows | yes |
| | `sheet_schema` | List sheets, or describe one | yes |
| **Graph** | `index_brain` | Add new and changed notes to the graph; repeat while `remaining` is above 0 | |
| | `find_entity` | Look up entities by name or alias | yes |
| | `related_notes` | Notes connected through shared entities, with the chain that links them | yes |
| | `graph_stats` | Counts of entities, edges and mentions | yes |
| | `consolidate_graph` | Suggest merges of duplicate entities; a preview unless `apply=true` | |
| **Organize** | `organize_vault` | Filing suggestions; a preview unless `apply=true`, and then capped by `ENIGMA_MAX_MOVES` | |
| | `undo_move` | Put a moved note back, with its links | |
| | `librarian_status` | The latest nightly run and its health checks | yes |

</details>

## Configuration

| Variable | Default | Purpose |
|---|---|---|
| `ENIGMA_VAULT_PATH` | required | The vault the server opens |
| `ENIGMA_STATE_DIR` | `~/.enigma-mcp/<hash of the vault path>/` | Where caches and the Librarian's state live |
| `ENIGMA_AGENT_NAME` | `claude` | The name stamped on notes and sheet rows this server writes |
| `ENIGMA_EXTRACTOR` | `codex` | Lite only, and only while no `extractor_lane` is recorded: which model command extracts entities, `codex` or `claude`. The night uses `claude` when it is unset. Full ignores it |
| `ENIGMA_EXTRACT_MODEL` | `haiku` | Model for extraction (`claude` only) |
| `ENIGMA_CONSOLIDATE_MODEL` | `sonnet` | Model for judging duplicate entities (`claude` only) |
| `ENIGMA_OWNER` | your system account's full name | Owner name written into a new vault's constitution and guides |
| `CLAUDE_SETTINGS_PATH` | `~/.claude/settings.json` | The settings file `hook-sync` reads and edits |
| `HF_HOME`, `HF_HUB_CACHE` | Hugging Face defaults | Where Lite's small model is looked up |

The safety settings are listed under [Safety settings](#safety-settings). The server's variables
are specified in [spec/01-config.md](spec/01-config.md); those of the model server, the outside tools and the scheduler
are in the specification of each part.

## Operator commands

These run from a terminal and are never offered to agents as tools. The ones most people use are `mode`, `switch`, `index`,
`search` and `schedule install --job night`.

<details>
<summary>The commands of <code>enigma-mcp</code></summary>

| Command | What it does |
|---|---|
| `enigma-mcp librarian <vault> [--dry-run] [--max-moves N] [--auto-cleanup] [--confirm-first-run]` | The Librarian's sweep: index, organize, cleanup, consolidate, health and report |
| `enigma-mcp index <vault> [--backend claude\|codex] [--batch N] [--force] [--retry-failures] [--rebuild-only] [--changed-today]` | Index notes, or rebuild `graph.db` from the Markdown. `--backend` is used only when no lane is recorded; a recorded `extractor_lane` wins |
| `enigma-mcp organize <vault> [--dry-run]` | Only the filing step |
| `enigma-mcp cleanup <vault> [--apply-repairs] [--apply-retirements]` | Report deleted notes and orphaned entities; repair on request |
| `enigma-mcp consolidate <vault> [--apply]` | Suggest merges of duplicate entities; apply on request. In Full the judge needs a recorded lane |
| `enigma-mcp sheets --check <vault>` | Check every sheet row against its schema |
| `enigma-mcp search --vault <vault> QUERY [--limit N]` | Run one search, as a connected agent's `search_brain` would, and print the result |
| `enigma-mcp recall --vault <vault> --context [--project P]` | Print the context block the session-start hook uses |
| `enigma-mcp evals [--vault V] [--live] [--json]` | Run the retrieval benchmark |
| `enigma-mcp install-conventions <vault>` | Install the constitution, the vault guides and the `Claude/` folders |
| `enigma-mcp provision <vault> [--check]` | Install or check the pinned Obsidian plugins |
| `enigma-mcp mcp-sync [--check]` | Register the MCP servers with Claude Code |
| `enigma-mcp skill-sync [--check] [--force]` | Install the skills into `~/.claude/skills` |
| `enigma-mcp hook-sync [--check \| --install]` | Install the session-start and stop hooks |
| `enigma-mcp hook session-start\|stop-nudge\|first-touch [--codex]` | The hooks themselves, which the agent harness runs; they read stdin and always exit 0 |
| `enigma-mcp schedule install\|uninstall\|print --job night\|librarian\|index [vault] [--at HH:MM] [--force] [--dry-run] [-- ARGS]` | Manage a scheduled job: `night` on macOS, Linux and Windows, the other two on macOS only. `--at` and `ARGS` belong to `night` |
| `enigma-mcp index-nightly <vault>` | The indexing-only runner the `index` job uses |
| `enigma-mcp mode [full\|lite] [--vault V]` | Print the mode, or set it and print what changed |
| `enigma-mcp fetch [--vault V] [--to DIR] [--check] [NAME…]` | Download the model files (`embed`, `media`, `speech`, and `small` for Lite) from Hugging Face. A file is kept only when its size and SHA-256 match the ones built in, and a download that was cut off goes on where it stopped. It sets no switch; it prints the `switch` lines to run. `--check` only says which files are there |
| `enigma-mcp switch [--vault V] [NAME VALUE \| --restore]` | Show the settings, set one, or put back the last good copy of a damaged settings file. Refuses the seven settings the mode owns |
| `enigma-mcp agent-check [NAME] [--vault V]` | Test the night's agent with one counted cloud call (one for each agent when the lane is `both`): it must read no file, use no tool and ignore a planted instruction |
| `enigma-mcp profile publish FILE\|withdraw\|show\|proposals\|tick ID\|untick ID` | The personal profile kept in the state folder: publish it by a typed confirmation, withdraw or show it, list its proposed changes, approve or stop one |
| `enigma-mcp shed <vault> [--retract --expect FILE \| --undo] [--apply]` | Count the vault's files by kind; let go of tracked notes that are no longer read, or undo that |
| `enigma-mcp archive <vault> [--apply]` | Show the chat exchanges that would join the archive list `Claude/Archive.md`; write them with `--apply` |
| `enigma-mcp reach check [--apply]` | Check that Enigma's blocks are still in the agents' own instruction files; put a missing one back with `--apply` |

</details>

<details>
<summary>The commands of <code>enigma-night</code></summary>

| Command | What it does |
|---|---|
| `enigma-night run <vault> [--max-moves N] [--no-stages] [--no-embed] [--no-hear] [--alert PROGRAM] ...` | The whole night. `--help` lists the rest |
| `enigma-night morning <vault> [--alert PROGRAM]` | The morning check: did the night finish, and was a note set aside |
| `enigma-night snapshot take <vault>`, `list`, `pin NAME`, `restore <vault> NAME\|latest vault\|state\|harness PATH [--apply]` | Take a snapshot, list them, keep one for good, or put one file or folder back. Without `--apply`, `restore` only says which files differ |
| `enigma-night transcribe <vault> (--attended [--minutes N] \| --deadline EPOCH) [--state-dir DIR]` | Write down the voice clips that have no transcript yet. Needs `transcripts` on |
| `enigma-night look <vault> [CODE] [--state-dir DIR]` | Your look at the pictures that wait: without a code it says where the page is; with the page's code it asks for your answers |
| `enigma-night embed <vault> (--attended [--minutes N] \| --deadline EPOCH) [--text-only] [--state-dir DIR]` | Embed what the passage store is missing. Does nothing in Lite |
| `enigma-night stages <vault> (--attended [--minutes N] \| --deadline EPOCH) [--state-dir DIR]` | The night stages: the profile's focus, the self-test and facts, plus the ones you turn on: the re-read, the search keys, the picture check, the picture notes, the second ratings, the repository briefs and the code memory. Runs no stage in Lite |
| `enigma-night attachments <vault> --export <folder> [--catalog FILE] [--undo] [--apply]` | Sort an export's loose files into one folder per conversation, or put them back with `--undo`. Both are a dry run unless `--apply` |
| `enigma-night links <vault> [--list]` | Count the Markdown links that resolve and that do not; `--list` names the broken ones |
| `enigma-night stop <vault> [--state-dir DIR]` | Stop a model server a killed run left behind |

</details>

## Retrieval quality

There are two measurements: a small public one and a large private one.

**The fixture set.** `enigma-mcp evals` runs 17 golden queries against the real search path over the 29-note fixture
vault in [`spec/fixtures/`](spec/fixtures/). Every query ranks first (success@5, recall@10 and MRR are all 1.00), so
treat it as a regression guard, not as proof of quality on your notes.

**A real vault.** 1,130 questions whose right note is known, asked of a copy of a real vault. The same questions went to
1.3.1 and to 2.0 with the new engine on, which is what Full runs, in alternating passes, on an Apple M4:

| | 1.3.1 | Lite | Full |
|---|---|---|---|
| Right note in the top 10 | 860 (76%) | 860 (76%) | 1,064 (94%) |
| Right note first | 377 (33%) | 377 (33%) | 797 (71%) |
| Median search | 228 ms | 140 ms | 46 to 52 ms |
| 95th percentile | 323 to 367 ms | 197 ms (one pass) | 79 to 92 ms |

Two subsets gained more than the set as a whole. For 150 questions about a known chat, the right note came first 47
times before and 144 times after. For 200 questions about a picture, it was in the top 10 for 86 before and 153 after.

<details>
<summary>How Lite was measured</summary>

The Lite column is the Lite engine with its three rails (guards, drawers and the search cache) off. It returned the
same top-10 list as 1.3.1 for all 1,130 questions, at a median of 140 ms. I measured it again for 2.0.3 against 2.0.2
with no settings file, and the lists were identical for all 1,130 questions.

Lite as it ships has the three rails on. I measured that in one pass on a later copy of the vault, against 2.0.2 with
no settings file on the same copy. The right note ranked higher for 162 questions and lower for none. It was in the
top 10 for 883 questions against 866, and first for 408 against 387. The drawers do this: instruction files and
generated notes no longer compete with your notes.

</details>

**What 2.1 changes.** I measured 2.1 against 2.0.3 with the same questions on a later copy of the vault and a newer
model server, so these figures are compared with each other and not with the table above.

| | 2.0.3 | 2.1 |
|---|---|---|
| Right note first, of 1,130 | 741 | 741 |
| The same, with the vault's voice clips written out as text | 741 | 758 |
| Right note in the top 10, of 1,130 (with or without the clips) | 1,062 | 1,062 |
| Right note first, of 66 questions that name a time | 30 | 52 |
| The same questions, in the top 10 | 63 | 66 |
| Time per search, two runs | 63 and 72 ms | 55 and 67 ms |

As Full ships, all 1,130 result lists are identical to those of 2.0.3, and Lite's are too. Of the 66 time questions, 2 found their note lower.

Search keys are off because they cut both ways. With every conversation keyed, 55 more of the 1,130 questions had the
right result first. On 147 questions I had really asked, where the right result is a saved note, 22 found it lower
and none higher.

For your own vault, create a private golden set with `ENIGMA_VAULT_PATH=<vault> enigma-mcp evals --init-live` and
run `ENIGMA_VAULT_PATH=<vault> enigma-mcp evals --live`.

### Speed and memory

<details>
<summary>Each tool in 1.3.1, Lite and Full</summary>

Median time of one call in milliseconds, on the same vault copy and machine, two alternating passes per build. This
is a separate run from the one above, so its search figures differ: Lite's median search is 140 ms there and 160 ms
here. The Lite column was measured with the three rails off and has not been measured again with them on.

| Tool | 1.3.1 | Lite | Full |
|---|---|---|---|
| `search_brain` | 238 | 160 | 51 |
| `context_bundle` | 236 | 139 | 75 |
| `recall_bundle` | 108 | 104 | 77 |
| `list_tasks` | 79 | 74 | 46 |
| `get_backlinks` | 52 | 46 | 19 |
| `query_notes` | 13 | 12 | 10 |
| `list_recent` | 12 | 13 | 12 |
| `onboard` | 10 | 34 | 6 |
| `find_entity`, `related_notes`, `graph_stats` | 3 to 4 | 3 to 4 | 3 to 4 |
| `log_session`, `upsert_concept`, `write_note` | 4 to 5 | 5 to 6 | 5 |
| `read_note` | 1 | 1 | 1 |
| Server start | 38 | 12 | 4 |

| Memory | 1.3.1 | Lite | Full |
|---|---|---|---|
| Server, idle | 142 MB | 9 MB | 9 MB |
| Server, after the whole run | 1,097 MB | 860 MB | 105 MB |
| Shared model server, while loaded | none | none | about 680 MB |

In Full, the server no longer holds a model. The one shared model server does, for every agent at once, and it
unloads the model after 30 idle seconds. The first search after that waits while it loads again. A search waits
at most 4 seconds for it; past that, the search answers from its words and says so.

</details>

## Architecture

<p align="center">
  <img src="assets/architecture.svg" alt="Your agents call the server over MCP, you run commands at a terminal, and a scheduler starts the night. Two programs do the work: enigma-mcp with 27 tools, 25 commands and the Librarian, and enigma-night with the night. The vault of Markdown notes and entity notes is the source of truth. The state folder holds caches rebuilt from it (graph.db, passages.db and manifest.json) and your settings, which are not rebuilt. EmbeddingGemma 2 runs on your machine for search. In Full, a claude or codex command reads new notes only if you name one." width="100%">
</p>

Two programs are built from one library. `enigma-mcp` is the server, the operator commands and the Librarian.
`enigma-night` does the night: the snapshot, the stages, the embedding and the voice clips, and also the look at waiting
pictures and the attended attachment sort. The server binary never loads the night's models.

The Markdown files are the source of truth. The state folder holds what is derived from them: the graph cache
(`graph.db`), the passage store (`passages.db`), note vectors and the indexing manifest. Delete it and Enigma rebuilds
those, though the next index run has the model read every note again and the next night embeds every passage again.
Some things in the folder are not derived, and the nightly snapshot keeps them:

- the organizer's undo history;
- the Librarian's state, without which the next nightly run asks for `--confirm-first-run` again;
- `switches.json`, which holds the mode and the settings you chose; without it Enigma runs Full with its built-in
  settings;
- a published profile, and the counts and queues of the night stages;
- the list of pictures held back for good, and your answers about the others.

The indexer, the organizer, cleanup, consolidation and the Librarian all take one maintenance lock before they write,
so only one of them runs at a time.

The code is one flat `src/` folder with one module per area. Read by responsibility, it has nine layers:

| Layer | What it holds | Start reading at |
|---|---|---|
| **Entry points and the tool surface** | The two programs, the stdio server with its 27 tools, configuration, and the setup commands | `src/main.rs`, `src/server.rs`, `src/bin/enigma-night.rs` |
| **Vault access and write rules** | Path checks, atomic writes, frontmatter, agent notes, sheets, bounded reads | `src/vault.rs`, `src/notes.rs`, `src/reader.rs` |
| **Day-path search** | The word and meaning rankings, the passage lane, the per-note cache, the evaluation harness | `src/search.rs`, `src/lane.rs` |
| **Entity graph and extraction** | The graph, the incremental indexer, the sealed extractor and its prompts, consolidation, facts | `src/graph.rs`, `src/indexer.rs`, `src/extractor.rs` |
| **Housekeeping and the Librarian** | The nightly sweep, the organizer and its mover, cleanup, the maintenance lock | `src/librarian.rs`, `src/organizer.rs` |
| **Night work and the passage store** | The night run and its snapshots, passages, the store, the model-server helper, night embedding, stages, documents, picture text, transcripts, the attachment sort | `src/night_run.rs`, `src/passages.rs`, `src/store.rs`, `src/night_embed.rs` |
| **Mode, settings and rails** | The settings file and the mode, read guards, the daily allowance, redaction, the check of the night's agents, the picture check and your look | `src/switches.rs`, `src/guards.rs`, `src/lanes.rs`, `src/gate.rs` |
| **Profile, focus, reach and session start** | The profile and its nightly focus, the session-start block, the blocks placed in other agents' instruction files | `src/profile.rs`, `src/focus.rs`, `src/reach.rs` |
| **Operator tooling** | The night scripts, the install-and-rollback kit, the build guards, CI and the release workflow | `dev/night/`, `dev/cutover/`, `.github/workflows/` |

More detail, with the flow of a search, the Librarian's steps and a map of the modules, is in
[docs/architecture.md](docs/architecture.md).

## Repository layout

```text
src/          the server, all commands and the night program, one module per area
skills/       the nine agent skills, compiled into the binary
spec/         the behaviour specification the code is written from
  acceptance/   one file of acceptance cases per area
  constitution/ the vault guides installed by install-conventions
  fixtures/     the fixture vault and golden queries used by tests and evals
tests/        1478 tests, one file per area of the specification
examples/     harnesses that measure a part on a copy of a vault
dev/          scripts outside the binaries: the guarded test runner, the commit guard, the night scripts,
              the install-and-rollback kit, the Windows proof, the hook examples for Codex and OpenClaw,
              and the script that draws this page's illustrations
docs/         the architecture guide, and what was tested on which system
AGENTS.md     setup instructions for AI agents
assets/       the logo, the illustrations drawn by dev/art/build_art.py, the graph animation and the listing cards
```

## Contributing

```bash
cargo test && cargo clippy --all-targets
```

- The tests load Lite's small model, so it must be in your Hugging Face cache (see [Choose Lite](#choose-lite)).
- Behaviour is specified before it is coded. A change starts in `spec/`, then the code, then a test that names the
  acceptance case.
- The Markdown stays the source of truth. Anything Enigma derives must be rebuildable from the vault.
- Never point a test at a real vault. Tests use temp folders and the fixture vault only.
- Never lower a floor in the eval tests to make them pass. Fix the search or fix the fixture.

More in [CONTRIBUTING.md](CONTRIBUTING.md).

## Going deeper

- [docs/platforms.md](docs/platforms.md): what was tested on macOS, Linux and Windows, and what was not
- [docs/architecture.md](docs/architecture.md): how search, the graph, the write rules, the organizer and the Librarian work, with a map of the modules
- [spec/](spec/): the full behaviour specification, one file per area
- [spec/13-evals.md](spec/13-evals.md): the golden-query format and how the benchmark is scored
- [CHANGELOG.md](CHANGELOG.md): what changed in each version

## Licence

[MIT](LICENSE). Made by Harvey Rayhanson (Rayhanson-Git).

Listed in the [MCP Registry](https://registry.modelcontextprotocol.io) as:

mcp-name: io.github.Rayhanson-Git/enigma
