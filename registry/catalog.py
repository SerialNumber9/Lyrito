"""Download the public registry. Keep the last verified snapshot outside Git."""
import json
from registry.script_review import check_skill, notice
import os
from pathlib import Path
import tempfile
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / "data" / "signed-catalog.json"
URL = "https://raw.githubusercontent.com/SerialNumber9/Lyrito-Registry/main/upstream.json"
PUBLIC = bytes.fromhex("f1b3afa97600f13d7b977b6ce06b8c2b06d1a60f1070843cb88dc5f56d131495")


class MissingPackagePolicy(ValueError):
    pass


def verify(bundle, previous=None, *, cached=False):
    import hashlib
    import re
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
    env, data = bundle["sources"], bundle["catalog"]
    payload = env["payload"]
    try:
        Ed25519PublicKey.from_public_bytes(PUBLIC).verify(
            bytes.fromhex(env["signature"]), b"lyrito-sources-v1\n" + payload.encode())
    except InvalidSignature as exc:
        raise ValueError("Invalid source signature") from exc
    policy = json.loads(payload)
    if policy["version"] < 1 or (not cached and policy["expires"] <= time.time()):
        raise ValueError("Expired or invalid source policy")
    if previous and payload != previous and policy["version"] <= json.loads(previous)["version"]:
        raise ValueError("Source rollback")
    if len(data.encode()) > 12_000_000 or hashlib.sha256(data.encode()).hexdigest() != policy["sha256"]:
        raise ValueError("Catalog mismatch")
    tools = json.loads(data)
    if not isinstance(tools, list) or not tools:
        raise ValueError("Empty catalog")
    if "packages" not in policy:
        raise MissingPackagePolicy("Missing package approvals")
    packages = policy["packages"]
    if not isinstance(packages, dict) or len(packages) != len(tools) or set(packages) != {t["repo_url"] for t in tools}:
        raise ValueError("Package list mismatch")
    for t in tools:
        m = re.fullmatch(r"https://github\.com/([\w.-]+/[\w.-]+)/tree/[a-f0-9]{40}/[\w./-]+", t["repo_url"])
        p = t["provenance"]
        combined = t["manifest_content"] + "".join(
            f"\n--- FILE: {k} ---\n{v}" for k, v in sorted(t["extra_files"].items()))
        digest = hashlib.sha256(combined.encode()).hexdigest()
        if digest != p["sha256"] or packages[t["repo_url"]] != digest:
            raise ValueError("Unapproved package version")
        if t["format_type"] == "skill_md":
            check_skill(t["repo_url"], digest, t["manifest_content"], t["extra_files"])
        pin = policy["repositories"].get(m[1]) if m else None
        if (not pin or ".." in t["repo_url"] or p["url"] != t["repo_url"] or
                pin != [p["repository_id"], p["owner_id"], p["official"]]):
            raise ValueError("Unexpected catalog source")
        p["approved"] = pin
        if not t["manifest_content"] or t["format_type"] not in ("skill_md","agent_plugin_v1","mcp_json"):
            raise ValueError("Invalid package")
    return tools


def download(name, limit):
    with urllib.request.urlopen(URL.rsplit("/", 1)[0] + "/" + name, timeout=30) as response:
        data = response.read(limit + 1)
    if len(data) > limit:
        raise ValueError("Oversized download")
    return data.decode("utf8")


def snapshot(force=False):
    old = json.loads(CACHE.read_bytes()) if CACHE.exists() else None
    if old:
        try:
            fallback = verify(old, cached=True)
        except (MissingPackagePolicy, PermissionError):
            # A withdrawn script approval must force a refresh, even for fresh caches.
            fallback = None
        if fallback and not force and 0 <= time.time() - CACHE.stat().st_mtime < 21600:
            return fallback
    try:
        bundle = dict(sources=json.loads(download("sources.json", 512_000)),
                      catalog=download("upstream.json", 12_000_000))
        tools = verify(bundle, old and old["sources"]["payload"])
    except (OSError, ValueError, TypeError, KeyError, AttributeError):
        if not old or force or not fallback:
            raise
        return fallback
    CACHE.parent.mkdir(exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=CACHE.parent,delete=False) as f:
        f.write(json.dumps(bundle, ensure_ascii=False).encode())
    os.replace(f.name, CACHE)
    return tools


def cards():
    import hashlib
    for tool in snapshot():
        body = tool["manifest_content"]
        combined = body + "".join(f"\n--- FILE: {k} ---\n{v}" for k,v in sorted(tool["extra_files"].items()))
        card = {k:v for k,v in tool.items() if k not in ("manifest_content","extra_files","script_review")}
        if review := notice(tool["repo_url"], hashlib.sha256(combined.encode()).hexdigest()):
            card["script_review"] = review
        yield dict(card, slug=tool["repo_url"].split("/")[-1], publisher=tool["repo_url"].split("/")[3],
                   author=json.loads(body)["author"]["name"] if tool["format_type"] == "agent_plugin_v1" else None,
                   security_status="PASS", version_digest=hashlib.sha256(combined.encode()).hexdigest())


if __name__ == "__main__":
    print(f"Downloaded {len(snapshot(force=True))} packages from {URL}")
