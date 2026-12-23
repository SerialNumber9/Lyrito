"""Daily Hidden Gems rotator with 50/30/20 slots, cooldown, and category cap."""

from __future__ import annotations

import json
from registry.tiers import row_tier
from registry.script_review import notice
import math
import sqlite3
from datetime import date, datetime, timedelta, timezone
from typing import Any, Optional

from registry.feedback import aggregate_version_feedback

DEFAULT_COOLDOWN_DAYS = 21
DEFAULT_TOTAL_SLOTS = 10
DEFAULT_MAX_PER_CATEGORY = 3


def _parse_iso(ts: Optional[str]) -> Optional[datetime]:
    if not ts:
        return None
    raw = ts.replace("Z", "+00:00")
    try:
        dt = datetime.fromisoformat(raw)
        if dt.tzinfo is None:
            dt = dt.replace(tzinfo=timezone.utc)
        return dt
    except ValueError:
        return None


def _recency_decay(last_commit_at: Optional[str], now: datetime, half_life_days: float = 30.0) -> float:
    dt = _parse_iso(last_commit_at)
    if dt is None:
        return 0.0
    age_days = max(0.0, (now - dt).total_seconds() / 86400.0)
    return math.exp(-math.log(2) * age_days / half_life_days)


def compute_score(
    *,
    stars_delta_30d: int,
    max_delta_30d: int,
    last_commit_at: Optional[str],
    wilson_lb: float,
    doc_completeness: float,
    now: datetime,
) -> float:
    """Reference recommendation score from AGENTS.md section 4.2."""
    norm_delta = (
        max(0.0, min(1.0, stars_delta_30d / max_delta_30d))
        if max_delta_30d > 0
        else 0.0
    )
    recency = _recency_decay(last_commit_at, now)
    doc_score = max(0.0, min(1.0, doc_completeness))
    return round(
        0.35 * norm_delta + 0.25 * recency + 0.25 * wilson_lb + 0.15 * doc_score,
        6,
    )


def _load_candidates(conn: sqlite3.Connection) -> list[dict[str, Any]]:
    rows = conn.execute(
        """
        SELECT p.id, p.slug, p.repo_url, p.name, p.description, p.category,
               p.format_type, p.is_fork, p.canonical_id, p.github_stars,
               p.stars_delta_30d, p.last_commit_at, p.has_license,
               p.doc_completeness, p.created_at,
               v.id AS version_id, v.version_digest, v.security_status,
               v.needs_reverify, v.raw_content, v.manifest_json, v.scanned_at
        FROM plugins p
        JOIN plugin_versions v ON v.id = (
            SELECT id FROM plugin_versions
            WHERE plugin_id = p.id
            ORDER BY scanned_at DESC, rowid DESC
            LIMIT 1
        )
        WHERE p.canonical_id IS NULL
          AND v.security_status != 'BLOCK'
        """
    ).fetchall()

    candidates: list[dict[str, Any]] = []
    for row in rows:
        tier = row_tier(row)
        if tier[1:2] in ("3", "4"):
            continue
        fb = aggregate_version_feedback(conn, row["version_id"])
        item = dict(row)
        item["wilson_lower_bound"] = fb["wilson_lower_bound"]
        item["pass_rate"] = fb["pass_rate"]
        item["feedback_events"] = fb["events"]
        candidates.append(item)
    return candidates


def is_hidden_gem_eligible(item: dict[str, Any], now: datetime) -> bool:
    """Section 4.1 Hidden Gems eligibility gates."""
    if item["is_fork"]:
        return False
    if item["security_status"] != "PASS":
        return False
    if item["needs_reverify"]:
        return False
    if not (5 <= int(item["github_stars"]) <= 300):
        return False
    last_commit = _parse_iso(item["last_commit_at"])
    if last_commit is None or last_commit < now - timedelta(days=60):
        return False
    if not item["has_license"]:
        return False
    desc = (item["description"] or "").strip()
    if len(desc) < 12:
        return False
    return True


def _pick_slots(
    pool: list[dict[str, Any]],
    count: int,
    chosen_ids: set[str],
    category_counts: dict[str, int],
    max_per_category: int,
) -> list[dict[str, Any]]:
    picked: list[dict[str, Any]] = []
    for item in pool:
        if len(picked) >= count:
            break
        if item["id"] in chosen_ids:
            continue
        cat = item.get("category") or "uncategorized"
        if category_counts.get(cat, 0) >= max_per_category:
            continue
        picked.append(item)
        chosen_ids.add(item["id"])
        category_counts[cat] = category_counts.get(cat, 0) + 1
    return picked


