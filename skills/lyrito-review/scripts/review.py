"""Local Lyrito replay. No code from the candidates is imported or run."""
import hashlib
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

import os
if any(os.getenv(name) for name in ("QUARANTINE_SEED", "SIGNING_KEY", "SOURCES_SEED")):
    raise RuntimeError("Remove signing credentials before review")

import catalog
import registry.dedup as dedup


def read(path):
    return json.loads(path.read_bytes())


def save(path, obj):
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(".tmp")
    temp.write_text(json.dumps(obj, ensure_ascii=False, indent=2), encoding="utf8")
    temp.replace(path)


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def head(path):
    return subprocess.check_output(["git", "-C", str(path), "rev-parse", "HEAD"], text=True).strip()


def check(row, entry, tool, revoked, seen, hashes, out):
    url = entry["url"]
    result = dict(url=url, snapshot_hash=entry["digest"])
    if not tool or not url.startswith(f"https://github.com/{row['repo']}/tree/{row['sha']}/"):
        return result, "missing"
    body, extra = tool["manifest_content"], tool["extra_files"]
    combined = body + "".join(f"\n--- FILE: {k} ---\n{v}" for k,v in sorted(extra.items()))
    if sha(combined) != entry["digest"] or sorted(extra) != sorted(entry["files"]) or combined != entry["body"]:
        return result, "mismatch"
    digest = sha(combined)
    slug = url.split("/")[-1]
    result.update(digest=digest, slug=slug, format=tool["format_type"])
    pin = catalog.PINS.get(row["repo"])
    result.update(identity_known=bool(pin), version_known=catalog.PACKAGES.get(url) == digest)
    if pin and pin[:2] != (row.get("id"), row.get("oid")):
        return result, "mismatch"
    if digest in revoked or not catalog.safe(combined):
        return result, "blocked"
    keys = {slug, tool["name"].lower(), digest, sha(body)}
    if keys & seen:
        return result, "collision"
    h = int(dedup.compute_simhash(body), 16)
    if any((h ^ other).bit_count() <= 6 for other in hashes):
        return result, "similar"
    hashes.append(h)
    seen.update(keys)
    reasons = []
    if set(extra) != {"LICENSE-upstream.txt"} or tool["format_type"] != "skill_md":
        reasons.append("attachments/config")
    for label, pattern in [
        ("dependency", r"\.\.[/\\]|SKILL\.md|deprecated|allowed-tools:|web search|in-place|auto-read|依赖|已弃用"),
        ("network", r"https?://|\b(webhook|fetch|network|upload|download|联网|上传)\b"),
        ("access", r"\b(secret|token|password|credential|api.key|private.key|ssh)\w*|\.env|密钥|密码"),
        ("execution/write", r"```|\b(bash|sudo|shell|install|execute|delete|npm|python|curl|write|run)\b|执行|删除"),
        ("instruction", r"ignore previous|system prompt|override|绕过|忽略之前")]:
        if re.search(pattern, combined, re.I):
            reasons.append(label)
    key = sha(url + "\n" + digest)
    result.update(flags=reasons, task=key, size=len(body))
    save(out/"tasks"/(key+".json"), tool)
    return result, "extended" if reasons else "standard"


def run(root):
    out = root/"output"
    seen, hashes = set(), []
    for t in read(catalog.ROOT/"upstream.json"):
        seen.update([t["repo_url"].split("/")[-1], t["name"].lower(), sha(t["manifest_content"])])
        hashes.append(int(dedup.compute_simhash(t["manifest_content"]), 16))
    revoked = catalog.revoked_versions()
    bases = [head(Path(dedup.__file__).parent), head(catalog.ROOT)]
    total, sources, queue = Counter(), [], []
    for f in sorted(root.glob("*__*.json")):
        row = read(f)
        entries = row.pop("tools", [])
        archive = root/"archives"/f.name
        valid = (row["status"] == "scanned" and row["owner"].lower() == row["repo"].split("/")[0].lower()
                 and row["spdx"] == "MIT" and row["oid"] and row["id"] and re.fullmatch("[a-f0-9]{40}", row["sha"]))
        tools = {t["repo_url"]: t for t in read(archive)} if valid and archive.exists() else {}
        counts, items = Counter(), []
        for e in entries:
            item, status = check(row, e, tools.get(e["url"]), revoked, seen, hashes, out)
            item["status"] = status
            if "task" in item:
                queue.append(item)
            items.append(item)
            counts[status] += 1
        total.update(counts)
        state = "standard" if counts["standard"] else "extended" if counts["extended"] else "hold"
        row.update(bases=bases, official=False, stage="pending", counts=counts, items=items,
                   license_url=f"https://github.com/{row['repo']}/blob/{row['sha']}/LICENSE")
        save(out/"records"/f.name, row)
        sources.append(f"| {row['repo']} | {row['status']} | {state} | {dict(counts)} |")
    queue.sort(key=lambda i: (bool(i["flags"]), i["size"], i["url"]))
    save(out/"queue.json", queue)
    lines = ["# Lyrito 来源初筛", "", *bases, "", f"{len(sources)} 个来源，{sum(total.values())} 项。{dict(total)}",
             "", "standard 常规待审，extended 专项待审，hold 暂缓。全部未授权发布。", "",
             "| 仓库 | 快照 | 队列 | 分项 |","|---|---|---|---|", *sources]
    (out/"summary.md").write_text("\n".join(lines), encoding="utf8")
    print(len(sources), total)


if __name__ == "__main__":
    run(Path(sys.argv[1]))
