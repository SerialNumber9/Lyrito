"""Content hashing, SimHash similarity, and canonical deduplication."""

from __future__ import annotations

from collections import Counter
import hashlib
import re
import sqlite3
from typing import Optional

_TOKEN_RE = re.compile(r"[a-z0-9_]+")
_SIMHASH_BITS = 64
DEFAULT_HAMMING_THRESHOLD = 6


def normalize_text(text: str) -> str:
    """Normalize text for stable hashing and SimHash comparison."""
    return " ".join(_TOKEN_RE.findall(text.lower()))


def compute_digest(content: str) -> str:
    """Compute SHA-256 hex digest of normalized content."""
    return hashlib.sha256(content.encode("utf-8")).hexdigest()


def compute_simhash(text: str) -> str:
    """Compute a 64-bit SimHash returned as a 16-char lowercase hex string."""
    tokens = _TOKEN_RE.findall(text.lower())
    if not tokens:
        return "0" * 16

    acc = [0] * _SIMHASH_BITS
    # Weight repeated tokens once without changing the original majority vote.
    for token, count in Counter(tokens).items():
        digest = hashlib.blake2b(token.encode("utf-8"), digest_size=8).digest()
        val = int.from_bytes(digest, "big")
        for bit in range(_SIMHASH_BITS):
            if (val >> bit) & 1:
                acc[bit] += count
            else:
                acc[bit] -= count

    fingerprint = 0
    for bit in range(_SIMHASH_BITS):
        if acc[bit] > 0:
            fingerprint |= 1 << bit
    return f"{fingerprint:016x}"


def hamming_distance(hex_a: str, hex_b: str) -> int:
    """Hamming distance between two 64-bit hex SimHash values."""
    return (int(hex_a, 16) ^ int(hex_b, 16)).bit_count()


def find_canonical_plugin(
    conn: sqlite3.Connection,
    *,
    plugin_id: str,
    version_digest: str,
    simhash: str,
    is_fork: bool,
    parent_repo_url: Optional[str] = None,
    hamming_threshold: int = DEFAULT_HAMMING_THRESHOLD,
) -> Optional[str]:
    """Return the canonical plugin_id if this plugin duplicates an existing one.

    Priority:
    1. Fork relationship pointing to an indexed upstream repo.
    2. Exact SHA-256 content digest match on another plugin.
    3. Near-duplicate SimHash match (Hamming distance <= threshold).
    When two non-fork plugins collide, the higher-star (or older) one wins.
    """
    if is_fork and parent_repo_url:
        row = conn.execute(
            "SELECT id, canonical_id FROM plugins WHERE repo_url = ? AND id != ?",
            (parent_repo_url, plugin_id),
        ).fetchone()
        if row:
            return row["canonical_id"] or row["id"]

    # Exact content digest match
    row = conn.execute(
        """
        SELECT p.id, p.canonical_id
        FROM plugin_versions v
        JOIN plugins p ON p.id = v.plugin_id
        WHERE v.version_digest = ? AND p.id != ?
        ORDER BY p.is_fork ASC, p.github_stars DESC, p.created_at ASC
        LIMIT 1
        """,
        (version_digest, plugin_id),
    ).fetchone()
    if row:
        return row["canonical_id"] or row["id"]

    # Near-duplicate SimHash match
    if simhash and simhash != "0" * 16:
        candidates = conn.execute(
            """
            SELECT p.id, p.canonical_id, p.is_fork, p.github_stars, p.created_at, v.simhash
            FROM plugin_versions v
            JOIN plugins p ON p.id = v.plugin_id
            WHERE p.id != ? AND v.simhash IS NOT NULL
            ORDER BY p.is_fork ASC, p.github_stars DESC, p.created_at ASC
            """,
            (plugin_id,),
        ).fetchall()
        for cand in candidates:
            if hamming_distance(simhash, cand["simhash"]) <= hamming_threshold:
                return cand["canonical_id"] or cand["id"]

    return None


def reconcile_canonical_ids(
    conn: sqlite3.Connection,
    hamming_threshold: int = DEFAULT_HAMMING_THRESHOLD,
) -> int:
    """Idempotently recompute canonical_id across all plugins using latest versions."""
    rows = conn.execute(
        """
        SELECT p.id, p.is_fork, p.github_stars, p.created_at,
               v.version_digest, v.simhash
        FROM plugins p
        JOIN plugin_versions v ON v.id = (
            SELECT id FROM plugin_versions
            WHERE plugin_id = p.id
            ORDER BY scanned_at DESC, rowid DESC
            LIMIT 1
        )
        ORDER BY p.is_fork ASC, p.github_stars DESC, p.created_at ASC
        """
    ).fetchall()

    updated = 0
    seen: list[sqlite3.Row] = []
    for row in rows:
        target_canonical: Optional[str] = None
        for prev in seen:
            if row["version_digest"] == prev["version_digest"]:
                target_canonical = prev["id"]
                break
            if (
                row["simhash"]
                and prev["simhash"]
                and row["simhash"] != "0" * 16
                and hamming_distance(row["simhash"], prev["simhash"]) <= hamming_threshold
            ):
                target_canonical = prev["id"]
                break

        current = conn.execute(
            "SELECT canonical_id FROM plugins WHERE id = ?",
            (row["id"],),
        ).fetchone()
        if current and current["canonical_id"] != target_canonical:
            conn.execute(
                "UPDATE plugins SET canonical_id = ? WHERE id = ?",
                (target_canonical, row["id"]),
            )
            updated += 1

        if target_canonical is None:
            seen.append(row)

    conn.commit()
    return updated
