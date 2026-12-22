"""Version-bound feedback recording, Sybil weighting, and Wilson score aggregation."""

from __future__ import annotations

import hashlib
import math
import sqlite3
import uuid
from datetime import datetime, timedelta, timezone
from typing import Any, Optional

VALID_OUTCOMES = frozenset({"pass", "fail"})
VALID_FAIL_REASONS = frozenset(
    {"permission_error", "hallucination", "missing_dependency", "outdated_docs", "other"}
)
VALID_VOTER_TIERS = frozenset({"anon", "github_verified"})
TIER_WEIGHTS = {"anon": 0.1, "github_verified": 1.0}
RATE_LIMIT_MAX_EVENTS = 10
RATE_LIMIT_WINDOW_MINUTES = 60


class FeedbackError(ValueError):
    """Raised when feedback input fails validation."""


class RateLimitError(RuntimeError):
    """Raised when a voter exceeds the feedback rate limit."""


def wilson_lower_bound(
    pos: float,
    total: float,
    z: float = 1.96,
    *,
    prior: float = 0.5,
    min_weight: float = 0.5,
) -> float:
    """Compute the Wilson score lower bound for weighted pass/fail counts.

    Falls back to a conservative prior when sample weight is below min_weight
    to avoid cold-start zeroing.
    """
    if total < min_weight:
        return prior
    pos = max(0.0, min(pos, total))
    phat = pos / total
    z2 = z * z
    denom = 1.0 + z2 / total
    center = phat + z2 / (2.0 * total)
    margin = z * math.sqrt((phat * (1.0 - phat) + z2 / (4.0 * total)) / total)
    return max(0.0, min(1.0, (center - margin) / denom))


def hash_voter_id(raw_id: str) -> str:
    return hashlib.sha256(raw_id.encode("utf-8")).hexdigest()[:24]


def record_feedback(
    conn: sqlite3.Connection,
    *,
    version_digest: str,
    client_runtime: str,
    outcome: str,
    plugin_id: Optional[str] = None,
    sandbox_level: Optional[str] = None,
    fail_reason: Optional[str] = None,
    voter_tier: str = "anon",
    voter_id: Optional[str] = None,
    now: Optional[datetime] = None,
) -> dict[str, Any]:
    """Validate and insert a version-bound 1-second feedback event."""
    if not version_digest:
        raise FeedbackError("version_digest is required")
    if not client_runtime or not client_runtime.strip():
        raise FeedbackError("client_runtime is required")
    outcome = outcome.lower().strip()
    if outcome not in VALID_OUTCOMES:
        raise FeedbackError(f"outcome must be one of {sorted(VALID_OUTCOMES)}")
    voter_tier = voter_tier.lower().strip()
    if voter_tier not in VALID_VOTER_TIERS:
        raise FeedbackError(f"voter_tier must be one of {sorted(VALID_VOTER_TIERS)}")

    if outcome == "fail" and fail_reason:
        fail_reason = fail_reason.lower().strip()
        if fail_reason not in VALID_FAIL_REASONS:
            raise FeedbackError(f"fail_reason must be one of {sorted(VALID_FAIL_REASONS)}")
    elif outcome == "pass":
        fail_reason = None

    if plugin_id:
        version_row = conn.execute(
            "SELECT id, plugin_id FROM plugin_versions WHERE plugin_id = ? AND version_digest = ?",
            (plugin_id, version_digest),
        ).fetchone()
    else:
        version_row = conn.execute(
            "SELECT id, plugin_id FROM plugin_versions WHERE version_digest = ? ORDER BY scanned_at DESC LIMIT 1",
            (version_digest,),
        ).fetchone()

    if not version_row:
        raise FeedbackError("version_digest not found")

    current_time = now or datetime.now(timezone.utc)
    hashed_voter = hash_voter_id(voter_id) if voter_id else None

    if hashed_voter:
        cutoff = (current_time - timedelta(minutes=RATE_LIMIT_WINDOW_MINUTES)).isoformat()
        recent_count = conn.execute(
            """
            SELECT COUNT(*) AS cnt
            FROM feedback_events
            WHERE voter_id = ? AND created_at >= ?
            """,
            (hashed_voter, cutoff),
        ).fetchone()["cnt"]
        if recent_count >= RATE_LIMIT_MAX_EVENTS:
            raise RateLimitError("feedback rate limit exceeded")

    event_id = str(uuid.uuid4())
    weight = TIER_WEIGHTS[voter_tier]
    created_at = current_time.isoformat()

    conn.execute(
        """
        INSERT INTO feedback_events (
            id, version_id, client_runtime, sandbox_level,
            outcome, fail_reason, voter_tier, voter_id, weight, created_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        """,
        (
            event_id,
            version_row["id"],
            client_runtime.strip().lower(),
            sandbox_level.strip().lower() if sandbox_level else None,
            outcome,
            fail_reason,
            voter_tier,
            hashed_voter,
            weight,
            created_at,
        ),
    )
    conn.commit()
    return {
        "id": event_id,
        "plugin_id": version_row["plugin_id"],
        "version_id": version_row["id"],
        "version_digest": version_digest,
        "client_runtime": client_runtime.strip().lower(),
        "outcome": outcome,
        "fail_reason": fail_reason,
        "voter_tier": voter_tier,
        "weight": weight,
        "created_at": created_at,
    }


def aggregate_version_feedback(
    conn: sqlite3.Connection,
    version_id: str,
) -> dict[str, Any]:
    """Return weighted pass rate, Wilson lower bound, runtime buckets, and top fail reasons."""
    rows = conn.execute(
        """
        SELECT client_runtime, sandbox_level, outcome, fail_reason, weight
        FROM feedback_events
        WHERE version_id = ?
        """,
        (version_id,),
    ).fetchall()

    total_weight = 0.0
    pos_weight = 0.0
    by_runtime: dict[str, dict[str, Any]] = {}
    fail_reasons: dict[str, float] = {}

    for row in rows:
        w = float(row["weight"])
        total_weight += w
        is_pass = row["outcome"] == "pass"
        if is_pass:
            pos_weight += w
        elif row["fail_reason"]:
            fail_reasons[row["fail_reason"]] = round(
                fail_reasons.get(row["fail_reason"], 0.0) + w, 3
            )

        rt = row["client_runtime"]
        bucket = by_runtime.setdefault(
            rt, {"events": 0, "pos_weight": 0.0, "total_weight": 0.0}
        )
        bucket["events"] += 1
        bucket["total_weight"] += w
        if is_pass:
            bucket["pos_weight"] += w

    runtime_summary: dict[str, dict[str, Any]] = {}
    for rt, bucket in sorted(by_runtime.items()):
        tw = bucket["total_weight"]
        pw = bucket["pos_weight"]
        runtime_summary[rt] = {
            "events": bucket["events"],
            "pass_rate": round(pw / tw, 4) if tw > 0 else None,
            "wilson_lower_bound": round(wilson_lower_bound(pw, tw), 4),
            "weighted_total": round(tw, 3),
        }

    top_reasons = [
        {"reason": k, "weighted_count": v}
        for k, v in sorted(fail_reasons.items(), key=lambda item: item[1], reverse=True)
    ]

    return {
        "events": len(rows),
        "weighted_total": round(total_weight, 3),
        "pass_rate": round(pos_weight / total_weight, 4) if total_weight > 0 else None,
        "wilson_lower_bound": round(wilson_lower_bound(pos_weight, total_weight), 4),
        "by_runtime": runtime_summary,
        "top_fail_reasons": top_reasons,
    }
