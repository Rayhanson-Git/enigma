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
    records = failures(manifest)  # read first: an unreadable manifest must leave no pre-run file behind
    with open(pre, "w", encoding="utf-8") as f:
        json.dump(records, f)


# An error text that starts with one of these and a colon is a fault in the note itself (06 §4), not an outage.
NOTE_FAULT = re.compile(r"^(VaultError|NoteExists|LockBusy|ProtectedLink|SheetError|InvalidArgument|DecodeError|InvalidData|IoError|NotFound|Internal): ")


def attempts(record):
    if record is None:
        return 0
    return record.get("attempts", 1) if isinstance(record, dict) else 1


def take_back(manifest, pre):
    """Prints 'outage' and puts back the tries of the notes that failed in this run, or prints 'none' (17 §3.2).

    Only this run's notes are touched and the manifest is re-read first, so nothing another writer recorded is undone.
    """
    if not os.path.exists(pre):
        return "none"
    before, current = load(pre, {}), load(manifest, {})
    now = current.get("failures") or {}
    tried = [path for path, record in now.items() if attempts(record) > attempts(before.get(path))]
    faults = [path for path in tried if NOTE_FAULT.match(str((now[path] or {}).get("error", "")) if isinstance(now[path], dict) else str(now[path]))]
    if len(tried) < 2 or faults:
        return "none"
    kept = {path: record for path, record in now.items() if path not in tried}
    put_back = {path: before[path] for path in tried if path in before}
    tmp = manifest + ".night-tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump({**current, "failures": {**kept, **put_back}}, f, indent=2, ensure_ascii=False)
    os.replace(tmp, manifest)
    return "outage"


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
    # a temporary file and a rename, so the morning check never reads half a stamp
    stamp_file = os.path.join(home, "night-finished.stamp")
    with open(stamp_file + ".night-tmp", "w", encoding="utf-8") as f:
        f.write(line + "\n")
    os.replace(stamp_file + ".night-tmp", stamp_file)
    with open(os.path.join(home, "night-history.jsonl"), "a", encoding="utf-8") as f:
        f.write(line + "\n")


def morning(home):
    """Prints one reason per line; exit 1 when there is any."""
    reasons = []
    try:
        finished = load(os.path.join(home, "night-finished.stamp"), None)
    except ValueError:  # empty or cut short: a stamp write that stopped half way
        finished = None
    if not isinstance(finished, dict):
        finished = None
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
    elif command == "take-back":
        print(take_back(*args))
    else:
        {"save-failures": save_failures, "stamp": stamp}[command](*args)
