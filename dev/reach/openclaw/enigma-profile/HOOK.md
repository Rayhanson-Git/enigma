---
name: enigma-profile
description: "Adds the owner's Enigma personal profile to the main session's context, and nowhere else"
metadata:
  { "openclaw": { "events": ["agent:bootstrap"] } }
---

# Enigma personal profile

On `agent:bootstrap`, adds one bootstrap record, `ENIGMA-PROFILE.md`, holding the owner's personal profile, but only
for the session whose key is `agent:{agent}:main`, and only while Enigma's gate file says `allowed: true` (written by
`enigma-mcp reach check --apply`, which nothing schedules: the owner runs it by hand; it says allowed when the owner
is the sole paired sender and the profile is published), only while no allow file named in the gate has
changed since that check, and only while the switches file the gate names says `personal` is `on` (read at every
bootstrap, so switching it off takes effect at once). Group chats, scheduled
jobs, subagents and any other session get nothing. It writes no file and calls no model. Spec: Enigma
`spec/25-reach.md` §4. Gate file: `$ENIGMA_OPENCLAW_GATE`, else `~/.enigma-mcp/openclaw-gate.json`.
