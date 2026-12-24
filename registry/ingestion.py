"""GitHub ingestion pipeline, manifest parsers (SKILL.md / mcp.json / plugin.json), and idempotent upserts."""

from __future__ import annotations

import json
import os
import re
import sqlite3
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Any, Optional

from registry.db import make_slug
from registry.dedup import compute_digest, compute_simhash, find_canonical_plugin
from registry.scanner import scan_content

_FRONTMATTER_RE = re.compile(r"^---\s*\n(.*?)\n---\s*\n?(.*)$", re.DOTALL)


@dataclass
class RawPluginPayload:
    repo_url: str
    name: str
    description: str
    category: str
    format_type: str  # skill_md | mcp_json | agent_plugin_v1
    manifest_content: str
    is_fork: bool = False
    parent_repo_url: Optional[str] = None
    github_stars: int = 0
    stars_delta_30d: int = 0
    last_commit_at: Optional[str] = None
    has_license: bool = False
    extra_files: dict[str, str] = field(default_factory=dict)


def _parse_simple_yaml_frontmatter(block: str) -> dict[str, str]:
    data: dict[str, str] = {}
    for line in block.splitlines():
        if ":" not in line:
            continue
        key, value = line.split(":", 1)
        key = key.strip()
        value = value.strip().strip('"').strip("'")
        if key:
            data[key] = value
    return data


def parse_skill_md(content: str) -> dict[str, Any]:
    """Parse SKILL.md YAML frontmatter + markdown body into unified manifest dict."""
    match = _FRONTMATTER_RE.match(content.strip())
    if match:
        meta = _parse_simple_yaml_frontmatter(match.group(1))
        body = match.group(2).strip()
    else:
        meta = {}
        body = content.strip()
    return {
        "format": "skill_md",
        "name": meta.get("name", ""),
        "description": meta.get("description", ""),
        "category": meta.get("category", "automation"),
        "body_preview": body[:500],
        "has_examples": ("```" in body) or ("example" in body.lower()),
    }


def parse_mcp_json(content: str) -> dict[str, Any]:
    """Parse mcp.json into unified manifest dict."""
    obj = json.loads(content)
    servers = obj.get("mcpServers", obj.get("servers", {}))
    return {
        "format": "mcp_json",
        "name": obj.get("name", ""),
        "description": obj.get("description", ""),
        "category": obj.get("category", "automation"),
        "servers": list(servers.keys()) if isinstance(servers, dict) else [],
        "has_examples": bool(obj.get("examples")) or bool(servers),
    }


def parse_plugin_json(content: str) -> dict[str, Any]:
    """Parse plugin.json (Agent Plugins 1.0.0) into unified manifest dict."""
    obj = json.loads(content)
    return {
        "format": "agent_plugin_v1",
        "schema_version": obj.get("schema_version", obj.get("version", "1.0.0")),
        "name": obj.get("name", ""),
        "description": obj.get("description", ""),
        "category": obj.get("category", "automation"),
        "entrypoints": obj.get("entrypoints", obj.get("tools", [])),
        "has_examples": bool(obj.get("examples")) or bool(obj.get("usage")),
    }


def parse_dsh_bundle(content: str) -> dict[str, Any]:
    """Parse DeepSeek Harness (DSH) bundle package.json into unified manifest dict."""
    obj = json.loads(content)
    dsh = obj.get("dsh")
    if not isinstance(dsh, dict) or not isinstance(dsh.get("bundle"), dict):
        raise ValueError("DeepSeek Harness bundle package.json must declare dsh.bundle")

    bundle = dsh["bundle"]
    raw_patch = bundle.get("patch")
    if isinstance(raw_patch, str) and raw_patch.strip():
        patches = [raw_patch.strip()]
    elif isinstance(raw_patch, list) and all(isinstance(p, str) and p.strip() for p in raw_patch):
        patches = [p.strip() for p in raw_patch]
    else:
        raise ValueError("dsh.bundle.patch must be a non-empty string or list of patch file paths")

    engines = obj.get("engines") if isinstance(obj.get("engines"), dict) else {}
    client = dsh.get("client") if isinstance(dsh.get("client"), dict) else None
    peers = obj.get("peerDependencies") if isinstance(obj.get("peerDependencies"), dict) else {}
    keywords = obj.get("keywords") if isinstance(obj.get("keywords"), list) else []

    return {
        "format": "dsh_bundle",
        "name": obj.get("name", ""),
        "version": obj.get("version", "0.1.0"),
        "description": obj.get("description", ""),
        "category": obj.get("category") or (keywords[0] if keywords else "automation"),
        "main": obj.get("main", "index.js"),
        "patches": patches,
        "has_client_half": client is not None,
        "engines_dsh": engines.get("dsh"),
        "peer_dependencies": list(peers.keys()),
        "has_examples": bool(patches) and bool(obj.get("main") or obj.get("exports")),
    }


