"""SQLite database initialization and connection helpers."""

from __future__ import annotations

import pathlib
import sqlite3
from typing import Optional

DEFAULT_DB_PATH = pathlib.Path("lyrito.db")
SCHEMA_PATH = pathlib.Path(__file__).resolve().with_name("schema.sql")
if not SCHEMA_PATH.exists():  # Source checkout shares the root schema with Tauri.
    SCHEMA_PATH = SCHEMA_PATH.parent.parent / "schema.sql"


def connect(db_path: str | pathlib.Path = DEFAULT_DB_PATH) -> sqlite3.Connection:
    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA foreign_keys = ON;")
    return conn


def init_db(
    db_path: str | pathlib.Path = DEFAULT_DB_PATH,
    schema_path: Optional[pathlib.Path] = None,
) -> sqlite3.Connection:
    conn = connect(db_path)
    sql = (schema_path or SCHEMA_PATH).read_text(encoding="utf-8")
    conn.executescript(sql)
    conn.commit()
    return conn


def make_slug(name: str, repo_url: str = "") -> str:
    """Create a deterministic, URL-safe slug for CLI resolution."""
    base = repo_url.rstrip("/").split("/")[-1] if repo_url else name
    if base.endswith(".git"):
        base = base[:-4]
    cleaned = "".join(ch.lower() if ch.isalnum() else "-" for ch in base)
    while "--" in cleaned:
        cleaned = cleaned.replace("--", "-")
    return cleaned.strip("-") or "plugin"
