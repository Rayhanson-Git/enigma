# What was tested on which system

Every push to `main` and every pull request is linted, tested and built on macOS (Apple silicon), Linux and Windows by
[GitHub Actions](https://github.com/Rayhanson-Git/enigma/actions). My own daily use has been on macOS only.

| | macOS | Linux | Windows |
|---|---|---|---|
| Lint, tests and build in CI | yes | yes | yes |
| A whole night with the real embedding model | yes, my own vault | not yet | on GitHub's machine and once on a laptop |
| `schedule install --job night`, started by the real scheduler | not yet: tested with a stand-in for launchd | not yet: tested with a stand-in for systemd | yes |
| Personal profile at session start | yes | built in, not tried in a real session | no |

## Windows in CI

Full is built for Windows too: Enigma starts, checks and stops the model server there, and the sealed cloud
command gets a Windows environment. Those parts pass the test suite in CI on Windows, with a stand-in model
server. On every pull request I also run the release programs end to end on GitHub's Windows machine: the real
llama.cpp server and model, the night script by hand and through Task Scheduler, and the sealed call with a
stand-in `claude.exe`. It also goes through the first run, with the night started by Task Scheduler. 46 of its 48
checks pass there, and the 2 that machine cannot run (an elevated or another account's process, an agent harness
that ends its job object) are listed as not run. The same proof then runs in a standard account, outside the
Administrators group, while another account runs a model server: 42 of the 48 pass, that server is left alone, and
6 do not run, 5 of them because nobody is signed in to a desktop there.

## Windows on a laptop

I ran the checks of 2.0 once on a Windows 11 Pro laptop, with the programs GitHub built: from an elevated
session, and from an ordinary desktop session that is not elevated. They passed in both, with the
elevated-process check run for real in the second. A night started by Task Scheduler ended with the code its
log shows. When the session that had started the model server ended, the server ended with it, and the next
search started a new one. The sealed call worked with a real, signed-in `claude.exe`, with the default model
and with `ENIGMA_EXTRACT_MODEL=opus`. I ran the 2.1 checks there too, on the desktop and not elevated, the first run
and its scheduled nights included: 46 of 48 passed and 2 could not run in that setup. Not tried: a night started by
Task Scheduler in a standard account. Of the setup commands, `install-conventions`, `skill-sync` and `hook-sync` ran
there on a test vault and an empty home folder; `provision` and `mcp-sync` did not run on that laptop, and Obsidian
was not installed on it: the test vaults are plain folders of notes. On Windows those two commands are covered by the
test suite, with stand-ins for `claude` and for the plugin downloads. Daily use is still macOS only, so please open an
issue for anything that behaves differently on Windows.

## The night's scheduler

The night is one command on all three systems, and `enigma-mcp schedule install --job night` puts it into launchd,
systemd or Task Scheduler (see [The night on each system](../README.md#the-night-on-each-system)). The real Task
Scheduler starts them on GitHub's Windows machine. For launchd and systemd I tested those entries with stand-ins; the real ones have
not started them yet. The older `librarian` and `index` jobs are macOS only.

## What Windows does not have

The personal profile is not shown at session start there, because the list of parent programs that decides who may
see it cannot be read. The `onboard` tool can still give it, when you turn on `onboard_personal` and list the agent in
`onboard_agents`.
