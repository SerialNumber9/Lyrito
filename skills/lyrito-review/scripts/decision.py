"""View and record advisory findings. No release permissions."""
import sys
import json
import re
from datetime import datetime, timezone
from pathlib import Path
from review import read, save, sha


def load(root, key):
    if not re.fullmatch("[a-f0-9]{64}", key):
        raise ValueError("Invalid task")
    item, = [i for i in read(root/"queue.json") if i["task"] == key]
    if not item:
        raise ValueError("Unknown task")
    tool = read(root/"tasks"/(key+".json"))
    text = tool["manifest_content"] + "".join(f"\n--- FILE: {k} ---\n{v}" for k,v in sorted(tool["extra_files"].items()))
    digest = sha(text)
    if digest != item["digest"] or sha(tool["repo_url"]+"\n"+digest) != key or tool["repo_url"] != item["url"]:
        raise ValueError("Stale task")
    return item, text


def unique(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("Duplicate report field")
    return obj


def verify(root, key):
    item, _ = load(root, key)
    data = json.loads((root/"reviews"/(key+".json")).read_bytes(), object_pairs_hook=unique)
    if (not isinstance(data, dict) or set(data) != {"task", "agent", "verdict", "evidence", "publish", "utc"}
            or data["publish"] is not False or data["task"] != item
            or not all(isinstance(data[k], str) for k in ("agent", "evidence", "utc"))
            or not data["agent"].strip() or len(data["evidence"].strip()) < 20
            or data["verdict"] not in ("recommend", "hold", "reject")
            or datetime.fromisoformat(data["utc"]).tzinfo != timezone.utc):
        raise ValueError("Invalid advisory report")
    return data


def record(root, key, verdict, agent, evidence):
    item, _ = load(root, key)
    if verdict not in ("recommend", "hold", "reject") or not agent.strip() or len(evidence.strip()) < 20:
        raise ValueError("Missing verdict, reviewer or evidence")
    path = root/"reviews"/(key+".json")
    decision = dict(task=item, agent=agent, verdict=verdict, evidence=evidence, publish=False)
    if path.exists():
        old = verify(root, key)
        old.pop("utc")
        if old != decision:
            raise ValueError("Conflicting review; preserve both in separate workspaces")
        return
    save(path, dict(decision, utc=datetime.now(timezone.utc).isoformat()))


if __name__ == "__main__":
    root, key = Path(sys.argv[1])/"output", sys.argv[2]
    if len(sys.argv) == 3:
        print(json.dumps({"untrusted_content": load(root, key)[1]}))
    elif sys.argv[3:] == ["--verify"]:
        verify(root, key)
        print("Valid advisory only")
    else:
        record(root, key, *sys.argv[3:])
