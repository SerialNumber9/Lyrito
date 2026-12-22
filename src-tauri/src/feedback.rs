use chrono::{Duration, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::sha256_hex;

const RATE_LIMIT_MAX_EVENTS: i64 = 10;
const RATE_LIMIT_WINDOW_MINUTES: i64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackRequest {
    pub version_digest: String,
    pub client_runtime: String,
    pub outcome: String,
    pub sandbox_level: Option<String>,
    pub fail_reason: Option<String>,
    pub voter_tier: Option<String>,
    pub voter_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackRecord {
    pub id: String,
    pub plugin_id: String,
    pub version_id: String,
    pub version_digest: String,
    pub client_runtime: String,
    pub outcome: String,
    pub fail_reason: Option<String>,
    pub voter_tier: String,
    pub weight: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackSummary {
    pub events: usize,
    pub weighted_total: f64,
    pub pass_rate: Option<f64>,
    pub wilson_lower_bound: f64,
}

pub fn wilson_lower_bound(pos: f64, total: f64) -> f64 {
    if total < 0.5 {
        return 0.5;
    }
    let z: f64 = 1.96;
    let clamped_pos = pos.clamp(0.0, total);
    let phat = clamped_pos / total;
    let z2 = z * z;
    let denom = 1.0 + z2 / total;
    let center = phat + z2 / (2.0 * total);
    let margin = z * ((phat * (1.0 - phat) + z2 / (4.0 * total)) / total).sqrt();
    ((center - margin) / denom).clamp(0.0, 1.0)
}

pub fn record_feedback(conn: &Connection, req: &FeedbackRequest) -> Result<FeedbackRecord, String> {
    let digest = req.version_digest.trim();
    if digest.is_empty() {
        return Err("version_digest is required".to_string());
    }
    let runtime = req.client_runtime.trim().to_lowercase();
    if runtime.is_empty() {
        return Err("client_runtime is required".to_string());
    }
    let outcome = req.outcome.trim().to_lowercase();
    if outcome != "pass" && outcome != "fail" {
        return Err("outcome must be 'pass' or 'fail'".to_string());
    }
    let voter_tier = req
        .voter_tier
        .as_deref()
        .unwrap_or("anon")
        .trim()
        .to_lowercase();
    let weight = match voter_tier.as_str() {
        "anon" => 0.1,
        "github_verified" => 1.0,
        _ => return Err("voter_tier must be 'anon' or 'github_verified'".to_string()),
    };

    let fail_reason = if outcome == "fail" {
        req.fail_reason
            .as_deref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
    } else {
        None
    };

    let (version_id, plugin_id): (String, String) = conn
        .query_row(
            "SELECT id, plugin_id FROM plugin_versions WHERE version_digest = ?1 ORDER BY scanned_at DESC LIMIT 1",
            params![digest],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| "version_digest not found".to_string())?;

    let now = Utc::now();
    let hashed_voter = req
        .voter_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|raw| sha256_hex(raw)[..24].to_string());

    if let Some(ref vid) = hashed_voter {
        let cutoff = (now - Duration::minutes(RATE_LIMIT_WINDOW_MINUTES)).to_rfc3339();
        let cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM feedback_events WHERE voter_id = ?1 AND created_at >= ?2",
                params![vid, cutoff],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if cnt >= RATE_LIMIT_MAX_EVENTS {
            return Err("feedback rate limit exceeded".to_string());
        }
    }

    let id = Uuid::new_v4().to_string();
    let created_at = now.to_rfc3339();
    conn.execute(
        "INSERT INTO feedback_events (id, version_id, client_runtime, sandbox_level, outcome, fail_reason, voter_tier, voter_id, weight, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            version_id,
            runtime,
            req.sandbox_level.as_deref(),
            outcome,
            fail_reason,
            voter_tier,
            hashed_voter,
            weight,
            created_at
        ],
    )
    .map_err(|e| format!("insert feedback failed: {e}"))?;

    Ok(FeedbackRecord {
        id,
        plugin_id,
        version_id,
        version_digest: digest.to_string(),
        client_runtime: runtime,
        outcome,
        fail_reason,
        voter_tier,
        weight,
        created_at,
    })
}

pub fn aggregate_version_feedback(conn: &Connection, version_id: &str) -> FeedbackSummary {
    let mut stmt = match conn.prepare(
        "SELECT outcome, weight FROM feedback_events WHERE version_id = ?1",
    ) {
        Ok(s) => s,
        Err(_) => {
            return FeedbackSummary {
                events: 0,
                weighted_total: 0.0,
                pass_rate: None,
                wilson_lower_bound: 0.5,
            }
        }
    };

    let mut events = 0usize;
    let mut total_w = 0.0f64;
    let mut pos_w = 0.0f64;

    if let Ok(rows) = stmt.query_map(params![version_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
    }) {
        for r in rows.flatten() {
            events += 1;
            total_w += r.1;
            if r.0 == "pass" {
                pos_w += r.1;
            }
        }
    }

    FeedbackSummary {
        events,
        weighted_total: (total_w * 1000.0).round() / 1000.0,
        pass_rate: if total_w > 0.0 {
            Some(((pos_w / total_w) * 10000.0).round() / 10000.0)
        } else {
            None
        },
        wilson_lower_bound: (wilson_lower_bound(pos_w, total_w) * 10000.0).round() / 10000.0,
    }
}
