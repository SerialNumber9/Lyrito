"""Read pinned public archives into local, untrusted replay fixtures only."""
import concurrent.futures
import io
import json
import re
import sys
import urllib.request
from pathlib import Path

import catalog
from unittest.mock import patch


def restore(file):
    row = json.loads(file.read_bytes())
    repo, sha = row["repo"], row["sha"]
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repo) or not re.fullmatch("[a-f0-9]{40}", sha):
        raise ValueError(file.name)
    if row["status"] != "scanned":
        return
    dest = file.parent / "archives" / file.name
    dest.parent.mkdir(exist_ok=True)
    if dest.exists():
        return
    for _ in range(2):
        try:
            with urllib.request.urlopen(f"https://codeload.github.com/{repo}/tar.gz/{sha}", timeout=50) as r:
                data = r.read(128_000_001)
            if len(data) > 128_000_000:
                break
            with patch.object(catalog, "fetch", return_value=((sha, row["pushed"], 0), io.BytesIO(data))):
                items = [t for t in catalog.collect_revision(repo, sha) if t]
            tmp = dest.with_suffix(".tmp")
            tmp.write_text(json.dumps(items), encoding="utf8")
            tmp.replace(dest)
            return
        except Exception as exc:
            print(repo, type(exc).__name__, flush=True)
    print("missing", repo, flush=True)


if __name__ == "__main__":
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        list(pool.map(restore, Path(sys.argv[1]).glob("*__*.json")))
