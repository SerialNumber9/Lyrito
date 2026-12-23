"""Derive display grades from version contents. Never grants installation rights."""
import json
import re

from .audit_tags import assign_security_tier
from .script_review import check_skill, notice, skill_document


def endpoint(body):
    servers = body.get("mcpServers")
    if not isinstance(servers, dict) or len(servers) != 1:
        return {}
    server = next(iter(servers.values()))
    return server if isinstance(server, dict) else {}


def https(server):
    url = server.get("url")
    return isinstance(url, str) and url.startswith("https://") and len(url) > 8


def classify(fmt, url, digest, raw, extras, status="PASS", reverify=False):
    kind = {"skill_md": "skill_doc", "agent_plugin_v1": "plugin", "mcp_json": "mcp"}.get(fmt)
    if not kind:
        return ""
    def grade(**kw):
        return assign_security_tier(kind, scan_status=status, **kw)[0]
    if reverify and status != "BLOCK":
        status = "WARN"
    if status != "PASS" or not isinstance(raw, str) or not raw.strip() or not isinstance(extras, dict) or not all(isinstance(v, str) for v in extras.values()):
        return grade(warn_count=1)
    if kind == "skill_doc":
        try:
            check_skill(url, digest, raw, extras)
        except PermissionError:
            return grade(warn_count=1)
        if any(not skill_document(k) for k in extras):
            kind = "skill_script"
            return grade(script_risk=notice(url, digest)["risk"])
        return grade()
    try:
        body = json.loads(raw)
        if not isinstance(body, dict) or not body:
            return grade(warn_count=1)
        if kind == "plugin":
            keys = set(body)
            if keys & {"hooks", "permissions", "env", "command", "scripts", "headers", "credentials"}:
                return grade(runtime_level="sensitive")
            if keys - {"$schema", "name", "version", "description", "author", "homepage", "repository", "license", "keywords"} or not isinstance(body.get("name"), str) or not body["name"]:
                return grade(warn_count=1)
            if any(k != "mcp.json" and not skill_document(k) for k in extras):
                return grade(warn_count=1)
            if "mcp.json" not in extras:
                return grade(runtime_level="docs")
            server = endpoint(json.loads(extras["mcp.json"]))
            if set(server) & {"env", "headers", "command", "credentials"}:
                return grade(runtime_level="sensitive")
            if set(server) <= {"type", "url"} and https(server):
                return grade(runtime_level="low")
            return grade(warn_count=1)
        server = endpoint(body)
        if https(server) and "command" not in server:
            return grade(verdict="PASS_REMOTE_HTTPS")
        args = server.get("args")
        if server.get("command") in ("npx", "uvx") and "url" not in server and isinstance(args, list):
            args = [a for a in args if a not in ("-y", "--yes")]
            if args and isinstance(args[0], str) and re.fullmatch(r"(?:@[\w.-]+/)?[\w.-]+(?:(?:@|==)[\w.*^~-]+)?", args[0]):
                sep = "@" if server["command"] == "npx" else "=="
                pinned = re.search(sep + r"[0-9]+\.[0-9]+\.[0-9]+$", args[0])
                return grade(verdict="PASS_LOCAL_STDIO", unpinned_stdio=not pinned)
    except (ValueError, AttributeError, TypeError):
        pass
    return grade(warn_count=1)


def tool_tier(tool):
    return classify(tool["format_type"], tool["repo_url"], tool["provenance"]["sha256"],
                    tool["manifest_content"], tool["extra_files"], tool.get("security_status", "PASS"),
                    tool.get("needs_reverify", False))


def row_tier(row, version=None):
    v = row if version is None else version
    try:
        manifest = json.loads(v["manifest_json"])
        extras = manifest.get("_extra_files", {}) if isinstance(manifest, dict) else None
    except (TypeError, ValueError):
        extras = None
    return classify(row["format_type"], row["repo_url"], v["version_digest"], v["raw_content"],
                    extras,
                    v["security_status"], v["needs_reverify"])
