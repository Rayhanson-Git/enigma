# 22 — The day path of release V2: switches, passage search, bounded reads

Author: Harvey Rayhanson (Rayhanson-Git). A section is normative once it says so and names its acceptance file.
Passages and anchors are 18 and 19; the night that fills the store is 20.

---

## 1. Switch file

**Normative.** Acceptance: `acceptance/switches.yaml` (SW cases). Code: `src/switches.rs`.

Every part this release adds is off until it is switched on, and it is switched by a file, not by a restart:
sixteen long-lived servers and the hook read their environment from five harness configurations, so an
environment variable cannot turn a part on without restarting them all. `switches.json` lives in the state
folder (16 §1). It is read on every call that uses a switch (a tool call, a hook run, a night run); nothing is
cached between calls.

| Key | Values | Default | Turns on |
|---|---|---|---|
| `search_lane` | `off`, `shadow`, `on` | `off` | the passage lane of `search_brain` (§2) |
| `query_server` | `off`, `on` | `off` | the day path may start the shared query server (§3) |
| `pulse` | `off`, `on` | `off` | the health line at session start (23 §1) |
| `personal` | `off`, `on` | `off` | the personal profile at session start (23 §2) |
| `personal_entrypoints` | list of strings | empty | the entrypoints that may get the personal profile (23 §2) |
| `seal` | `off`, `on` | `off` | the sealed cloud command (24 §1) |
| `guards` | `off`, `on` | `off` | the unreadable-note guards (24 §2) |
| `drawers` | `off`, `on` | `off` | the kind function in the scan and in search weighting (24 §4) |
| `delegation` | `off`, `on` | `off` | server maintenance tools run the night program (24 §5) |
| `codex` | `off`, `on` | `off` | the Codex form of the session-start hook (25 §1) |
| `night_home` | a path | unset | the folder that holds the night's stamps (17 §3) |
| `night_bin` | a path | unset | the installed `enigma-night` (24 §5) |

- No file: every key has its default.
- A file that cannot be read, is not JSON, or is not a JSON object: every key has its default, and the problem
  is one line in `problems`.
- A key whose value is not one of its values (a list must hold strings only; a path must be a non-empty
  string): that key has its default, the others keep theirs, and the problem is one line in `problems`.
- A key this build does not know is kept in the file and otherwise ignored: a newer build may have added it.

**`enigma-mcp switch [--vault V] [NAME VALUE]`.** The state folder is found as in 01 §4 (`ENIGMA_STATE_DIR`,
else derived from `--vault` or `ENIGMA_VAULT_PATH`). Without NAME it prints the effective switches as one JSON
object with a `problems` list and changes nothing. With NAME and VALUE it checks them (a list is written as
comma-separated items, an empty VALUE is the empty list; `unset` removes a path key), then writes the file
with every other key exactly as it was: a temporary file in the same folder, mode 600, then a rename. It
prints the new effective switches. An unknown NAME or a VALUE that is not allowed → a message on stderr, exit
2, and the file is unchanged.
