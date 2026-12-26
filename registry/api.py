"""REST API server implementing AGENTS.md section 5 endpoints using Python stdlib."""

from __future__ import annotations

import json
from registry.tiers import row_tier
from registry.script_review import notice
import pathlib
import re
import sqlite3
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any, Optional
from urllib.parse import parse_qs, unquote, urlparse

from registry.agents import audit_package, audit_contents, detect_local_agents, install_package_for_agent
from registry.db import DEFAULT_DB_PATH, connect
from registry.feedback import FeedbackError, RateLimitError, aggregate_version_feedback, record_feedback
from registry.rotator import get_featured_for_date

WEB_DIR = pathlib.Path(__file__).resolve().parent.parent / "web"

_PLUGIN_DETAIL_RE = re.compile(r"^/v1/plugins/([^/]+)$")
_CLI_RESOLVE_RE = re.compile(r"^/v1/cli/resolve/([^/]+)$")


def query_plugins(
    conn: sqlite3.Connection,
    *,
    q: str = "",
    category: str = "",
    format_type: str = "",
    security: str = "",
    include_duplicates: bool = False,
) -> list[dict[str, Any]]:
    sql = """
        SELECT p.id, p.slug, p.repo_url, p.name, p.description, p.category,
               p.format_type, p.is_fork, p.canonical_id, p.github_stars,
               p.stars_delta_30d, p.last_commit_at, p.has_license,
               v.id AS version_id, v.version_digest, v.security_status,
               v.needs_reverify, v.scanned_at, v.raw_content, v.manifest_json, json_extract(v.manifest_json,'$._source') AS provenance
        FROM plugins p
        JOIN plugin_versions v ON v.id = (
            SELECT id FROM plugin_versions
            WHERE plugin_id = p.id
            ORDER BY scanned_at DESC, rowid DESC
            LIMIT 1
        )
        WHERE 1=1
    """
    params: list[Any] = []
    if not include_duplicates:
        sql += " AND p.canonical_id IS NULL"
    if q:
        like = f"%{q}%"
        sql += " AND (p.name LIKE ? OR p.description LIKE ? OR p.slug LIKE ?)"
        params.extend([like, like, like])
    if category:
        sql += " AND p.category = ?"
        params.append(category)
    if format_type:
        sql += " AND p.format_type = ?"
        params.append(format_type)
    if security:
        sql += " AND v.security_status = ?"
        params.append(security.upper())

    sql += " ORDER BY p.stars_delta_30d DESC, p.github_stars DESC"
    rows = conn.execute(sql, params).fetchall()
    results: list[dict[str, Any]] = []
    for row in rows:
        fb = aggregate_version_feedback(conn, row["version_id"])
        results.append(
            {
                "id": row["id"],
                "slug": row["slug"],
                "repo_url": row["repo_url"],
                "name": row["name"],
                "description": row["description"],
                "category": row["category"],
                "format_type": row["format_type"],
                "is_fork": bool(row["is_fork"]),
                "canonical_id": row["canonical_id"],
                "github_stars": row["github_stars"],
                "stars_delta_30d": row["stars_delta_30d"],
                "last_commit_at": row["last_commit_at"],
                "scanned_at": row["scanned_at"],
                "has_license": bool(row["has_license"]),
                "version_digest": row["version_digest"],
                "provenance": json.loads(row["provenance"] or "null"),
                "security_tier": row_tier(row),
                "script_review": notice(row["repo_url"], row["version_digest"]),
                "security_status": row["security_status"],
                "needs_reverify": bool(row["needs_reverify"]),
                "pass_rate": fb["pass_rate"],
                "wilson_lower_bound": fb["wilson_lower_bound"],
                "feedback_events": fb["events"],
            }
        )
    return results


