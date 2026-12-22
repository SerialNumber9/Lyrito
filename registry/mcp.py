"""Only reviewed, byte-exact MCP releases can register remote services."""
import json
import re
from pathlib import Path

RULES = json.loads(Path(__file__).with_suffix(".json").read_text("utf8"))


def validate(pkg):
    files = pkg["files"]
    if pkg["format_type"] not in ("agent_plugin_v1", "mcp_json"):
        if any(str(k).lower().split("/")[-1] in ("mcp.json", ".mcp.json", "plugin.json") for k in files):
            raise PermissionError("MCP_UNREVIEWED")
        return
    source = pkg.get("provenance") or pkg.get("manifest", {}).get("_source")
    if isinstance(source, dict):
        source = {k: v for k, v in source.items() if k != "approved"}
    for rule in RULES.values():
        base, tail = rule["source"]["url"].split("/tree/")
        url = pkg.get("repo_url")
        if not isinstance(url,str) or not re.fullmatch(re.escape(base+"/tree/")+r"[a-f0-9]{40}"+re.escape(tail[40:]),url):
            continue
        if (rule["format"] == pkg["format_type"] and source == dict(rule["source"], url=url)
                and pkg.get("repo_url") == source["url"] and pkg.get("version_digest") == source["sha256"]
                and {k:v for k,v in files.items() if k != "LICENSE-upstream.txt"} == rule["files"]):
            return
    raise PermissionError("MCP_UNREVIEWED")
