# 38 — The first run

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/first_run.yaml` (FR cases).
Guide: the section "Installing Enigma for a user" of `AGENTS.md`. Code: `src/main.rs` (`search`).

The first run is how Enigma is set up on a machine with nothing set: an agent asks its owner a short list of
questions and runs one command for each answer. There is no new tool and no setup program. The agent follows
the guide; this file says what the guide must hold, so that a test can run it.

## 1. The rules

1. **One question at a time**, in the order of §2. A question whose condition does not hold is not asked.
2. **Each answer is recorded with a command** of §2, as the owner's own choice. No agent edits
   `switches.json` or any other settings file.
3. **A no stays off.** Nothing is switched on, fetched, installed or scheduled without a yes to its question.
   A setting no question names stays as the program ships it.
4. **A repeat changes nothing.** Before a question the agent reads the values in force (`enigma-mcp switch --vault
   VAULT`; built-in ones are shown too, so a value there does not answer a question). The commands of §2 are safe to run again with the same answer: each leaves every file as it was.
   The three that are not are run only where their condition holds: the Librarian's first sweep and
   `enigma-mcp organize` (question 11; the second only after a yes to the moves a fresh dry run names) and the
   agent's safety check (question 5).
5. **At the end** the agent shows every setting (`enigma-mcp switch --vault VAULT`), runs one search and shows
   its result, and says what stayed off and the command that turns each on.
6. The agent never guesses a vault path, and never runs a command against a vault its owner has not named.

## 2. The questions

VAULT is the vault's path. Every `switch`, `mode`, `fetch` and `agent-check` below carries `--vault VAULT`.
A path that is recorded is a full path: the night starts with a short `PATH` (37 §4).

| # | Asked when | The question | Yes, or the answer | No |
|---|---|---|---|---|
| 1 | always | Where is your vault? | `enigma-mcp install-conventions VAULT` | the first run stops |
| 2 | always | Full or Lite? | `enigma-mcp mode full` or `mode lite`. Under Full, the model program is found (`llama-server`) and recorded: `switch eg2_server PATH`; when it is not installed the agent says so, names the command that installs it, and waits | |
| 3 | always | May I download the model files now? (Full: two files, 1.5 GB. Lite: one small model, 34 MB, without which Lite cannot run) | Full: `enigma-mcp fetch embed media`, then the `switch` lines it prints. Lite: `enigma-mcp fetch small` | nothing is fetched; under Full search finds by words only until the files are there, under Lite the first run stops here and says why |
| 4 | Full | Should voice clips be written out as text, on this machine? (1.6 GB more) | `enigma-mcp fetch speech`, the `switch speech_model` line it prints, `switch transcripts on` | `switch transcripts off` |
| 5 | always | May an agent in the cloud read your notes at night: Claude, Codex, or no? | `switch extractor_lane claude` (or `codex`), `switch claude_bin PATH` (or `codex_bin`). Under Full also `switch agent_check on` and, once, `enigma-mcp agent-check`; its line is shown, and an agent that fails is never used. For Codex also `switch codex_home PATH`. `claude_bin` is read under Full only: under Lite `claude` has to be on the night's short `PATH`, and the agent checks that. Under Lite the agent says first that Lite has no safety check and no sealed call, and offers no Codex, which reads nothing there. Before asking it says that saved conversations are notes too, and what the lines under the table add | `switch extractor_lane none` (27 §2): nothing is sent, and questions 6, 7 and 8 are not asked |
| 6 | yes to 5, Full | May the night also send chat exchanges, to write short search keys? (conversations are already read under question 5; this sends each exchange once more) | `switch keys_stage on`, `switch search_keys on` | `switch keys_stage off`, `switch search_keys off` |
| 7 | yes to 5 | How many cloud calls a day, at most? (60 is built in under Full; Lite has no limit until one is recorded) | `switch daily_calls N` | |
| 8 | yes to 5, Full | May pictures be sent to that agent to be described? (today none is sent: the check of the text read in a picture does not catch everything, and the step that would send a picture the owner has looked at and said yes to is not built; but a connected agent may open a picture the owner said yes to, which sends it to the company behind that agent's model) | `switch captions on`, and with `tesseract` installed `switch ocr on`: without both every picture stays held | `switch captions off` |
| 9 | always | Should Obsidian get the recommended plugins? | `enigma-mcp provision VAULT --check`, then `enigma-mcp provision VAULT` | nothing is downloaded |
| 10 | always | Which of your agents should be connected? | Claude Code: `enigma-mcp mcp-sync --vault VAULT --check`, then without `--check`; `enigma-mcp skill-sync`; `enigma-mcp hook-sync --install`, asked about on its own. That `mcp-sync` also registers `fetch` and `arxiv` is said first. Any other agent: the lines of the README's "MCP client configuration", shown to the owner | |
| 11 | no sweep has run on this vault | Here is what the first tidy-up would do. Go ahead? | before asking: `enigma-mcp librarian VAULT --dry-run`, its report shown. Then `enigma-mcp librarian VAULT --confirm-first-run --max-moves 0`, which moves none of the owner's notes: the moves the report named are a question of their own (`enigma-mcp organize VAULT`, which under Full moves nothing while `organizer_model` is `propose`, as shipped). Under Full with the model files fetched, the passage store is then filled: `enigma-night embed VAULT --attended` | the night is not scheduled: question 12 is not asked |
| 12 | a sweep has run | When should the night run? (03:30 as shipped) | `enigma-mcp schedule install --job night VAULT --at HH:MM`; under Full with a no to question 3 the same with `-- --no-embed` at its end, because without the model files the first night would end with `the embedding step needs attention` and later nights would only log it | nothing is scheduled |

The upload switches, which a no to question 5 leaves off, all of them: `extractor_lane` is `none`, and
`reread`, `keys_stage`, `captions` and `second_rating` are `off`. Two more things go out after a yes to question 5
and stop with a no: the merge judge sends the names, types and aliases of entities (27 §2), and under Full
`profile_refresh`, on as shipped, sends the published profile, the start of recent session notes, the open tasks and the
recent decisions each night once a profile is published (28 §1). Nothing else in Enigma sends a note, a picture, a clip
or a video to a cloud agent (27 §2, §6, §7; 36 §3). `media_files` sends nothing itself, but with it on a connected
agent may open a released picture, any voice clip or any video its search finds, and that sends the file to the company behind
its model (27 §4 step 3). The guide does not turn it on: it says so with question 8 and at the end.

When the model files are fetched later, the night is installed again without `-- --no-embed` and with
`--force` (37 §4), and the passage store is filled: `enigma-night embed VAULT --attended`, again when it stops after its 55 minutes, or by
the nights.

The guide no longer runs `enigma-mcp index` by hand: the first sweep (question 11) and then the night's read the
notes, 25 at a time and within the day's calls; the user is told before the first one that it sends notes right away; so
after a yes to question 5 the map of people and projects fills over the following nights.

Whether a sweep has run (questions 11 and 12): `enigma-mcp schedule print --job night VAULT` warns
`no Librarian sweep has run on this vault yet` while none has (37 §4).

## 3. The first search

`enigma-mcp search --vault VAULT QUERY [--limit N]` runs the tool `search_brain` (02 §2) once, with `query` and
`limit` (default 5), and prints what the tool returns. Exit 0; exit 1 with the tool's error line when the tool
fails. It is the same search the connected agents get, so a result here is a result there. Under Full it
finds by words from the first moment; meaning comes with the passage store, which question 11 fills, and
until then the tool's own notice says why meaning was not used.

## 4. The pass mark (roadmap item 2)

On a machine copy with nothing set, one run ends with: the models fetched and checked against their
fingerprints; the switches equal to the answers given; the night scheduled and a first search that works, with
no file edited by hand; no setting changed without an answer, and a no to question 5 leaving every upload
switch off; a second run with the same answers changing nothing.

The cases of `acceptance/first_run.yaml` replay §2's commands on a sandbox and check those lines where no
download and no cloud call is needed; they also run the night that question 12 schedules, and its morning
check, once. On Windows the proof (`dev/ci/windows-proof.ps1`, FW-01 to FW-07) runs the commands that need no Full
model, no plugin download and no real agent, with a stand-in for `claude` that has to pass the safety check; there
the real Task Scheduler starts the night and its morning check. The model files, a real agent's safety check and
the real scheduler of the other systems are measured apart, on a copy, and recorded with the build.