def get_plugin_detail(conn: sqlite3.Connection, plugin_id_or_slug: str) -> Optional[dict[str, Any]]:
    row = conn.execute(
        "SELECT * FROM plugins WHERE (id = ? OR slug = ?) AND canonical_id IS NOT id",
        (plugin_id_or_slug, plugin_id_or_slug),
    ).fetchone()
    if not row:
        return None
    version = conn.execute(
        """
        SELECT * FROM plugin_versions
        WHERE plugin_id = ?
        ORDER BY scanned_at DESC, rowid DESC
        LIMIT 1
        """,
        (row["id"],),
    ).fetchone()
    if not version:
        return None

    fb = aggregate_version_feedback(conn, version["id"])
    return {
        "id": row["id"],
        "slug": row["slug"],
        "repo_url": row["repo_url"],
        "name": row["name"],
        "description": row["description"],
        "category": row["category"],
        "format_type": row["format_type"],
        "is_fork": bool(row["is_fork"]),
        "canonical_id": row["canonical_id"],
        "github_stars": row["github_stars"],
        "stars_delta_30d": row["stars_delta_30d"],
        "last_commit_at": row["last_commit_at"],
        "has_license": bool(row["has_license"]),
        "security_tier": row_tier(row, version),
        "script_review": notice(row["repo_url"], version["version_digest"]),
        "latest_version": {
            "id": version["id"],
            "version_digest": version["version_digest"],
            "manifest": {k: v for k, v in json.loads(version["manifest_json"]).items() if k != "_extra_files"},
            "security_status": version["security_status"],
            "security_notes": [{k: v for k, v in note.items() if k != "matched"} for note in json.loads(version["security_notes"] or "[]") if isinstance(note, dict)],
            "needs_reverify": bool(version["needs_reverify"]),
            "scanned_at": version["scanned_at"],
        },
        "feedback": fb,
    }


def resolve_cli_package(
    conn: sqlite3.Connection,
    slug: str,
    version_digest: Optional[str] = None,
) -> Optional[dict[str, Any]]:
    row = conn.execute(
        "SELECT id, slug, name, format_type, repo_url, canonical_id FROM plugins WHERE (slug = ? OR id = ?) AND canonical_id IS NOT id",
        (slug, slug),
    ).fetchone()
    if not row:
        return None
    target_plugin_id = row["canonical_id"] or row["id"]
    if version_digest:
        version = conn.execute(
            "SELECT * FROM plugin_versions WHERE plugin_id = ? AND version_digest = ?",
            (target_plugin_id, version_digest),
        ).fetchone()
    else:
        version = conn.execute(
            """
            SELECT * FROM plugin_versions
            WHERE plugin_id = ?
            ORDER BY scanned_at DESC, rowid DESC
            LIMIT 1
            """,
            (target_plugin_id,),
        ).fetchone()
    if not version:
        return None

    filename = {
        "skill_md": "SKILL.md",
        "mcp_json": "mcp.json",
        "agent_plugin_v1": "plugin.json",
        "dsh_bundle": "package.json",
    }.get(row["format_type"], "manifest.txt")

    manifest_obj = json.loads(version["manifest_json"])
    files: dict[str, str] = {filename: version["raw_content"]}
    extra_files = manifest_obj.get("_extra_files")
    if isinstance(extra_files, dict):
        for rel_path, content in extra_files.items():
            if isinstance(rel_path, str) and isinstance(content, str):
                files[rel_path] = content

    public_manifest = {k: v for k, v in manifest_obj.items() if k != "_extra_files"}

    return {
        "slug": row["slug"],
        "name": row["name"],
        "repo_url": row["repo_url"],
        "format_type": row["format_type"],
        "version_digest": version["version_digest"],
        "security_status": version["security_status"],
        "needs_reverify": bool(version["needs_reverify"]),
        "files": files,
        "manifest": public_manifest,
    }


