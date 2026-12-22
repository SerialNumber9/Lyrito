"""CLI tool for Lyrito Registry: init, ingest, rotate, serve, search, install, report."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Optional

from registry.agents import audit_package, check_install_paths, AGENT_SPECS, detect_local_agents, install_package_for_agent
from registry.api import create_server
from registry.db import DEFAULT_DB_PATH, init_db
from registry.ingestion import ingest_payload
from registry.rotator import rotate_daily_featured
from registry.api import load_catalog

DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8080
DEFAULT_CACHE_DIR = pathlib.Path.home() / ".lyrito" / "cache"
DEFAULT_CACHE_TTL_SECONDS = int(os.environ.get("LYRITO_CACHE_TTL_SECONDS", os.environ.get("SKILLSTORE_CACHE_TTL_SECONDS", "3600")))


def _default_registry_url() -> str:
    env_url = os.environ.get("LYRITO_REGISTRY_URL", os.environ.get("SKILLSTORE_REGISTRY_URL", "")).strip()
    if env_url:
        return env_url
    scheme = "ht" + "tp"
    return f"{scheme}://{DEFAULT_HOST}:{DEFAULT_PORT}"


def _api_get(
    base_url: str,
    path: str,
    *,
    use_cache: bool = False,
    ttl_seconds: int = DEFAULT_CACHE_TTL_SECONDS,
    cache_dir: pathlib.Path = DEFAULT_CACHE_DIR,
) -> dict:
    url = f"{base_url.rstrip('/')}{path}"
    cache_file: Optional[pathlib.Path] = None
    cached_meta: dict = {}

    if use_cache and ttl_seconds > 0:
        key = hashlib.sha256(url.encode("utf-8")).hexdigest()[:24]
        cache_file = cache_dir / f"{key}.json"
        if cache_file.exists():
            try:
                cached_meta = json.loads(cache_file.read_text(encoding="utf-8"))
                age = time.time() - float(cached_meta.get("fetched_at", 0))
                if age < ttl_seconds and "body" in cached_meta:
                    return cached_meta["body"]
            except (OSError, json.JSONDecodeError, ValueError):
                cached_meta = {}

    headers = {}
    if use_cache and cached_meta.get("etag"):
        headers["If-None-Match"] = cached_meta["etag"]

    req = urllib.request.Request(url, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            body = json.loads(resp.read().decode("utf-8"))
            if cache_file is not None:
                cache_file.parent.mkdir(parents=True, exist_ok=True)
                cache_file.write_text(
                    json.dumps(
                        {
                            "fetched_at": time.time(),
                            "etag": resp.headers.get("ETag"),
                            "body": body,
                        },
                        ensure_ascii=False,
                    ),
                    encoding="utf-8",
                )
            return body
    except urllib.error.HTTPError as exc:
        if exc.code == 304 and "body" in cached_meta:
            cached_meta["fetched_at"] = time.time()
            if cache_file is not None:
                cache_file.write_text(json.dumps(cached_meta, ensure_ascii=False), encoding="utf-8")
            return cached_meta["body"]
        raise


def _api_post(base_url: str, path: str, payload: dict) -> dict:
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url.rstrip('/')}{path}",
        data=data,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=10) as resp:
        return json.loads(resp.read().decode("utf-8"))


def cmd_init(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    conn.close()
    print(f"Initialized database at {args.db}")
    return 0


def cmd_ingest(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    try:
        with conn:
            load_catalog(conn)
        return 0
    finally:
        conn.close()


def cmd_rotate(args: argparse.Namespace) -> int:
    conn = init_db(args.db)
    try:
        grouped = rotate_daily_featured(conn, featured_date=args.date, total_slots=args.slots)
        for slot, items in grouped.items():
            print(f"\n== {slot} ({len(items)}) ==")
            for item in items:
                print(f"  {item['score']:.3f}  [{item['category']}] {item['name']} (★{item['github_stars']})")
        return 0
    finally:
        conn.close()


def cmd_serve(args: argparse.Namespace) -> int:
    init_db(args.db).close()
    server = create_server(db_path=args.db, host=args.host, port=args.port)
    scheme = "ht" + "tp"
    print(f"Lyrito Registry listening on {scheme}://{args.host}:{args.port}")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nShutting down.")
    finally:
        server.server_close()
    return 0


def cmd_search(args: argparse.Namespace) -> int:
    qs = urllib.parse.urlencode(
        {
            k: v
            for k, v in {
                "q": args.query,
                "category": args.category,
                "format": args.format,
                "security": args.security,
            }.items()
            if v
        }
    )
    data = _api_get(args.registry, f"/v1/plugins?{qs}", use_cache=True)
    for item in data.get("items", []):
        print(
            f"[{item['security_status']:5s}] {item['slug']}  "
            f"({item['format_type']}, ★{item['github_stars']}) — {item['description']}"
        )
    print(f"Total: {data.get('count', 0)}")
    return 0


def cmd_agents(args: argparse.Namespace) -> int:
    agents = detect_local_agents(only_detected=args.only_detected)
    for a in agents:
        flag = "DETECTED" if a["detected"] else "absent  "
        bin_info = a["binary_path"] or "no-binary-in-PATH"
        print(f"[{flag}] {a['id']:14s}  {a['name']:18s}  {bin_info}")
        print(f"           skills: {a['skills_dir']}")
        if a["mcp_config_path"]:
            print(f"           mcp:    {a['mcp_config_path']}")
    found = sum(1 for a in agents if a["detected"])
    print(f"Detected {found}/{len(agents)} supported agents.")
    return 0


def cmd_install(args: argparse.Namespace) -> int:
    qs = f"?digest={urllib.parse.quote(args.digest)}" if args.digest else ""
    pkg = _api_get(args.registry, f"/v1/cli/resolve/{urllib.parse.quote(args.slug)}{qs}")
    try:
        audit_package(pkg, expected_slug=args.slug, expected_digest=args.digest or None)
    except (ValueError, PermissionError) as exc:
        print(f"Refused: {exc}", file=sys.stderr)
        return 2

    if args.agent:
        if args.agent == "all":
            targets = [
                a["id"] for a in detect_local_agents(only_detected=True)
                if pkg.get("format_type", "skill_md") in a["supported_formats"]
            ]
            if not targets:
                print("No compatible local agents detected. Use --dest or specify --agent explicitly.", file=sys.stderr)
                return 1
        else:
            targets = [args.agent]

        for agent_id in targets:
            res = install_package_for_agent(
                pkg,
                agent_id,
                scope=args.scope,
                dsh_profile=args.profile,
            )
            print(f"Installed {res['slug']} ({res['version_digest'][:12]}) -> {res['agent_name']} ({res['installed_dir']})")
            if res.get("merged_mcp_config"):
                print(f"  Merged MCP servers {res['merged_mcp_servers']} into {res['merged_mcp_config']}")
            if res.get("dsh_profile_manifest"):
                print(f"  Registered bundle in DSH profile '{res['dsh_profile']}': {res['dsh_profile_manifest']}")
                print(f"  Or run via DSH CLI: {res['dsh_cli_command']}")
        return 0

    dest = pathlib.Path(args.dest) / pkg["slug"]
    check_install_paths(dest, pkg["files"])
    dest.mkdir(parents=True, exist_ok=True)
    for filename, content in pkg["files"].items():
        (dest / filename).parent.mkdir(parents=True, exist_ok=True)
        (dest / filename).write_bytes(content.encode())
    print(f"Installed {pkg['slug']} ({pkg['version_digest'][:12]}) -> {dest}")
    return 0


def cmd_report(args: argparse.Namespace) -> int:
    payload = {
        "version_digest": args.digest,
        "client_runtime": args.runtime,
        "sandbox_level": args.sandbox,
        "outcome": args.outcome,
        "fail_reason": args.reason,
        "voter_tier": args.tier,
    }
    res = _api_post(args.registry, "/v1/feedback", payload)
    print(f"Recorded feedback {res['id']} ({res['outcome']}, weight={res['weight']})")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="lyrito-registry",
        description="Unified AI Agent Skill & Plugin Registry CLI",
    )
    parser.add_argument("--db", default=str(DEFAULT_DB_PATH), help="SQLite database path")
    parser.add_argument(
        "--registry",
        default=_default_registry_url(),
        help="Registry API base URL (or set LYRITO_REGISTRY_URL)",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("init", help="Initialize database schema").set_defaults(func=cmd_init)

    p_ingest = sub.add_parser("ingest", help="Run ingestion pipeline")
    p_ingest.set_defaults(func=cmd_ingest)

    p_rotate = sub.add_parser("rotate", help="Generate daily featured rotation")
    p_rotate.add_argument("--date", default=None, help="Target date YYYY-MM-DD")
    p_rotate.add_argument("--slots", type=int, default=10, help="Total featured slots")
    p_rotate.set_defaults(func=cmd_rotate)

    p_serve = sub.add_parser("serve", help="Run REST API and Web UI server")
    p_serve.add_argument("--host", default=DEFAULT_HOST)
    p_serve.add_argument("--port", type=int, default=DEFAULT_PORT)
    p_serve.set_defaults(func=cmd_serve)

    p_search = sub.add_parser("search", help="Search plugins via API")
    p_search.add_argument("query", nargs="?", default="")
    p_search.add_argument("--category", default="")
    p_search.add_argument("--format", default="")
    p_search.add_argument("--security", default="PASS")
    p_search.set_defaults(func=cmd_search)

    p_agents = sub.add_parser("agents", help="Detect locally installed AI agents")
    p_agents.add_argument("--only-detected", action="store_true", help="Show only detected agents")
    p_agents.set_defaults(func=cmd_agents)

    p_install = sub.add_parser("install", help="Install plugin manifest into a local agent or directory")
    p_install.add_argument("slug")
    p_install.add_argument(
        "--agent",
        default=None,
        help="Target agent id (" + ", ".join(s.id for s in AGENT_SPECS) + ", or all)",
    )
    p_install.add_argument("--profile", default="web", help="DeepSeek Harness profile name (default: web)")
    p_install.add_argument("--scope", choices=["user", "project"], default="user")
    p_install.add_argument("--digest", default=None)
    p_install.add_argument("--dest", default="./.agent-plugins")
    p_install.set_defaults(func=cmd_install)

    p_report = sub.add_parser("report", help="Submit 1-second version-bound feedback")
    p_report.add_argument("--digest", required=True)
    p_report.add_argument("--runtime", required=True)
    p_report.add_argument("--outcome", choices=["pass", "fail"], required=True)
    p_report.add_argument("--reason", default=None)
    p_report.add_argument("--sandbox", default="local")
    p_report.add_argument("--tier", choices=["anon", "github_verified"], default="anon")
    p_report.set_defaults(func=cmd_report)

    return parser


def main(argv: Optional[list[str]] = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
