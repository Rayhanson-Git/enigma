// Enigma's one non-Rust file (spec/25-reach.md §4): the personal profile for the main session only.
import { readFile, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";

const GATE = process.env.ENIGMA_OPENCLAW_GATE || join(homedir(), ".enigma-mcp", "openclaw-gate.json");
const CAP = 8500;
const END = "[enigma: end of personal profile]";

export default async function handler(event) {
  if (event?.type !== "agent" || event?.action !== "bootstrap") return;
  const ctx = event.context || {};
  let gate;
  try {
    gate = JSON.parse(await readFile(GATE, "utf8"));
  } catch {
    return; // no gate, no profile
  }
  if (gate.allowed !== true || typeof gate.agent !== "string" || typeof gate.profile !== "string") return;
  if (!Array.isArray(gate.allow_files) || gate.allow_files.length === 0 || typeof gate.read_at_ms !== "number") return;
  // personal switched off since the check: nothing at once, not at the next check (an unreadable file is off too)
  try {
    if (typeof gate.switches !== "string" || JSON.parse(await readFile(gate.switches, "utf8")).personal !== "on") return;
  } catch {
    return;
  }
  // a pairing since the gate was written may have added a sender: nothing until the next check rewrites it
  try {
    for (const f of gate.allow_files) if ((await stat(f)).mtimeMs >= gate.read_at_ms) return;
  } catch {
    return;
  }
  if ((ctx.sessionKey ?? event.sessionKey) !== `agent:${gate.agent}:main`) return;
  if (!Array.isArray(ctx.bootstrapFiles)) return;
  let text;
  try {
    text = await readFile(gate.profile, "utf8");
  } catch {
    return;
  }
  if (!text.trim() || [...text].length > CAP) return;
  ctx.bootstrapFiles.push({ name: "ENIGMA-PROFILE.md", path: gate.profile, missing: false, content: `${text.trimEnd()}\n${END}\n` });
}