def make_handler(db_path: str | pathlib.Path) -> type[BaseHTTPRequestHandler]:
    class RegistryHandler(BaseHTTPRequestHandler):
        def _send_json(self, status: int, payload: Any) -> None:
            body = json.dumps(payload, ensure_ascii=False, indent=2).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_OPTIONS(self) -> None:
            self._send_json(HTTPStatus.NO_CONTENT, {})

        def do_GET(self) -> None:
            parsed = urlparse(self.path)
            path = parsed.path
            qs = parse_qs(parsed.query)

            assets = {
                "/": ("index.html", "text/html"),
                "/index.html": ("index.html", "text/html"),
                "/storefront.js": ("storefront.js", "text/javascript"),
                "/daybook.js": ("daybook.js", "text/javascript"),
                "/icon.svg": ("icon.svg", "image/svg+xml"),
            }
            if path in assets:
                filename, mime = assets[path]
                index_file = WEB_DIR / filename
                if index_file.exists():
                    data = index_file.read_bytes()
                    self.send_response(HTTPStatus.OK)
                    self.send_header("Content-Type", f"{mime}; charset=utf-8")
                    self.send_header("Content-Length", str(len(data)))
                    self.end_headers()
                    self.wfile.write(data)
                    return

            conn = connect(db_path)
            try:
                if path == "/v1/health":
                    self._send_json(HTTPStatus.OK, {"status": "ok"})
                    return

                if path == "/v1/agents/local":
                    only_detected = qs.get("only_detected", ["false"])[0].lower() == "true"
                    agents = detect_local_agents(only_detected=only_detected)
                    self._send_json(
                        HTTPStatus.OK,
                        {
                            "agents": agents,
                            "detected_count": sum(1 for a in agents if a["detected"]),
                        },
                    )
                    return

                if path == "/v1/plugins":
                    items = query_plugins(
                        conn,
                        q=qs.get("q", [""])[0],
                        category=qs.get("category", [""])[0],
                        format_type=qs.get("format", [""])[0],
                        security=qs.get("security", [""])[0],
                        include_duplicates=qs.get("include_duplicates", ["false"])[0].lower() == "true",
                    )
                    self._send_json(HTTPStatus.OK, {"items": items, "count": len(items)})
                    return

                if path == "/v1/featured/today":
                    date_param = qs.get("date", [None])[0]
                    self._send_json(HTTPStatus.OK, get_featured_for_date(conn, date_param))
                    return

                m_detail = _PLUGIN_DETAIL_RE.match(path)
                if m_detail:
                    detail = get_plugin_detail(conn, unquote(m_detail.group(1)))
                    if not detail:
                        self._send_json(HTTPStatus.NOT_FOUND, {"error": "plugin not found"})
                        return
                    self._send_json(HTTPStatus.OK, detail)
                    return

                m_cli = _CLI_RESOLVE_RE.match(path)
                if m_cli:
                    digest = qs.get("digest", [None])[0]
                    pkg = resolve_cli_package(conn, unquote(m_cli.group(1)), digest)
                    if not pkg:
                        self._send_json(HTTPStatus.NOT_FOUND, {"error": "plugin or version not found"})
                        return
                    try:
                        audit_package(pkg)
                    except (PermissionError, ValueError):
                        self._send_json(HTTPStatus.FORBIDDEN, {"error": "Version unavailable for safety reasons"})
                        return
                    self._send_json(HTTPStatus.OK, pkg)
                    return

                self._send_json(HTTPStatus.NOT_FOUND, {"error": "endpoint not found"})
            finally:
                conn.close()

        def do_POST(self) -> None:
            parsed = urlparse(self.path)
            if parsed.path not in ("/v1/feedback", "/v1/agents/install"):
                self._send_json(HTTPStatus.NOT_FOUND, {"error": "endpoint not found"})
                return

            try:
                length = int(self.headers.get("Content-Length", "0"))
                if not 0 <= length <= 65536:
                    raise ValueError
            except ValueError:
                self._send_json(HTTPStatus.BAD_REQUEST, {"error": "invalid request size"})
                return
            raw_body = self.rfile.read(length) if length > 0 else b"{}"
            try:
                body = json.loads(raw_body.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError):
                self._send_json(HTTPStatus.BAD_REQUEST, {"error": "invalid JSON body"})
                return

            if not isinstance(body, dict):
                self._send_json(HTTPStatus.BAD_REQUEST, {"error": "expected JSON object"})
                return
            conn = connect(db_path)
            try:
                if parsed.path == "/v1/agents/install":
                    host = self.headers.get("Host", "")
                    port = self.server.server_port
                    if (self.client_address[0] not in ("127.0.0.1", "::1")
                            or host not in (f"localhost:{port}", f"127.0.0.1:{port}")
                            or self.headers.get("Origin", f"http://{host}") != f"http://{host}"
                            or self.headers.get_content_type() != "application/json"
                            or body.get("allow_blocked", False) is not False):
                        raise PermissionError("Installation requires a local same-origin JSON request")
                    if any(not isinstance(body[k], str) for k in ("slug","agent_id","scope","dsh_profile","digest") if k in body):
                        raise ValueError("Invalid installation parameters")
                    slug = (body.get("slug") or "").strip()
                    agent_id = (body.get("agent_id") or "").strip()
                    digest = body.get("digest") or None
                    scope = body.get("scope", "user")
                    dsh_profile = (body.get("dsh_profile") or "web").strip()
                    if not slug or not agent_id:
                        self._send_json(HTTPStatus.BAD_REQUEST, {"error": "slug and agent_id are required"})
                        return
                    pkg = resolve_cli_package(conn, slug, digest)
                    if not pkg:
                        self._send_json(HTTPStatus.NOT_FOUND, {"error": "plugin or version not found"})
                        return
                    result = install_package_for_agent(
                        pkg,
                        agent_id,
                        scope=scope,
                        dsh_profile=dsh_profile,
                    )
                    self._send_json(HTTPStatus.OK, result)
                    return

                voter_id = body.get("voter_id") or self.client_address[0]
                event = record_feedback(
                    conn,
                    plugin_id=body.get("plugin_id"),
                    version_digest=body.get("version_digest", ""),
                    client_runtime=body.get("client_runtime", ""),
                    sandbox_level=body.get("sandbox_level"),
                    outcome=body.get("outcome", ""),
                    fail_reason=body.get("fail_reason"),
                    voter_tier=body.get("voter_tier", "anon"),
                    voter_id=voter_id,
                )
                self._send_json(HTTPStatus.CREATED, event)
            except PermissionError as exc:
                self._send_json(HTTPStatus.FORBIDDEN, {"error": str(exc)})
            except FeedbackError as exc:
                self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc)})
            except ValueError as exc:
                self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc)})
            except RateLimitError as exc:
                self._send_json(HTTPStatus.TOO_MANY_REQUESTS, {"error": str(exc)})
            finally:
                conn.close()

        def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
            return

    return RegistryHandler


