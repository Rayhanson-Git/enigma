"""JSON helpers for the night scripts (spec/17-footing.md §3). Run with python3 -I."""
import json
import os
import re
import sys
import time

BENCHED_AT = 3  # 06 §4: three attempts set a note aside
STALE_AFTER = 20 * 3600


def load(path, default):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return default


def failures(manifest):
    return load(manifest, {}).get("failures") or {}


def save_failures(manifest, pre):
    with open(pre, "w", encoding="utf-8") as f:
        json.dump(failures(manifest), f)


def restore_failures(manifest, pre):
    """Puts the pre-run failure records back; hashes are re-read so nothing else is undone."""
    current = load(manifest, {})
    restored = {**current, "failures": load(pre, {})}
    tmp = manifest + ".night-tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(restored, f, indent=2, ensure_ascii=False)
    os.replace(tmp, manifest)


def outcome(text):
    """'processed failed errors' from the sweep's last JSON object, or 'unparsed'."""
    text = re.sub(r"[\x00-\x08\x0b\x0c\x0e-\x1f]", "", text)
    start = max(text.rfind("\n{\n") + 1, 0) if not text.startswith("{") else 0
    try:
        result, _ = json.JSONDecoder().raw_decode(text[start:])
        index = result["steps"].get("index") or {}  # null when the index step itself failed (08 §3)
        return f"{int(index.get('processed', 0))} {int(index.get('failed', 0))} {1 if result.get('errors') else 0}"
    except (ValueError, KeyError, TypeError, AttributeError):
        return "unparsed"


def stamp(home, manifest, code, processed, failed, outage):
    benched = sum(1 for f in failures(manifest).values() if isinstance(f, dict) and f.get("attempts", 1) >= BENCHED_AT)
    line = json.dumps({"finished": int(time.time()), "exit": int(code), "processed": int(processed),
                       "failed": int(failed), "benched": benched, "outage": outage == "true"})
    with open(os.path.join(home, "night-finished.stamp"), "w", encoding="utf-8") as f:
        f.write(line + "\n")
    with open(os.path.join(home, "night-history.jsonl"), "a", encoding="utf-8") as f:
        f.write(line + "\n")


def morning(home):
    """Prints one reason per line; exit 1 when there is any."""
    reasons = []
    finished = load(os.path.join(home, "night-finished.stamp"), None)
    try:
        with open(os.path.join(home, "night-started.stamp"), encoding="utf-8") as f:
            started = float(f.read().strip())
    except (OSError, ValueError):
        started = 0
    done_at = (finished or {}).get("finished", 0)
    if not finished or done_at < started or time.time() - done_at > STALE_AFTER:
        reasons.append("night did not finish")
    if finished:
        seen_path = os.path.join(home, "benched.seen")
        try:
            with open(seen_path, encoding="utf-8") as f:
                seen = int(f.read().strip())
        except (OSError, ValueError):
            seen = 0
        benched = int(finished.get("benched", 0))
        if benched > seen:
            reasons.append(f"{benched - seen} note(s) set aside after three failed tries")
        with open(seen_path, "w", encoding="utf-8") as f:
            f.write(f"{benched}\n")
    try:
        with open(os.path.join(home, "night-history.jsonl"), encoding="utf-8") as f:
            last = [json.loads(line) for line in f.read().splitlines()[-3:] if line.strip()]
    except (OSError, ValueError):
        last = []
    if len(last) == 3 and all(n.get("failed", 0) > 0 for n in last):
        reasons.append("notes failed three nights running")
    print("\n".join(reasons), end="")
    return 1 if reasons else 0


if __name__ == "__main__":
    command, args = sys.argv[1], sys.argv[2:]
    if command == "outcome":
        print(outcome(sys.stdin.read()))
    elif command == "morning":
        sys.exit(morning(*args))
    else:
        {"save-failures": save_failures, "restore-failures": restore_failures, "stamp": stamp}[command](*args)
