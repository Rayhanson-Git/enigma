# Architecture

This page explains how Enigma MCP is put together. The exact behaviour of every part is in [`spec/`](../spec/);
this is the overview.

<p align="center">
  <img src="../assets/architecture.svg" alt="Your agents call the server over MCP, you run commands at a terminal, and a scheduler starts the night. Two programs do the work: enigma-mcp with 27 tools, 25 commands and the Librarian, and enigma-night with the night. The vault of Markdown notes and entity notes is the source of truth. The state folder holds caches rebuilt from it (graph.db, passages.db and manifest.json) and your settings, which are not rebuilt. EmbeddingGemma 2 runs on your machine for search. In Full, a claude or codex command reads new notes only if you name one." width="100%">
</p>

Enigma runs in one of two modes. Full is the default; Lite runs the earlier engine. The module-level picture below
shows the engine Lite runs, which Full builds on. What Full adds is described [further down](#what-full-adds).

```mermaid
%%{init: {"theme": "base", "flowchart": {"curve": "basis"}, "themeVariables": {"primaryColor": "#101A3E", "primaryTextColor": "#F2F5FF", "primaryBorderColor": "#6FA0FF", "lineColor": "#7C9BEA", "clusterBkg": "#070B22", "clusterBorder": "#3D6BE0", "titleColor": "#C9D6FF", "edgeLabelBackground": "#070B22", "tertiaryTextColor": "#E6ECFF"}}}%%
flowchart TB
  subgraph callers["Who calls it"]
    agents["Agents<br/>Claude Code, Codex, Hermes, OpenClaw,<br/>OpenCode, any MCP client"]
    you["You<br/>at a terminal"]
    cron["Scheduler<br/>once a night"]
    web["fetch and arxiv servers<br/>text from the web, untrusted"]
  end

  subgraph bin["enigma-mcp, one Rust binary"]
    server["MCP server<br/>27 tools over stdio"]
    cli["25 commands"]
    lib["Librarian<br/>the nightly run"]
    subgraph core["Modules"]
      notes["Notes and tasks<br/>notes.rs"]
      sheets["Typed sheets<br/>sheets.rs"]
      vault["Write rules<br/>vault.rs"]
      search["Hybrid search<br/>search.rs"]
      gr["Graph<br/>graph.rs"]
      indexer["Indexer<br/>indexer.rs"]
      extract["Extractor<br/>extractor.rs"]
      org["Organizer and mover<br/>organizer.rs, mover.rs"]
      clean["Cleanup and consolidation<br/>cleanup.rs, consolidate.rs"]
    end
  end

  subgraph truth["The vault: source of truth"]
    md[("Markdown notes")]
    gnotes[("Claude/Graph/<br/>one note per entity")]
    sc[("Smart Connections vectors<br/>.smart-env/")]
  end

  subgraph state["State folder: rebuildable"]
    vec[("Note and entity vectors")]
    db[("graph.db")]
    man[("manifest.json")]
    jr[("Organizer journal")]
    ls[("Librarian state")]
  end

  subgraph models["Models"]
    emb["bge-micro-v2<br/>local embeddings"]
    llm["claude or codex command<br/>tools limited"]
  end

  agents -->|MCP over stdio| server
  you --> cli
  cron --> lib
  web -.->|"clipped into notes by /clip"| md

  server --> notes
  server --> sheets
  server --> search
  server --> gr
  server -->|index_brain| indexer
  server -->|organize_vault, undo_move| org
  server -->|consolidate_graph| clean
  cli --> lib
  cli --> indexer
  cli --> org
  cli --> clean
  lib -->|"1 index"| indexer
  lib -->|"2 organize"| org
  lib -->|"4 cleanup, 5 consolidate"| clean
  lib -->|"7 report"| vault
  lib --> ls

  notes --> vault
  sheets --> vault
  vault -->|"inside Claude/, or confirmed"| md
  search -->|read| md
  search --> sc
  search --> vec
  search --> emb
  indexer --> extract
  extract --> llm
  indexer --> gr
  indexer --> man
  gr --> gnotes
  gr --> db
  org --> vec
  org -->|"move and rewrite links"| md
  org --> jr
  clean --> gr
  clean --> extract


  class agents,you,cron outside
  class web warn
  class server,cli,lib entry
  class notes,sheets,vault,search,gr,indexer,extract,org,clean part
  class md,gnotes,sc source
  class vec,db,man,jr,ls store
  class emb,llm model
  style callers fill:#0E1018,stroke:#8A8780,stroke-width:1px
  style bin fill:#070B22,stroke:#3D6BE0,stroke-width:2px
  style core fill:#0B1233,stroke:#25315F,stroke-dasharray:4 4
  style truth fill:#07201A,stroke:#3E8F6A,stroke-width:1.5px
  style state fill:#06202A,stroke:#2E93A8,stroke-dasharray:4 4
  style models fill:#140F33,stroke:#6D58C9
  classDef outside fill:#1B1D26,stroke:#C9C4B9,stroke-width:1.5px,color:#F4F2EC
  classDef warn fill:#2A1014,stroke:#F0635B,stroke-width:1.5px,stroke-dasharray:5 3,color:#FFE3E0
  classDef entry fill:#2447C4,stroke:#A9C4FF,stroke-width:2px,color:#FFFFFF
  classDef part fill:#101A3E,stroke:#6FA0FF,stroke-width:1.5px,color:#E6ECFF
  classDef lane fill:#1A2F7A,stroke:#8FB4FF,stroke-width:2px,color:#F2F5FF
  classDef ask fill:#0B1130,stroke:#8FA3D6,stroke-width:1.5px,stroke-dasharray:5 3,color:#E6ECFF
  classDef source fill:#12402C,stroke:#5EC28F,stroke-width:1.5px,color:#E6FFF2
  classDef store fill:#0A3440,stroke:#5ED0E6,stroke-width:1.5px,color:#E3FBFF
  classDef model fill:#241A52,stroke:#A78BFA,stroke-width:1.5px,color:#EFE9FF
  classDef good fill:#12402C,stroke:#5EC28F,stroke-width:2px,color:#E6FFF2
  classDef stop fill:#4A1014,stroke:#F0635B,stroke-width:2px,color:#FFE3E0
  linkStyle default stroke:#7C9BEA,stroke-width:1.5px
```

The diagrams on this page show the engine Lite runs. What Full adds is in [What Full adds](#what-full-adds).

## One rule: the notes are the truth

Everything Enigma knows is in the vault as Markdown. Search indexes, vectors and the graph database are derived
from the notes and live in a separate state folder. If that folder is lost, Enigma rebuilds them. Three things
cannot be rebuilt: the organizer's undo history, the suggestions you dismissed, and your settings in
`switches.json`. After a loss the Librarian asks for a confirmed first run again. Nothing in the folder needs to be synced.

| File in the state folder | What it holds | Rebuilt by |
|---|---|---|
| `graph.db` | SQLite mirror of the entity notes, for fast traversal | `enigma-mcp index <vault> --rebuild-only` |
| `fallback_embeddings.json` | One vector per note, keyed by path and content hash | the next search |
| `entity_vectors.json` | One vector per entity, used to find duplicate candidates | the next consolidation |
| `manifest.json` | Which notes were indexed, by content hash, and any failures | the next index run |
| `librarian_state.json` | The last nightly run and its health checks | the next nightly run |
| `organizer_journal.jsonl` | Every move the organizer made, for `undo_move` | not rebuildable: it is the undo history |
| `organizer_suggestions.json` | Open and dismissed filing suggestions | the open ones by the next organize run; the dismissed ones not at all |
| `eval_history.jsonl` | Past benchmark results | optional |
| `caretaker.lock` | The lock that makes maintenance runs take turns | created on demand |
| `tasks.lock` | The lock that lets one server at a time add or finish a task | created on demand |
| `switches.json` | The mode, `full` or `lite`, and the settings the owner chose | not rebuildable: it holds the owner's choices; without it Enigma runs Full with its built-in settings |
| `passages.db` | The passage store of Full: the night's passages and their EmbeddingGemma 2 vectors | `enigma-night embed`, over the next nights; search keys, when that stage is on, by the night's cloud stage again |

Full keeps more files here. `spec/16-file-formats.md` §1 and the specification
of each part list them.

## Search

```mermaid
%%{init: {"theme": "base", "flowchart": {"curve": "basis"}, "themeVariables": {"primaryColor": "#101A3E", "primaryTextColor": "#F2F5FF", "primaryBorderColor": "#6FA0FF", "lineColor": "#7C9BEA", "clusterBkg": "#070B22", "clusterBorder": "#3D6BE0", "titleColor": "#C9D6FF", "edgeLabelBackground": "#070B22", "tertiaryTextColor": "#E6ECFF"}}}%%
flowchart LR
  q(["search_brain<br/>query, tags, folder, limit"]) --> walk["Walk the vault<br/>skip .obsidian, .trash, .git"]
  walk --> filt{"Tags or folder given?"}
  filt -->|yes| some["Keep the matching notes"]
  filt -->|no| every["Keep every note"]
  some --> cand["Candidate notes"]
  every --> cand

  cand --> bm["Keyword ranking<br/>BM25L: k1 1.5, b 0.75, delta 0.5<br/>best 50"]
  cand --> have{"A vector for each note?"}
  have -->|"Smart Connections vector<br/>newer than the note"| reuse1["Use it"]
  have -->|"cached with the<br/>same content hash"| reuse2["Use the cache"]
  have -->|otherwise| embed["Embed now with bge-micro-v2<br/>and save to the cache"]
  reuse1 --> cos["Meaning ranking<br/>cosine with the query vector<br/>best 50"]
  reuse2 --> cos
  embed --> cos

  bm --> any{"Any keyword hits?"}
  any -->|no| substr["Substring ranking<br/>title or a line contains the query<br/>best 50"]
  any -->|yes| rrf
  substr -.-> rrf
  cos --> rrf["Rank fusion<br/>score = sum of 1 / (60 + rank)"]
  rrf --> cut["Keep the first limit results"]
  cut --> ex["Add an excerpt<br/>title match, matching line,<br/>or first line"]
  ex --> out(["path + excerpt"])

  class q,rrf entry
  class out good
  class filt,have,any ask
  class walk,some,every,cand,cut,ex part
  class bm,cos,substr lane
  class reuse1,reuse2 store
  class embed model
  classDef outside fill:#1B1D26,stroke:#C9C4B9,stroke-width:1.5px,color:#F4F2EC
  classDef warn fill:#2A1014,stroke:#F0635B,stroke-width:1.5px,stroke-dasharray:5 3,color:#FFE3E0
  classDef entry fill:#2447C4,stroke:#A9C4FF,stroke-width:2px,color:#FFFFFF
  classDef part fill:#101A3E,stroke:#6FA0FF,stroke-width:1.5px,color:#E6ECFF
  classDef lane fill:#1A2F7A,stroke:#8FB4FF,stroke-width:2px,color:#F2F5FF
  classDef ask fill:#0B1130,stroke:#8FA3D6,stroke-width:1.5px,stroke-dasharray:5 3,color:#E6ECFF
  classDef source fill:#12402C,stroke:#5EC28F,stroke-width:1.5px,color:#E6FFF2
  classDef store fill:#0A3440,stroke:#5ED0E6,stroke-width:1.5px,color:#E3FBFF
  classDef model fill:#241A52,stroke:#A78BFA,stroke-width:1.5px,color:#EFE9FF
  classDef good fill:#12402C,stroke:#5EC28F,stroke-width:2px,color:#E6FFF2
  classDef stop fill:#4A1014,stroke:#F0635B,stroke-width:2px,color:#FFE3E0
  linkStyle default stroke:#7C9BEA,stroke-width:1.5px
```

1. **Candidates.** Every note in the vault, or the subset matching the tag and folder filters.
2. **Keyword ranking.** BM25L over lower-cased ASCII letter and digit tokens. The best 50 are kept.
3. **Meaning ranking.** Cosine similarity between the query vector and each note's vector. The best 50 are kept.
   A note's vector comes from the Smart Connections plugin if that vector is newer than the note, otherwise from
   Enigma's own cache, otherwise it is computed now. Both use `TaylorAI/bge-micro-v2`, so vectors are comparable.
4. **Fusion.** Reciprocal rank fusion with k = 60: a note's score is the sum of `1 / (60 + rank)` over the rankings
   it appears in. Entity notes, generated notes and instruction files count half.
5. **Fallback.** If the keyword ranking is empty, a plain substring match is added as a third ranking.
6. **Excerpt.** `(title match)` when the title contains the query, else the first line containing it, else the note's
   first non-empty line.

Notes are embedded whole and cut at 512 tokens, so a long note is represented by its beginning.

That is search in Lite. In Full, a passage ranking is fused with the others: the night cuts each note into
passages and embeds them with EmbeddingGemma 2, and a note is ranked by its best passage against the query,
embedded by the same model. The meaning ranking also comes from those stored passages, and `bge-micro-v2` is
never asked.

## The graph

`index` sends each new or changed note to a model command (`claude -p` or `codex exec`) with a fixed prompt and
reads back JSON: entities and relations. Each entity becomes a Markdown note under `Claude/Graph/<Type>/`, with
its aliases, a summary, the notes that mention it and its relations. `graph.db` mirrors those notes.

- Entity types: person, organization, domain, topic, project, source, tool.
- Relation types: mentions, works_at, part_of, operates_in, about, related_to.
- The run processes 25 notes at a time and keeps a manifest of content hashes, so unchanged notes are skipped.
- A note that fails (unreadable, model error, bad reply) is recorded and retried on later runs, up to 3 attempts.
  One bad note never stops a run.
- The model's tools are limited by default, because note text can contain text from the web: `claude` has none, and
  `codex` is held to a read-only sandbox and can still read files. In Full every call is sealed instead; see
  [What Full adds](#what-full-adds).

## Write rules

All agent writes go through one layer (`src/vault.rs`):

- The path is resolved, following symlinks, and must stay inside the vault.
- A target outside `Claude/` is refused unless the call passes `confirm_outside_claude=true`.
- A new note is written to a temp file, synced to disk, then published with a hard link, which fails if the name
  is taken. So two writers can never both create the same note. On file systems without hard links an exclusive
  create is used instead.
- Replacing a note needs `overwrite=true` and is done with an atomic rename.

## Organizer

For each candidate note the organizer takes its 10 most similar filed notes and lets them vote, weighted by
similarity, for their top-level folder. If the winning folder has at least 70% of the vote and differs from where
the note is, the note may be moved. A less certain vote becomes a suggestion in
`Claude/Organizer.md` when the note is in no folder yet; a note that is already filed stays where it is.

A move renames the file, rewrites every link that points at it, updates the manifest and appends to the journal.
If any step fails, the files already changed are restored. Notes under `Claude/` and rows of sheets are never moved.

## The Librarian

```mermaid
%%{init: {"theme": "base", "flowchart": {"curve": "basis"}, "themeVariables": {"primaryColor": "#101A3E", "primaryTextColor": "#F2F5FF", "primaryBorderColor": "#6FA0FF", "lineColor": "#7C9BEA", "clusterBkg": "#070B22", "clusterBorder": "#3D6BE0", "titleColor": "#C9D6FF", "edgeLabelBackground": "#070B22", "tertiaryTextColor": "#E6ECFF"}}}%%
flowchart LR
  start(["enigma-mcp librarian"]) --> first{"Has this vault<br/>ever had a run?"}
  first -->|"no, and no<br/>--confirm-first-run"| refuse["Stop: do a --dry-run first"]
  first -->|yes| lk{"Maintenance lock free?"}
  lk -->|no| busy["Stop: another run is writing"]
  lk -->|yes| s1

  subgraph steps["Seven steps; a failed step is recorded and the next still runs"]
    s1["1 Index<br/>25 notes per round,<br/>up to 40 rounds"] --> s2["2 Organize<br/>move up to --max-moves,<br/>suggest the unsure ones"]
    s2 --> s3["3 Cache<br/>rebuild graph.db<br/>if anything changed"]
    s3 --> s4["4 Cleanup<br/>report repairs; apply<br/>with --auto-cleanup"]
    s4 --> s5["5 Consolidate<br/>propose merges,<br/>never apply"]
    s5 --> s6["6 Health<br/>stale vectors, drift,<br/>orphans, cache"]
    s6 --> s7["7 Report<br/>Claude/Librarian.md,<br/>last 30 kept"]
  end

  s7 --> done{"Did any step fail?"}
  done -->|no| ok(["exit 0"])
  done -->|yes| bad(["exit 1, so the<br/>scheduler can alert"])

  class start entry
  class ok good
  class first,lk,done ask
  class s1,s2,s3,s4,s5,s6,s7 lane
  class refuse,busy,bad stop
  style steps fill:#070B22,stroke:#3D6BE0,stroke-dasharray:4 4
  classDef outside fill:#1B1D26,stroke:#C9C4B9,stroke-width:1.5px,color:#F4F2EC
  classDef warn fill:#2A1014,stroke:#F0635B,stroke-width:1.5px,stroke-dasharray:5 3,color:#FFE3E0
  classDef entry fill:#2447C4,stroke:#A9C4FF,stroke-width:2px,color:#FFFFFF
  classDef part fill:#101A3E,stroke:#6FA0FF,stroke-width:1.5px,color:#E6ECFF
  classDef lane fill:#1A2F7A,stroke:#8FB4FF,stroke-width:2px,color:#F2F5FF
  classDef ask fill:#0B1130,stroke:#8FA3D6,stroke-width:1.5px,stroke-dasharray:5 3,color:#E6ECFF
  classDef source fill:#12402C,stroke:#5EC28F,stroke-width:1.5px,color:#E6FFF2
  classDef store fill:#0A3440,stroke:#5ED0E6,stroke-width:1.5px,color:#E3FBFF
  classDef model fill:#241A52,stroke:#A78BFA,stroke-width:1.5px,color:#EFE9FF
  classDef good fill:#12402C,stroke:#5EC28F,stroke-width:2px,color:#E6FFF2
  classDef stop fill:#4A1014,stroke:#F0635B,stroke-width:2px,color:#FFE3E0
  linkStyle default stroke:#7C9BEA,stroke-width:1.5px
```

| Step | What it does |
|---|---|
| Index | Runs the indexer until nothing is pending or the daily limit is reached |
| Organize | Runs the organizer, limited by `--max-moves` |
| Cache | Rebuilds `graph.db` if the two steps above changed anything |
| Cleanup | Reports mentions of deleted notes, broken relations and orphaned entities |
| Consolidate | Proposes merges of duplicate entities; never applies them |
| Health | Stale vectors, manifest drift, orphans, cache consistency, pending proposals, invalid sheet rows |
| Report | Appends a section to `Claude/Librarian.md` and saves the state |

## What Full adds

Everything above is the engine Lite runs. Full, the default mode, adds the parts below. The mode is kept in
`switches.json` in the state folder and set with `enigma-mcp mode full|lite`. It picks the default of each
setting, and a value written in the file still wins. [`spec/22-day-path.md`](../spec/22-day-path.md) lists every
setting in its first section, and the changelog's 2.0.0 and 2.1.0 sections say what each part does.

- **A second program.** `enigma-night` is built beside `enigma-mcp`. `enigma-night embed` cuts the notes into
  passages, one per chat exchange and by section for other notes, and embeds them, with pictures, sound and
  video, into `passages.db` in the state folder. `enigma-night stages` runs the night stages. In Lite neither
  embeds nor runs a stage.
- **A second embedding model.** The night embeds with EmbeddingGemma 2, run on this machine by a `llama-server`
  that Enigma starts and stops; the model files are pinned by SHA-256. The day's query is embedded by the same
  model server. `bge-micro-v2` stays the model of Lite.
- **A passage lane in search.** Notes are ranked by their best stored passage, and that ranking is fused with
  the others. A hit can carry anchors, and `read_note` opens one as a short excerpt.
- **Sealed, counted cloud calls.** Every call runs sealed: a clean environment and an empty working folder. `claude`
  gets no tools. `codex` cannot be started with none, so Full uses it only with `agent_check` on and its
  check passed; version 0.173.0 does not pass. Calls count against a daily limit, 60 unless `daily_calls` says otherwise. Full has
  no built-in lane: until `extractor_lane` is recorded, `index` sends nothing and its notes wait, and the merge
  judge waits too. `ENIGMA_EXTRACTOR` is read only in Lite.
- **Housekeeping on the same vectors** (`organizer_model`, `merge_model`). The organizer's vote and the choice
  of merge candidates read the stored vectors. In Full both only propose until you set them to `on`. A job
  without its measured settings or a usable store is not ready and acts on nothing.
- **The night program.** `enigma-night run` takes a snapshot, runs the Librarian, the stages and the embedding, and
  hears voice clips last when `transcripts` is on. Each step after the snapshot is a child process, so its
  memory is given back before the next one starts. `enigma-mcp schedule install --job night` puts it into launchd, systemd or Task Scheduler, with
  a check in the morning (`enigma-night morning`). The older scripts in `dev/night/` still work, but none of them
  hears voice clips, and the Windows one takes no snapshot. The `librarian` job, on macOS, runs only the Librarian.
- **Time in a question** (`time_search`, on). A small set of rules reads an English time phrase as a range of days, and
  what is dated in it ranks in a lane of its own. No result is removed for its date.
- **The reranker** (`rerank`, off). A small model in a second `llama-server` reads the first eight results with the
  question. Its order and the order before it count the same.
- **Voice clips as text** (`transcripts`, off). Whisper, compiled in and run on this machine, writes what was said into
  one note per conversation under `Claude/Transcripts/`. A hit on such a note is shown as its conversation.
- **The picture check** (`captions` and `ocr`, off). The night reads the text in each picture on this machine and keeps
  a verdict. `enigma-night look` shows the owner the pictures that passed, and only the owner's yes releases one.
- **Files an agent may open** (`media_files`, off). A search hit then names the media file, and gives the whole path of a
  released picture and of a voice clip. Enigma sends neither; an agent that opens one sends it to its model's provider.
- **A tested agent** (`agent_check`, off). Before the night uses `claude` or `codex`, one sealed call with a planted file
  and a planted instruction has to come back clean.

## Module map

All paths are under `src/`. The first table holds the modules 1.3.1 had; the second holds the modules added
since, for Full.

| Module | Role |
|---|---|
| `main.rs` | Command-line entry point for the server and the 25 commands |
| `server.rs` | The MCP surface: tool table, profiles, argument handling, results |
| `vault.rs` | Path resolution, the write rules, atomic writes, frontmatter |
| `search.rs` | Note walk, BM25L, vectors, fusion, and the scan tools |
| `embed.rs` | Sentence embeddings with `bge-micro-v2` |
| `graph.rs` | Entity notes and the `graph.db` cache |
| `indexer.rs` | The incremental indexer and its manifest |
| `extractor.rs` | Calling the model command and parsing its reply |
| `consolidate.rs` | Finding and merging duplicate entities |
| `cleanup.rs` | Deleted notes, broken relations, orphaned entities |
| `organizer.rs` | The filing vote and the suggestions block |
| `mover.rs` | Link-safe moves, the journal and undo |
| `librarian.rs` | The nightly run, health checks and report |
| `sheets.rs` | Typed sheets: schemas, validation, upsert, query |
| `notes.rs` | Session logs, captures, concepts and tasks |
| `recall.rs` | The digest and resume bundles and the session context block |
| `evals.rs` | The retrieval benchmark |
| `conventions.rs` | Bundled guides and skills, and their installers |
| `provision.rs` | Pinned Obsidian plugins and settings |
| `mcp_sync.rs` | Registering MCP servers with Claude Code |
| `hooks.rs` | The Claude Code hooks and their installer |
| `nightly.rs`, `schedule.rs` | The indexing runner, and the installer of the scheduled jobs for launchd, systemd and Task Scheduler |
| `yaml.rs`, `json.rs`, `text.rs` | Exact YAML, JSON and text rules for notes and state files |
| `config.rs`, `error.rs`, `lock.rs`, `faults.rs`, `lib.rs` | Settings, error kinds, the maintenance lock, test-only fault hooks |

| Module | Role | Spec |
|---|---|---|
| `switches.rs` | The settings file: the mode and the settings, with each mode's defaults | 22 §1 |
| `bin/enigma-night.rs` | The second program: the whole night (`run`) and its steps (snapshot, stages, embed, transcribe), the morning check, the owner's look at pictures, the attachment sort | 20, 21, 27, 36, 37 |
| `passages.rs` | File kinds, and notes cut into passages | 18 |
| `store.rs` | The passage store `passages.db`: the rows of each file and one vector per window | 19 §1 |
| `helper.rs` | Starts, reaches and stops the `llama-server` that runs EmbeddingGemma 2 | 19 §3 |
| `rerank.rs` | Has a small model read the first results of `search_brain` with the question and puts them in order, with `rerank` on | 40 |
| `night_embed.rs`, `media.rs` | The night's embedding pass, and what of a picture, a sound file or a video is given to the model | 20 |
| `documents.rs`, `picture_text.rs` | The text of PDFs and other documents, and the words read inside pictures | 32, 33 |
| `time_phrase.rs`, `time_search.rs` | The time a question names, and what search does with it | 39 |
| `attachments.rs` | The attachment sort: every export file gets its conversation, and links follow | 21 |
| `lane.rs`, `media_map.rs`, `reader.rs` | The passage lane of search, media found by meaning, and bounded reads at an anchor | 22, 27 §4 |
| `note_cache.rs` | The per-note search cache | 04 §9 |
| `pulse.rs`, `profile.rs`, `focus.rs` | The health line at session start, the personal profile, and the profile that keeps itself current | 23, 28 |
| `guards.rs`, `shed.rs` | Guards for notes that cannot be read, and the drawers by file kind | 24 |
| `reach.rs` | Enigma's blocks in the agents' own files, and their delivery check | 25 |
| `lanes.rs`, `redact.rs`, `stages.rs`, `keys.rs`, `gate.rs`, `pick.rs` | The night's cloud stages: lanes and allowances, redaction, the re-read, search keys, the upload gate, the model pick | 27 |
| `agents.rs` | What differs between `claude` and `codex`, as one table, and the safety check | 27 §9 |
| `look.rs`, `picture_words.rs` | The owner's look at the pictures the gate let pass, and the words kept from them | 27 §7 |
| `models.rs` | The model files with their sizes and fingerprints, and the fetch | 15 §11 |
| `speech.rs`, `transcripts.rs`, `picture_notes.rs` | Speech to text, the transcript notes, and the shape of such a note | 36 |
| `night_run.rs`, `night.rs`, `snapshot.rs` | The night as one program, its records and its snapshot | 37 |
| `archive.rs`, `briefs.rs` | The archive list and the repository briefs | 29 |
| `code.rs` | Code memory for listed repositories | 30 §5 |
| `facts.rs`, `selftest.rs` | Dated facts with evidence, and the nightly self-test | 31 |
| `housekeeping.rs`, `housekeeping_jobs.rs` | The organizer's vote and the merge candidates on the stored vectors | 34 |
| `housekeeping_check.rs`, `housekeeping_explore.rs`, `search_check.rs` | Measuring code that the harnesses in `examples/` call | 30 §1, 34 §10 |