def rotate_daily_featured(
    conn: sqlite3.Connection,
    *,
    featured_date: Optional[str | date] = None,
    total_slots: int = DEFAULT_TOTAL_SLOTS,
    cooldown_days: int = DEFAULT_COOLDOWN_DAYS,
    max_per_category: int = DEFAULT_MAX_PER_CATEGORY,
    now: Optional[datetime] = None,
) -> dict[str, list[dict[str, Any]]]:
    """Generate and persist daily_featured with 50/30/20 allocation and cooldown."""
    current_time = now or datetime.now(timezone.utc)
    if isinstance(featured_date, date):
        target_date = featured_date
    elif isinstance(featured_date, str):
        target_date = date.fromisoformat(featured_date)
    else:
        target_date = current_time.date()
    date_str = target_date.isoformat()

    cooldown_start = (target_date - timedelta(days=cooldown_days)).isoformat()
    cooled_rows = conn.execute(
        """
        SELECT DISTINCT plugin_id
        FROM daily_featured
        WHERE featured_date >= ? AND featured_date < ?
        """,
        (cooldown_start, date_str),
    ).fetchall()
    cooled_ids = {r["plugin_id"] for r in cooled_rows}

    all_candidates = _load_candidates(conn)
    max_delta = max((c["stars_delta_30d"] for c in all_candidates), default=1) or 1

    eligible: list[dict[str, Any]] = []
    for item in all_candidates:
        # Never allow BLOCK or cooled-down items into daily_featured
        if item["security_status"] == "BLOCK":
            continue
        if item["id"] in cooled_ids:
            continue
        item["score"] = compute_score(
            stars_delta_30d=int(item["stars_delta_30d"]),
            max_delta_30d=max_delta,
            last_commit_at=item["last_commit_at"],
            wilson_lb=float(item["wilson_lower_bound"]),
            doc_completeness=float(item["doc_completeness"]),
            now=current_time,
        )
        eligible.append(item)

    # 50% trending, 30% hidden_gem, 20% fresh_verified
    trending_quota = round(total_slots * 0.5)
    gem_quota = round(total_slots * 0.3)
    fresh_quota = max(0, total_slots - trending_quota - gem_quota)

    gem_pool = sorted(
        [c for c in eligible if is_hidden_gem_eligible(c, current_time)],
        key=lambda x: x["score"],
        reverse=True,
    )
    trending_pool = sorted(
        [
            c
            for c in eligible
            if c["security_status"] == "PASS" and not c["needs_reverify"]
        ],
        key=lambda x: (x["stars_delta_30d"], x["score"]),
        reverse=True,
    )
    fresh_pool = sorted(
        [
            c
            for c in eligible
            if c["security_status"] == "PASS" and not c["needs_reverify"]
        ],
        key=lambda x: x["scanned_at"] or "",
        reverse=True,
    )

    chosen_ids: set[str] = set()
    category_counts: dict[str, int] = {}

    # Pick hidden gems first so they aren't starved by high-star trending repos
    gem_picks = _pick_slots(gem_pool, gem_quota, chosen_ids, category_counts, max_per_category)
    fresh_picks = _pick_slots(fresh_pool, fresh_quota, chosen_ids, category_counts, max_per_category)
    trending_picks = _pick_slots(
        trending_pool, trending_quota, chosen_ids, category_counts, max_per_category
    )

    # Idempotently replace today's featured records
    conn.execute("DELETE FROM daily_featured WHERE featured_date = ?", (date_str,))
    grouped = {
        "trending": trending_picks,
        "hidden_gem": gem_picks,
        "fresh_verified": fresh_picks,
    }
    for slot_type, items in grouped.items():
        for item in items:
            conn.execute(
                """
                INSERT INTO daily_featured (featured_date, slot_type, plugin_id, score)
                VALUES (?, ?, ?, ?)
                """,
                (date_str, slot_type, item["id"], item["score"]),
            )
    conn.commit()
    return grouped


def get_featured_for_date(
    conn: sqlite3.Connection,
    featured_date: Optional[str] = None,
) -> dict[str, Any]:
    """Read persisted daily_featured grouped by slot_type."""
    target = featured_date
    if not target:
        latest = conn.execute("SELECT MAX(featured_date) AS d FROM daily_featured").fetchone()
        target = latest["d"] if latest and latest["d"] else date.today().isoformat()

    rows = conn.execute(
        """
        SELECT df.slot_type, df.score,
               p.id, p.slug, p.repo_url, p.name, p.description, p.category,
               p.format_type, p.github_stars, p.stars_delta_30d, p.last_commit_at,
               v.version_digest, v.security_status, v.needs_reverify, v.id AS version_id, v.raw_content, v.manifest_json, json_extract(v.manifest_json,'$._source') AS provenance
        FROM daily_featured df
        JOIN plugins p ON p.id = df.plugin_id
        JOIN plugin_versions v ON v.id = (
            SELECT id FROM plugin_versions
            WHERE plugin_id = p.id
            ORDER BY scanned_at DESC, rowid DESC
            LIMIT 1
        )
        WHERE df.featured_date = ? AND p.canonical_id IS NULL
          AND v.security_status = 'PASS' AND v.needs_reverify = 0
        ORDER BY df.score DESC
        """,
        (target,),
    ).fetchall()

    grouped: dict[str, list[dict[str, Any]]] = {
        "trending": [],
        "hidden_gem": [],
        "fresh_verified": [],
    }
    for row in rows:
        tier = row_tier(row)
        if tier[1:2] in ("3", "4"):
            continue
        fb = aggregate_version_feedback(conn, row["version_id"])
        entry = {
            "id": row["id"],
            "slug": row["slug"],
            "repo_url": row["repo_url"],
            "name": row["name"],
            "description": row["description"],
            "category": row["category"],
            "format_type": row["format_type"],
            "github_stars": row["github_stars"],
            "stars_delta_30d": row["stars_delta_30d"],
            "last_commit_at": row["last_commit_at"],
            "version_digest": row["version_digest"],
            "provenance": json.loads(row["provenance"] or "null"),
            "security_tier": tier,
            "script_review": notice(row["repo_url"], row["version_digest"]),
            "security_status": row["security_status"],
            "needs_reverify": bool(row["needs_reverify"]),
            "score": round(float(row["score"]), 4),
            "pass_rate": fb["pass_rate"],
            "wilson_lower_bound": fb["wilson_lower_bound"],
            "feedback_events": fb["events"],
        }
        grouped.setdefault(row["slot_type"], []).append(entry)

    return {"date": target, "slots": grouped}
