use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::feedback::aggregate_version_feedback;

pub(crate) fn read_source(
    row: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<Option<serde_json::Value>> {
    Ok(row
        .get::<_, Option<String>>(index)?
        .and_then(|s| serde_json::from_str(&s).ok()))
}

pub const DEFAULT_COOLDOWN_DAYS: i64 = 21;
pub const DEFAULT_TOTAL_SLOTS: usize = 10;
pub const DEFAULT_MAX_PER_CATEGORY: usize = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginCard {
    pub id: String,
    pub slug: String,
    pub security_tier: String,
    #[serde(default)]
    pub script_review: Option<crate::script_review::Review>,
    pub repo_url: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub format_type: String,
    pub github_stars: i64,
    pub stars_delta_30d: i64,
    #[serde(default)]
    pub scanned_at: Option<String>,
    #[serde(default)]
    pub manifest_checks: Vec<String>,
    pub last_commit_at: Option<String>,
    pub provenance: Option<serde_json::Value>,
    pub version_digest: String,
    pub security_status: String,
    pub needs_reverify: bool,
    pub score: f64,
    pub pass_rate: Option<f64>,
    pub wilson_lower_bound: f64,
    pub feedback_events: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeaturedSlots {
    pub trending: Vec<PluginCard>,
    pub hidden_gem: Vec<PluginCard>,
    pub fresh_verified: Vec<PluginCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeaturedResponse {
    pub date: String,
    pub slots: FeaturedSlots,
}

struct Candidate {
    card: PluginCard,
    is_fork: bool,
    has_license: bool,
    doc_completeness: f64,
    scanned_at: String,
}

fn parse_utc(ts: Option<&str>) -> Option<DateTime<Utc>> {
    ts.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

fn recency_decay(last_commit_at: Option<&str>, now: DateTime<Utc>) -> f64 {
    let Some(dt) = parse_utc(last_commit_at) else {
        return 0.0;
    };
    let age_days = ((now - dt).num_seconds().max(0) as f64) / 86400.0;
    (-std::f64::consts::LN_2 * age_days / 30.0).exp()
}

fn is_hidden_gem(c: &Candidate, now: DateTime<Utc>) -> bool {
    if c.is_fork || c.card.security_status != "PASS" || c.card.needs_reverify || !c.has_license {
        return false;
    }
    if !(5..=300).contains(&c.card.github_stars) {
        return false;
    }
    if c.card.description.trim().len() < 12 {
        return false;
    }
    match parse_utc(c.card.last_commit_at.as_deref()) {
        Some(dt) => dt >= now - Duration::days(60),
        None => false,
    }
}

fn pick_slots(
    pool: &[&Candidate],
    limit: usize,
    chosen: &mut HashSet<String>,
    cat_counts: &mut HashMap<String, usize>,
) -> Vec<PluginCard> {
    let mut out = Vec::new();
    for c in pool {
        if out.len() >= limit {
            break;
        }
        if chosen.contains(&c.card.id) {
            continue;
        }
        let cat = if c.card.category.is_empty() {
            "uncategorized".to_string()
        } else {
            c.card.category.clone()
        };
        let count = cat_counts.get(&cat).copied().unwrap_or(0);
        if count >= DEFAULT_MAX_PER_CATEGORY {
            continue;
        }
        chosen.insert(c.card.id.clone());
        cat_counts.insert(cat, count + 1);
        out.push(c.card.clone());
    }
    out
}

pub fn rotate_daily_featured(conn: &Connection) -> Result<FeaturedResponse, String> {
    let now = Utc::now();
    let date_str = now.format("%Y-%m-%d").to_string();
    let cooldown_start = (now - Duration::days(DEFAULT_COOLDOWN_DAYS))
        .format("%Y-%m-%d")
        .to_string();

    let mut cooled_ids = HashSet::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT plugin_id FROM daily_featured WHERE featured_date >= ?1 AND featured_date < ?2",
            )
            .map_err(|e| format!("cooldown query failed: {e}"))?;
        let rows = stmt
            .query_map(params![cooldown_start, date_str], |r| r.get::<_, String>(0))
            .map_err(|e| format!("cooldown query failed: {e}"))?;
        for id in rows {
            cooled_ids.insert(id.map_err(|e| format!("invalid cooldown record: {e}"))?);
        }
    }

    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.slug, p.repo_url, p.name, COALESCE(p.description, ''), COALESCE(p.category, 'automation'),
                    p.format_type, p.is_fork, p.github_stars, p.stars_delta_30d, p.last_commit_at,
                    p.has_license, p.doc_completeness,
                    v.id, v.version_digest, v.security_status, v.needs_reverify, v.scanned_at, json_extract(v.manifest_json,'$._source'), v.raw_content, v.manifest_json
             FROM plugins p
             JOIN plugin_versions v ON v.id = (
                 SELECT id FROM plugin_versions WHERE plugin_id = p.id ORDER BY scanned_at DESC, rowid DESC LIMIT 1
             )
             WHERE p.canonical_id IS NULL AND v.security_status != 'BLOCK'",
        )
        .map_err(|e| format!("candidate query failed: {e}"))?;

    let mut candidates = Vec::new();
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)? != 0,
                row.get::<_, i64>(8)?,
                row.get::<_, i64>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, i64>(11)? != 0,
                row.get::<_, f64>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, String>(14)?,
                row.get::<_, String>(15)?,
                row.get::<_, i64>(16)? != 0,
                row.get::<_, String>(17)?,
                read_source(row, 18)?,
                row.get::<_, String>(19)?,
                row.get::<_, String>(20)?,
            ))
        })
        .map_err(|e| format!("candidate map failed: {e}"))?;

    for r in rows.flatten() {
        if cooled_ids.contains(&r.0) || r.15 == "BLOCK" {
            continue;
        }
        let fb = aggregate_version_feedback(conn, &r.13);
        let tier = crate::tiers::classify(&r.6, &r.2, &r.14, &r.19, &r.20, &r.15, r.16);
        if matches!(tier.as_bytes().get(1), Some(b'3' | b'4')) {
            continue;
        }
        candidates.push(Candidate {
            card: PluginCard {
                id: r.0,
                slug: r.1,
                security_tier: tier.into(),
                script_review: crate::script_review::notice(&r.2, &r.14),
                repo_url: r.2,
                name: r.3,
                description: r.4,
                category: r.5,
                format_type: r.6.clone(),
                github_stars: r.8,
                stars_delta_30d: r.9,
                scanned_at: Some(r.17.clone()),
                manifest_checks: crate::compatibility::issues(&r.6, &r.19),
                last_commit_at: r.10,
                version_digest: r.14,
                provenance: r.18,
                security_status: r.15,
                needs_reverify: r.16,
                score: 0.0,
                pass_rate: fb.pass_rate,
                wilson_lower_bound: fb.wilson_lower_bound,
                feedback_events: fb.events,
            },
            is_fork: r.7,
            has_license: r.11,
            doc_completeness: r.12,
            scanned_at: r.17,
        });
    }

    let max_delta = candidates
        .iter()
        .map(|c| c.card.stars_delta_30d)
        .max()
        .unwrap_or(1)
        .max(1) as f64;

    for c in &mut candidates {
        let norm_delta = (c.card.stars_delta_30d as f64 / max_delta).clamp(0.0, 1.0);
        let recency = recency_decay(c.card.last_commit_at.as_deref(), now);
        let doc = c.doc_completeness.clamp(0.0, 1.0);
        let score =
            0.35 * norm_delta + 0.25 * recency + 0.25 * c.card.wilson_lower_bound + 0.15 * doc;
        c.card.score = (score * 10000.0).round() / 10000.0;
    }

    let trending_quota = (DEFAULT_TOTAL_SLOTS as f64 * 0.5).round() as usize;
    let gem_quota = (DEFAULT_TOTAL_SLOTS as f64 * 0.3).round() as usize;
    let fresh_quota = DEFAULT_TOTAL_SLOTS.saturating_sub(trending_quota + gem_quota);

    let mut gem_pool: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| is_hidden_gem(c, now))
        .collect();
    gem_pool.sort_by(|a, b| b.card.score.total_cmp(&a.card.score));

    let mut fresh_pool: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.card.security_status == "PASS" && !c.card.needs_reverify)
        .collect();
    fresh_pool.sort_by(|a, b| b.scanned_at.cmp(&a.scanned_at));

    let mut trending_pool: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.card.security_status == "PASS" && !c.card.needs_reverify)
        .collect();
    trending_pool.sort_by(|a, b| {
        b.card
            .stars_delta_30d
            .cmp(&a.card.stars_delta_30d)
            .then_with(|| b.card.score.total_cmp(&a.card.score))
    });

    let mut chosen = HashSet::new();
    let mut cat_counts = HashMap::new();

    let hidden_gem = pick_slots(&gem_pool, gem_quota, &mut chosen, &mut cat_counts);
    let fresh_verified = pick_slots(&fresh_pool, fresh_quota, &mut chosen, &mut cat_counts);
    let trending = pick_slots(&trending_pool, trending_quota, &mut chosen, &mut cat_counts);

    conn.execute(
        "DELETE FROM daily_featured WHERE featured_date = ?1",
        params![date_str],
    )
    .map_err(|e| format!("clear daily_featured failed: {e}"))?;

    for (slot_type, list) in [
        ("trending", &trending),
        ("hidden_gem", &hidden_gem),
        ("fresh_verified", &fresh_verified),
    ] {
        for item in list {
            conn.execute(
                "INSERT INTO daily_featured (featured_date, slot_type, plugin_id, score) VALUES (?1, ?2, ?3, ?4)",
                params![date_str, slot_type, item.id, item.score],
            )
            .map_err(|e| format!("insert daily_featured failed: {e}"))?;
        }
    }

    Ok(FeaturedResponse {
        date: date_str,
        slots: FeaturedSlots {
            trending,
            hidden_gem,
            fresh_verified,
        },
    })
}

