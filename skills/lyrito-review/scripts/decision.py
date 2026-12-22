"""View and record advisory findings. No release permissions."""
import sys
from datetime import datetime, timezone
from pathlib import Path
from review import read, save, sha


def load(root, key):
    item = next((i for i in read(root/"queue.json") if i["task"] == key), None)
    if not item:
        raise ValueError("Unknown task")
    tool = read(root/"tasks"/(key+".json"))
    text = tool["manifest_content"] + "".join(f"\n--- FILE: {k} ---\n{v}" for k,v in sorted(tool["extra_files"].items()))
    digest = sha(text)
    if digest != item["digest"] or sha(tool["repo_url"]+"\n"+digest) != key or tool["repo_url"] != item["url"]:
        raise ValueError("Stale task")
    return item, text


def record(root, key, verdict, agent, evidence):
    item, _ = load(root, key)
    if verdict not in ("recommend", "hold", "reject") or not agent.strip() or len(evidence.strip()) < 20:
        raise ValueError("Missing verdict, reviewer or evidence")
    path = root/"reviews"/(key+".json")
    decision = dict(task=item, agent=agent, verdict=verdict, evidence=evidence, publish=False)
    if path.exists():
        old = read(path)
        old.pop("utc")
        if old != decision:
            raise ValueError("Conflicting review; preserve both in separate workspaces")
        return
    save(path, dict(decision, utc=datetime.now(timezone.utc).isoformat()))


if __name__ == "__main__":
    root, key = Path(sys.argv[1])/"output", sys.argv[2]
    if len(sys.argv) == 3:
        print(load(root, key)[1])
    else:
        record(root, key, *sys.argv[3:])