def parse_manifest(format_type: str, content: str) -> dict[str, Any]:
    if format_type == "skill_md":
        return parse_skill_md(content)
    if format_type == "mcp_json":
        return parse_mcp_json(content)
    if format_type == "agent_plugin_v1":
        return parse_plugin_json(content)
    if format_type == "dsh_bundle":
        return parse_dsh_bundle(content)
    raise ValueError(f"Unsupported format_type: {format_type}")


def compute_doc_completeness(description: str, manifest: dict[str, Any], raw_content: str) -> float:
    score = 0.0
    if len((description or "").strip()) >= 20:
        score += 0.35
    if len(raw_content.strip()) >= 120:
        score += 0.25
    if manifest.get("has_examples"):
        score += 0.25
    if manifest.get("name"):
        score += 0.15
    return round(min(1.0, score), 3)


def _bundle_text_for_hash_and_scan(payload: RawPluginPayload) -> str:
    if not payload.extra_files:
        return payload.manifest_content
    parts = [payload.manifest_content]
    for rel_path in sorted(payload.extra_files):
        parts.append(f"\n--- FILE: {rel_path} ---\n{payload.extra_files[rel_path]}")
    return "".join(parts)


def ingest_payload(
    conn: sqlite3.Connection,
    payload: RawPluginPayload,
    *,
    now: Optional[datetime] = None,
    _catalog_batch: bool = False,
) -> dict[str, Any]:
    """Idempotently ingest a plugin payload: parse, hash, scan, circuit-break, and dedup."""
    current_time = (now or datetime.now(timezone.utc)).isoformat()
    manifest = parse_manifest(payload.format_type, payload.manifest_content)
    if "_extra_files" in manifest or "_source" in manifest:
        raise ValueError("Reserved manifest field")
    if payload.extra_files:
        manifest["_extra_files"] = dict(payload.extra_files)
    name = payload.name or manifest.get("name") or make_slug("", payload.repo_url)
    description = payload.description or manifest.get("description") or ""
    category = payload.category or manifest.get("category") or "automation"

    combined_content = _bundle_text_for_hash_and_scan(payload)
    version_digest = compute_digest(combined_content)
    if payload.format_type == "skill_md":
        from .script_review import check_skill
        check_skill(payload.repo_url, version_digest, payload.manifest_content, payload.extra_files or {})
    doc_completeness = compute_doc_completeness(description, manifest, combined_content)

    # 1. Upsert plugin row
    existing = conn.execute(
        "SELECT id, slug FROM plugins WHERE repo_url = ?",
        (payload.repo_url,),
    ).fetchone()

    if existing:
        plugin_id = existing["id"]
        slug = existing["slug"]
        conn.execute(
            """
            UPDATE plugins
            SET name = ?, description = ?, category = ?, format_type = ?,
                is_fork = ?, github_stars = ?, stars_delta_30d = ?,
                last_commit_at = ?, has_license = ?, doc_completeness = ?
            WHERE id = ?
            """,
            (
                name,
                description,
                category,
                payload.format_type,
                int(payload.is_fork),
                payload.github_stars,
                payload.stars_delta_30d,
                payload.last_commit_at or current_time,
                int(payload.has_license),
                doc_completeness,
                plugin_id,
            ),
        )
    else:
        plugin_id = str(uuid.uuid4())
        slug = make_slug(name, payload.repo_url)
        # Ensure slug uniqueness
        suffix = 2
        base_slug = slug
        while conn.execute("SELECT 1 FROM plugins WHERE slug = ?", (slug,)).fetchone():
            slug = f"{base_slug}-{suffix}"
            suffix += 1
        conn.execute(
            """
            INSERT INTO plugins (
                id, slug, repo_url, name, description, category, format_type,
                is_fork, github_stars, stars_delta_30d, last_commit_at,
                has_license, doc_completeness, created_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                plugin_id,
                slug,
                payload.repo_url,
                name,
                description,
                category,
                payload.format_type,
                int(payload.is_fork),
                payload.github_stars,
                payload.stars_delta_30d,
                payload.last_commit_at or current_time,
                int(payload.has_license),
                doc_completeness,
                current_time,
            ),
        )

    # 2. Check if this exact (plugin_id, version_digest) was already scanned (idempotency)
    existing_version = conn.execute(
        """
        SELECT id, security_status, needs_reverify, simhash
        FROM plugin_versions
        WHERE plugin_id = ? AND version_digest = ?
        """,
        (plugin_id, version_digest),
    ).fetchone()

    # Signed catalogs are already deduplicated and commit as a unit in load_catalog.
    if existing_version:
        canonical_id = None if _catalog_batch else find_canonical_plugin(
            conn,
            plugin_id=plugin_id,
            version_digest=version_digest,
            simhash=existing_version["simhash"],
            is_fork=payload.is_fork,
            parent_repo_url=payload.parent_repo_url,
        )
        conn.execute("UPDATE plugins SET canonical_id = ? WHERE id = ?", (canonical_id, plugin_id))
        if not _catalog_batch:
            conn.commit()
        return {
            "plugin_id": plugin_id,
            "slug": slug,
            "version_id": existing_version["id"],
            "version_digest": version_digest,
            "security_status": existing_version["security_status"],
            "needs_reverify": bool(existing_version["needs_reverify"]),
            "canonical_id": canonical_id,
            "skipped_existing_version": True,
        }

    # 3. Load previous version for cross-version high-risk diff circuit breaker
    prev_version = conn.execute(
        """
        SELECT security_status, security_notes
        FROM plugin_versions
        WHERE plugin_id = ?
        ORDER BY scanned_at DESC, rowid DESC
        LIMIT 1
        """,
        (plugin_id,),
    ).fetchone()

    prev_status = prev_version["security_status"] if prev_version else None
    prev_findings = (
        json.loads(prev_version["security_notes"])
        if prev_version and prev_version["security_notes"]
        else None
    )

    scan = scan_content(
        combined_content,
        previous_status=prev_status,
        previous_findings=prev_findings,
    )

    simhash = compute_simhash(combined_content)
    version_id = str(uuid.uuid4())
    conn.execute(
        """
        INSERT INTO plugin_versions (
            id, plugin_id, version_digest, manifest_json, raw_content,
            simhash, security_status, security_notes, needs_reverify, scanned_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        """,
        (
            version_id,
            plugin_id,
            version_digest,
            json.dumps(manifest, ensure_ascii=False),
            payload.manifest_content,
            simhash,
            scan.status,
            json.dumps(scan.findings, ensure_ascii=False),
            int(scan.needs_reverify),
            current_time,
        ),
    )

    # 4. Deduplication & canonical merge
    canonical_id = None if _catalog_batch else find_canonical_plugin(
        conn,
        plugin_id=plugin_id,
        version_digest=version_digest,
        simhash=simhash,
        is_fork=payload.is_fork,
        parent_repo_url=payload.parent_repo_url,
    )
    conn.execute("UPDATE plugins SET canonical_id = ? WHERE id = ?", (canonical_id, plugin_id))
    if not _catalog_batch:
        conn.commit()

    return {
        "plugin_id": plugin_id,
        "slug": slug,
        "version_id": version_id,
        "version_digest": version_digest,
        "security_status": scan.status,
        "needs_reverify": scan.needs_reverify,
        "canonical_id": canonical_id,
        "skipped_existing_version": False,
    }


def fetch_github_search(
    query: str = "SKILL.md OR mcp.json in:path",
    *,
    per_page: int = 10,
    max_retries: int = 3,
    token_env: str = "GITHUB_TOKEN",
) -> list[dict[str, Any]]:
    """Query GitHub Search API with exponential backoff and env-based token (never hardcoded)."""
    token = os.environ.get(token_env, "").strip()
    url = (
        "https://api.github.com/search/repositories?"
        + urllib.parse.urlencode({"q": query, "sort": "updated", "per_page": per_page})
    )
    headers = {
        "Accept": "application/vnd.github+json",
        "User-Agent": "lyrito-registry/0.1",
    }
    if token:
        headers["Authorization"] = f"Bearer {token}"

    delay = 1.0
    for attempt in range(max_retries):
        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=15) as resp:
                data = json.loads(resp.read().decode("utf-8"))
                return data.get("items", [])
        except urllib.error.HTTPError as exc:
            if exc.code in (403, 429) and attempt < max_retries - 1:
                time.sleep(delay)
                delay *= 2
                continue
            raise
    return []
