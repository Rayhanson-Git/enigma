# Working rules for the maintainer's AI coding sessions

These rules are for sessions working on this repository for its maintainer, Harvey. If you are here to install or
use the project for someone else, they do not apply to you.

## Changes go through pull requests

- Do not push to `main`. Put every change on a branch and open a pull request.
- After opening the pull request, and after each later push to it, give CodeRabbit a window of up to five minutes
  to review. Check a few times inside that window, then stop checking.
- If CodeRabbit reports a bug that breaks something, or a security problem that can really be exploited, fix it on
  the same branch and give it one more window.
- If the review is clean, or the window closes with no review, and the checks pass, merge the pull request without
  asking.
- If a finding is unclear, or the fix is not obvious, ask Harvey before merging.

## CodeRabbit configuration

- `.coderabbit.yaml` limits reviews to breaking bugs and serious, realistically exploitable security problems.
  Keep it that way.
- When a change adds a new entry point or a new way for untrusted input to get in, add a matching
  `path_instructions` entry that names the attacks that matter there.

## New repositories

When you create a new repository for Harvey, set up CodeRabbit the same way before the first pull request:

1. Work out what the project does, who can reach it, where untrusted input comes in, and what an attacker could
   steal or damage. Data the project is meant to collect or store is not a vulnerability.
2. Add a `.coderabbit.yaml` modelled on this repository's: the schema comment on the first line, `language: en-US`,
   `profile: chill`, automatic review on, `poem: false`, path filters for lockfiles, build output, generated code,
   vendored code, images and assets, the same `**/*` instruction, and one entry for each real attack surface.
3. Check it against the schema at https://coderabbit.ai/integrations/schema.v2.json before committing.