pub fn get_featured_today(conn: &Connection) -> Result<FeaturedResponse, String> {
    let target_date: String = conn
        .query_row("SELECT MAX(featured_date) FROM daily_featured", [], |r| {
            r.get::<_, Option<String>>(0)
        })
        .ok()
        .flatten()
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());

    let mut stmt = conn
        .prepare(
            "SELECT df.slot_type, df.score,
                    p.id, p.slug, p.repo_url, p.name, COALESCE(p.description, ''), COALESCE(p.category, 'automation'),
                    p.format_type, p.github_stars, p.stars_delta_30d, p.last_commit_at,
                    v.version_digest, v.security_status, v.needs_reverify, v.id, json_extract(v.manifest_json,'$._source'), v.raw_content, v.manifest_json, v.scanned_at
             FROM daily_featured df
             JOIN plugins p ON p.id = df.plugin_id
             JOIN plugin_versions v ON v.id = (
                 SELECT id FROM plugin_versions WHERE plugin_id = p.id ORDER BY scanned_at DESC, rowid DESC LIMIT 1
             )
             WHERE df.featured_date = ?1 AND p.canonical_id IS NULL
               AND v.security_status = 'PASS' AND v.needs_reverify = 0
             ORDER BY df.score DESC",
        )
        .map_err(|e| format!("featured query failed: {e}"))?;

    let mut trending = Vec::new();
    let mut hidden_gem = Vec::new();
    let mut fresh_verified = Vec::new();

    let rows = stmt
        .query_map(params![target_date], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, i64>(9)?,
                row.get::<_, i64>(10)?,
                row.get::<_, Option<String>>(11)?,
                row.get::<_, String>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, i64>(14)? != 0,
                row.get::<_, String>(15)?,
                read_source(row, 16)?,
                row.get::<_, String>(17)?,
                row.get::<_, String>(18)?,
                row.get::<_, Option<String>>(19)?,
            ))
        })
        .map_err(|e| format!("featured map failed: {e}"))?;

    for r in rows.flatten() {
        let fb = aggregate_version_feedback(conn, &r.15);
        let tier = crate::tiers::classify(&r.8, &r.4, &r.12, &r.17, &r.18, &r.13, r.14);
        if matches!(tier.as_bytes().get(1), Some(b'3' | b'4')) {
            continue;
        }
        let card = PluginCard {
            id: r.2,
            slug: r.3,
            security_tier: tier.into(),
            script_review: crate::script_review::notice(&r.4, &r.12),
            repo_url: r.4,
            name: r.5,
            description: r.6,
            category: r.7,
            manifest_checks: crate::compatibility::issues(&r.8, &r.17),
            scanned_at: r.19,
            format_type: r.8,
            github_stars: r.9,
            stars_delta_30d: r.10,
            last_commit_at: r.11,
            version_digest: r.12,
            provenance: r.16,
            security_status: r.13,
            needs_reverify: r.14,
            score: (r.1 * 10000.0).round() / 10000.0,
            pass_rate: fb.pass_rate,
            wilson_lower_bound: fb.wilson_lower_bound,
            feedback_events: fb.events,
        };
        match r.0.as_str() {
            "trending" => trending.push(card),
            "hidden_gem" => hidden_gem.push(card),
            "fresh_verified" => fresh_verified.push(card),
            _ => {}
        }
    }

    Ok(FeaturedResponse {
        date: target_date,
        slots: FeaturedSlots {
            trending,
            hidden_gem,
            fresh_verified,
        },
    })
}