def recheck_history(db):
    from registry.safety import policy
    revoked = set(policy().get("revoked", []))
    rows = db.execute("""SELECT p.slug,v.id,v.version_digest FROM plugins p
                         JOIN plugin_versions v ON p.id=v.plugin_id
                         WHERE p.canonical_id IS NULL AND v.security_status='PASS'""").fetchall()
    for slug, version, digest in rows:
        try:
            pkg = resolve_cli_package(db, slug, digest)
            aliases = audit_contents({**pkg, "needs_reverify": False})
            if revoked.isdisjoint(aliases):
                continue
        except (TypeError, ValueError, PermissionError):
            pass
        db.execute("UPDATE plugin_versions SET security_status='BLOCK', needs_reverify=1 WHERE id=?", (version,))


def load_catalog(db):
    """Replace a verified catalog atomically, including its provenance records."""
    from registry.catalog import snapshot

    tools = snapshot()
    db.execute("SAVEPOINT lyrito_catalog")
    try:
        _apply_catalog(db, tools)
        db.execute("RELEASE lyrito_catalog")
    except BaseException:
        db.execute("ROLLBACK TO lyrito_catalog")
        db.execute("RELEASE lyrito_catalog")
        raise


def _apply_catalog(db, tools):
    from registry.ingestion import RawPluginPayload, ingest_payload

    db.execute(pathlib.Path(__file__).with_name("retire_examples.sql").read_text(encoding="utf8"))
    db.execute("UPDATE plugins SET canonical_id=id WHERE repo_url GLOB 'https://github.com/*/*/tree/*'")
    for tool in tools:
        url = tool["repo_url"]
        base, tail = url.split("/tree/")
        path = tail.split("/", 1)[1]
        if base == "https://github.com/obsidianmd/obsidian-skills":
            db.execute("UPDATE plugins SET repo_url=? WHERE repo_url GLOB ? AND NOT EXISTS (SELECT 1 FROM plugins WHERE repo_url=?)",
                       (url, "https://github.com/kepano/obsidian-skills/tree/" + "?" * 40 + "/" + path, url))
        db.execute("UPDATE plugins SET repo_url=? WHERE repo_url GLOB ?",
                   (url, base + "/tree/" + "?" * 40 + "/" + path))
        tool = tool.copy()
        source = tool.pop("provenance", None)
        result = ingest_payload(db, RawPluginPayload(**tool), _catalog_batch=True)
        db.execute("UPDATE plugin_versions SET manifest_json=json_set(manifest_json,'$._source',json(?)) WHERE id=?",
                   (json.dumps(source), result["version_id"]))


def create_server(
    db_path: str | pathlib.Path = DEFAULT_DB_PATH,
    host: str = "127.0.0.1",
    port: int = 8080,
) -> ThreadingHTTPServer:
    from registry.db import init_db
    from registry.ingestion import RawPluginPayload, ingest_payload

    db = init_db(db_path)
    try:
        with db:
            load_catalog(db)
            recheck_history(db)
    finally:
        db.close()
    return ThreadingHTTPServer((host, port), make_handler(db_path))
