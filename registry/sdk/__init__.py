"""Read-only SDK for signed Lyrito Registry snapshots."""
from pathlib import Path
import re
from copy import deepcopy
from tempfile import TemporaryDirectory

from registry.script_review import notice
from registry.tiers import tool_tier
from .policy import verified_tools
from .snapshot import download

__all__ = ["lookup", "search"]

FORMATS = ("skill_md", "agent_plugin_v1", "mcp_json")
SOURCE = re.compile(r"https://github\.com/[\w.-]+/[\w.-]+/tree/[a-f0-9]{40}/[\w./-]+", re.ASCII)


def _key(item):
    if not isinstance(item, dict):
        raise ValueError("Expected a JSON object per request")
    url, digest, kind = (item.get(k) for k in ("repo_url", "version_digest", "format_type"))
    if (not isinstance(url, str) or not SOURCE.fullmatch(url)
            or set(url.split("/")[3:]) & {"", ".", ".."}
            or not isinstance(digest, str) or not re.fullmatch("[a-f0-9]{64}", digest)
            or kind not in FORMATS):
        raise ValueError("Expected a commit-pinned repo_url, version_digest and format_type")
    return url, digest, kind


def lookup(requests: list[dict], *, state: Path, snapshot: Path | None = None) -> list[dict | None]:
    """Return a verified summary or None for each request, preserving input order."""
    if not isinstance(requests, list):
        raise ValueError("Expected a JSON array")
    keys = [_key(item) for item in requests]
    if not keys:
        return []
    wanted = set(keys)
    found = {}
    for tool in _load(snapshot, state):
        key = (tool["repo_url"], tool["provenance"]["sha256"], tool["format_type"])
        if key in wanted:
            found[key] = _summary(tool)
    return [found.get(key) for key in keys]


def search(query: str = "", *, state: Path, snapshot: Path | None = None,
           kind: str | None = None) -> list[dict]:
    """Search verified descriptions and names without trusting a preview."""
    if not isinstance(query, str) or (kind is not None and kind not in FORMATS):
        raise ValueError("Expected a string query and supported format")
    term = query.casefold()
    return [_summary(tool) for tool in _load(snapshot, state)
            if (kind is None or tool["format_type"] == kind)
            and term in (tool["name"] + " " + tool["description"]).casefold()]


def _load(snapshot, state):
    if snapshot is not None:
        return verified_tools(Path(snapshot), Path(state))
    with TemporaryDirectory() as directory:
        root = Path(directory) / "data"
        download(root, signed_catalog=True, include_cards=False)
        return verified_tools(root, Path(state))


def _summary(tool):
    url, digest, kind = tool["repo_url"], tool["provenance"]["sha256"], tool["format_type"]
    result = {
        "name": tool["name"], "description": tool["description"],
        "repo_url": url, "version_digest": digest, "format_type": kind,
        "security_tier": tool_tier(tool),
    }
    if kind == "skill_md" and (review := notice(url, digest)):
        result["script_review"] = {k: deepcopy(review[k]) for k in ("scripts", "permissions", "risk")}
    return result
