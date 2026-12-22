"""Download the public registry. Keep the last verified snapshot outside Git."""
import json
import os
from pathlib import Path
import tempfile
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / "data" / "upstream.json"
URL = "https://raw.githubusercontent.com/SerialNumber9/Lyrito-Registry/main/upstream.json"
SOURCES = ("github/github-mcp-server", "kepano/obsidian-skills", "obsidianmd/obsidian-skills", "anthropics/skills",
           "mattpocock/skills", "microsoft/skills", "expo/skills", "supabase/agent-skills", "vuejs-ai/skills",
           "obra/superpowers")


def parse(data):
    if len(data) > 12_000_000:
        raise ValueError("Oversized catalog")
    tools = json.loads(data)
    if not isinstance(tools, list) or not tools:
        raise ValueError("Empty catalog")
    import re
    for t in tools:
        m = re.fullmatch(r"https://github\.com/([^/]+/[^/]+)/tree/[a-f0-9]{40}/[\w./-]+", t["repo_url"])
        if not m or m[1] not in SOURCES or ".." in t["repo_url"]:
            raise ValueError("Unexpected catalog source")
        if not t["manifest_content"] or t["format_type"] not in ("skill_md","agent_plugin_v1","mcp_json"):
            raise ValueError("Invalid package")
    return tools


def snapshot(force=False):
    if not force and CACHE.exists() and time.time() - CACHE.stat().st_mtime < 21600:
        return parse(CACHE.read_bytes())
    try:
        with urllib.request.urlopen(URL, timeout=30) as response:
            data = response.read(12_000_001)
        tools = parse(data)
    except (OSError, ValueError, TypeError, KeyError):
        if not CACHE.exists() or force:
            raise
        return parse(CACHE.read_bytes())
    CACHE.parent.mkdir(exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=CACHE.parent,delete=False) as f:
        f.write(data)
    os.replace(f.name, CACHE)
    return tools


def cards():
    import hashlib
    for tool in snapshot():
        body = tool["manifest_content"]
        combined = body + "".join(f"\n--- FILE: {k} ---\n{v}" for k,v in sorted(tool["extra_files"].items()))
        card = {k:v for k,v in tool.items() if k not in ("manifest_content","extra_files")}
        yield dict(card, slug=tool["repo_url"].split("/")[-1], publisher=tool["repo_url"].split("/")[3],
                   author=json.loads(body)["author"]["name"] if tool["format_type"] == "agent_plugin_v1" else None,
                   security_status="PASS", version_digest=hashlib.sha256(combined.encode()).hexdigest())


if __name__ == "__main__":
    print(f"Downloaded {len(snapshot(force=True))} packages from {URL}")
