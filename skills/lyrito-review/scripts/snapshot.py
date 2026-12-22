"""Create a fresh local snapshot from owner/repo lines using gh."""
import json
import re
import subprocess
import sys
from pathlib import Path
from review import read, save, sha
from restore import restore


def snapshot(root, repo):
    if not re.fullmatch(r"[A-Za-z0-9-]+/[A-Za-z0-9_.-]+", repo) or repo.split("/")[1] in (".", ".."):
        raise ValueError(repo)

    def api(suffix=""):
        return json.loads(subprocess.check_output(["gh", "api", "repos/" + repo + suffix]))

    info = api()
    owner = info["owner"]
    commit = api("/commits/HEAD")
    row = dict(repo=info["full_name"], id=info["id"], owner=owner["login"], oid=owner["id"],
               type=owner["type"], spdx=(info["license"] or {}).get("spdx_id"),
               pushed=info["pushed_at"], sha=commit["sha"], tools=[], status="hold")
    path = root/(repo.replace("/", "__")+".json")
    if path.exists() or (root/"archives"/path.name).exists():
        raise FileExistsError(path)
    if (row["repo"].lower() == repo.lower() and row["spdx"] == "MIT"
            and not any(info[k] for k in ("private", "archived", "disabled", "fork"))):
        row["status"] = "scanned"
        save(path, row)
        restore(path)
        after = api()
        archive = root/"archives"/path.name
        if not archive.exists():
            row["status"] = "missing"
        elif any(after[k] != info[k] for k in ("id", "full_name", "pushed_at", "archived", "fork", "license")) or after["owner"]["id"] != row["oid"]:
            row["status"] = "changed"
        else:
            for tool in read(archive):
                extra = tool["extra_files"]
                body = tool["manifest_content"] + "".join(f"\n--- FILE: {k} ---\n{v}" for k,v in sorted(extra.items()))
                row["tools"].append(dict(url=tool["repo_url"], digest=sha(body), body=body, files=sorted(extra)))
    save(path, row)


if __name__ == "__main__":
    for repo in sorted(set(Path(sys.argv[2]).read_text(encoding="utf-8-sig").splitlines())):
        if repo.strip():
            snapshot(Path(sys.argv[1]), repo.strip())
