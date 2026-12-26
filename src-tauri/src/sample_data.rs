use chrono::Utc;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::agents::ResolvedPackage;
use crate::db::{make_slug, sha256_hex};
use crate::feedback::aggregate_version_feedback;
use crate::rotator::PluginCard;
use crate::scanner::scan_content;

pub struct RawPlugin {
    pub repo_url: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub format_type: String,
    pub manifest_content: String,
    pub extra_files: BTreeMap<String, String>,
    pub is_fork: bool,
    pub github_stars: i64,
    pub stars_delta_30d: i64,
    pub last_commit_at: String,
    pub has_license: bool,
}

pub fn ingest_raw_plugin(conn: &Connection, p: &RawPlugin) -> Result<(), String> {
    ingest_with_source(conn, p, &Value::Null)
}

fn ingest_with_source(conn: &Connection, p: &RawPlugin, source: &Value) -> Result<(), String> {
    let mut combined = p.manifest_content.clone();
    for (rel, body) in &p.extra_files {
        combined.push_str(&format!("\n--- FILE: {rel} ---\n{body}"));
    }
    let digest = sha256_hex(&combined);
    if p.format_type == "skill_md" {
        crate::script_review::check(&p.repo_url, &digest, &p.manifest_content, &p.extra_files)?;
    }
    if !source.is_null() && (source["url"] != p.repo_url || source["sha256"] != digest) {
        return Err("Catalog source or content mismatch".into());
    }
    let now = Utc::now().to_rfc3339();
    let doc_score = if p.description.len() >= 20 && combined.len() >= 120 {
        0.95
    } else {
        0.65
    };

    let existing_id: Option<String> = conn
        .query_row(
            "SELECT id FROM plugins WHERE repo_url = ?1",
            params![p.repo_url],
            |r| r.get(0),
        )
        .ok();

    let plugin_id = if let Some(id) = existing_id {
        conn.execute(
            "UPDATE plugins SET name = ?1, description = ?2, category = ?3, format_type = ?4,
                    is_fork = ?5, github_stars = ?6, stars_delta_30d = ?7, last_commit_at = ?8,
                    has_license = ?9, doc_completeness = ?10 WHERE id = ?11",
            params![
                p.name,
                p.description,
                p.category,
                p.format_type,
                if p.is_fork { 1 } else { 0 },
                p.github_stars,
                p.stars_delta_30d,
                p.last_commit_at,
                if p.has_license { 1 } else { 0 },
                doc_score,
                id
            ],
        )
        .map_err(|e| format!("update plugin failed: {e}"))?;
        id
    } else {
        let id = Uuid::new_v4().to_string();
        let slug = make_slug(&p.name, &p.repo_url);
        conn.execute(
            "INSERT INTO plugins (id, slug, repo_url, name, description, category, format_type,
                    is_fork, github_stars, stars_delta_30d, last_commit_at, has_license, doc_completeness, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                id,
                slug,
                p.repo_url,
                p.name,
                p.description,
                p.category,
                p.format_type,
                if p.is_fork { 1 } else { 0 },
                p.github_stars,
                p.stars_delta_30d,
                p.last_commit_at,
                if p.has_license { 1 } else { 0 },
                doc_score,
                now
            ],
        )
        .map_err(|e| format!("insert plugin failed: {e}"))?;
        id
    };

    let already_exists: bool = conn
        .query_row(
            "SELECT 1 FROM plugin_versions WHERE plugin_id = ?1 AND version_digest = ?2",
            params![plugin_id, digest],
            |_| Ok(true),
        )
        .unwrap_or(false);

    if already_exists {
        return Ok(());
    }

    let scan = scan_content(&combined, None, None);
    let mut manifest_obj = json!({
        "format": p.format_type,
        "name": p.name,
        "description": p.description,
        "category": p.category,
    });
    if !p.extra_files.is_empty() {
        manifest_obj["_extra_files"] = serde_json::to_value(&p.extra_files).unwrap_or(json!({}));
    }

    let version_id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO plugin_versions (id, plugin_id, version_digest, manifest_json, raw_content, security_status, security_notes, needs_reverify, scanned_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            version_id,
            plugin_id,
            digest,
            manifest_obj.to_string(),
            p.manifest_content,
            scan.status,
            serde_json::to_string(&scan.findings).unwrap_or_else(|_| "[]".to_string()),
            if scan.needs_reverify { 1 } else { 0 },
            now
        ],
    )
    .map_err(|e| format!("insert version failed: {e}"))?;

    Ok(())
}

#[derive(serde::Deserialize)]
struct Bundle {
    #[serde(default)]
    provenance: Value,
    repo_url: String,
    last_commit_at: String,
    #[serde(default)]
    github_stars: i64,
    name: String,
    description: String,
    category: String,
    format_type: String,
    manifest_content: String,
    extra_files: BTreeMap<String, String>,
}

pub fn seed_bundled_tools(conn: &Connection) -> Result<bool, String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog_state (id INTEGER PRIMARY KEY, refreshed INTEGER)",
    )
    .map_err(|e| e.to_string())?;
    let last: i64 = conn
        .query_row(
            "SELECT COALESCE((SELECT refreshed FROM catalog_state WHERE id=1),0)",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let stamp = env!("LYRITO_SNAPSHOT_TIME")
        .parse::<i64>()
        .map_err(|e| e.to_string())?;
    if last >= stamp
        && last > 0
        && conn
            .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='source_policy' AND type='table')", [], |r| r.get::<_, bool>(0))
            .map_err(|e| e.to_string())?
    {
        return Ok(false);
    }
    let bundled = include_str!(concat!(env!("OUT_DIR"), "/upstream.json"));
    if bundled.is_empty() {
        refresh_catalog(conn)?;
        return Ok(true);
    }
    match apply_catalog(conn, bundled, stamp) {
        Err(e) if e == "Source rollback prevented" => Ok(false),
        result => result,
    }
}

pub fn refresh_catalog(conn: &Connection) -> Result<(), String> {
    use std::io::Read;
    let now = Utc::now().timestamp();
    let last: i64 = conn
        .query_row(
            "SELECT COALESCE((SELECT refreshed FROM catalog_state WHERE id=1),0)",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if (0..21600).contains(&(now - last)) {
        return Ok(());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let download = |file: &str| -> Result<String, String> {
        let mut data = String::new();
        client
            .get(format!(
                "https://raw.githubusercontent.com/SerialNumber9/Lyrito-Registry/main/{file}"
            ))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .read_to_string(&mut data)
            .map_err(|e| e.to_string())?;
        Ok(data)
    };
    let sources: Value =
        serde_json::from_str(&download("sources.json")?).map_err(|e| e.to_string())?;
    let data = json!({"sources":sources,"catalog":download("upstream.json")?});
    apply_catalog(conn, &data.to_string(), now)?;
    Ok(())
}

#[derive(serde::Deserialize)]
struct Policy {
    version: i64,
    expires: i64,
    packages: BTreeMap<String, String>,
    repositories: BTreeMap<String, (i64, i64, bool)>,
    sha256: String,
}

fn verified(data: &str, now: i64) -> Result<(Policy, String, Vec<Bundle>), String> {
    use ring::signature::{UnparsedPublicKey, ED25519};
    let envelope: Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
    let sources = &envelope["sources"];
    let payload = sources["payload"].as_str().ok_or("Missing source policy")?;
    let signature = sources["signature"].as_str().ok_or("Missing signature")?;
    if !signature.is_ascii() || signature.len() != 128 {
        return Err("Invalid signature".into());
    }
    let bytes = (0..128)
        .step_by(2)
        .map(|i| u8::from_str_radix(&signature[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let key: [u8; 32] = [
        241, 179, 175, 169, 118, 0, 241, 61, 123, 151, 123, 108, 224, 107, 140, 43, 6, 209, 166,
        15, 16, 112, 132, 60, 184, 141, 197, 245, 109, 19, 20, 149,
    ];
    UnparsedPublicKey::new(&ED25519, key)
        .verify(format!("lyrito-sources-v1\n{payload}").as_bytes(), &bytes)
        .map_err(|_| "Invalid source signature")?;
    let policy: Policy = serde_json::from_str(payload).map_err(|e| e.to_string())?;
    let raw = envelope["catalog"].as_str().ok_or("Missing catalog")?;
    if policy.version < 1 || policy.expires <= now || policy.sha256 != sha256_hex(raw) {
        return Err("Expired policy or catalog mismatch".into());
    }
    let mut tools: Vec<Bundle> = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let mut pending = policy.packages.clone();
    for tool in &mut tools {
        let mut combined = tool.manifest_content.clone();
        for (path, body) in &tool.extra_files {
            combined.push_str(&format!("\n--- FILE: {path} ---\n{body}"));
        }
        let digest = sha256_hex(&combined);
        if pending.remove(&tool.repo_url).as_ref() != Some(&digest)
            || tool.provenance["sha256"] != digest
        {
            return Err("Unapproved package version".into());
        }
        let repo = tool
            .repo_url
            .strip_prefix("https://github.com/")
            .and_then(|s| s.split_once("/tree/"))
            .ok_or("Invalid repository")?
            .0;
        let pin = policy.repositories.get(repo).ok_or("Unknown repository")?;
        let p = &mut tool.provenance;
        if p["url"] != tool.repo_url
            || p["repository_id"] != pin.0
            || p["owner_id"] != pin.1
            || p["official"] != pin.2
        {
            return Err("Unapproved publisher".into());
        }
        p["approved"] = json!(pin);
    }
    if !pending.is_empty() {
        return Err("Incomplete package list".into());
    }
    Ok((policy, sha256_hex(payload), tools))
}

fn apply_catalog(conn: &Connection, data: &str, refreshed: i64) -> Result<bool, String> {
    let (policy, digest, tools) = verified(data, refreshed)?;
    if tools.is_empty() {
        return Err("Empty catalog".into());
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute_batch(include_str!("../../registry/retire_examples.sql"))
        .map_err(|e| e.to_string())?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS source_policy(id INTEGER PRIMARY KEY, version INTEGER NOT NULL,digest TEXT NOT NULL)").map_err(|e|e.to_string())?;
    let updated = tx.execute("INSERT INTO source_policy VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET version=excluded.version,digest=excluded.digest WHERE excluded.version>version OR (excluded.version=version AND excluded.digest=digest)",params![policy.version,digest]).map_err(|e|e.to_string())?;
    if updated == 0 {
        return Err("Source rollback prevented".into());
    }
    let pinned =
        regex::Regex::new(r"^https://github\.com/[\w.-]+/[\w.-]+/tree/[a-f0-9]{40}/[\w./-]+$")
            .unwrap();
    let old = tx
        .prepare(
            "SELECT slug,repo_url FROM plugins WHERE repo_url LIKE 'https://github.com/%/tree/%'",
        )
        .and_then(|mut st| {
            st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<Result<BTreeMap<_, _>, _>>()
        })
        .map_err(|e| e.to_string())?;
    for url in old.values().filter(|url| pinned.is_match(url)) {
        tx.execute(
            "UPDATE plugins SET canonical_id=id WHERE repo_url=?1",
            [url],
        )
        .map_err(|e| e.to_string())?;
    }
    let mut changed = false;
    let mut seen = std::collections::HashSet::new();
    for tool in tools {
        let url = tool.repo_url;
        let slug = make_slug(&tool.name, &url);
        if !pinned.is_match(&url)
            || url.contains("..")
            || !seen.insert(slug.clone())
            || !matches!(
                tool.format_type.as_str(),
                "skill_md" | "agent_plugin_v1" | "mcp_json"
            )
        {
            return Err("Invalid catalog entry".into());
        }
        if let Some(previous) = old.get(&slug).filter(|u| pinned.is_match(u)) {
            tx.execute(
                "UPDATE plugins SET repo_url=?1,canonical_id=NULL WHERE repo_url=?2",
                params![url, previous],
            )
            .map_err(|e| e.to_string())?;
        }
        let before: i64 = tx.query_row("SELECT count(*) FROM plugin_versions v JOIN plugins p ON v.plugin_id=p.id WHERE p.repo_url=?1", [&url], |r| r.get(0)).map_err(|e| e.to_string())?;
        ingest_with_source(
            &tx,
            &RawPlugin {
                repo_url: url.clone(),
                name: tool.name,
                description: tool.description,
                category: tool.category,
                format_type: tool.format_type,
                manifest_content: tool.manifest_content,
                extra_files: tool.extra_files,
                is_fork: false,
                github_stars: tool.github_stars,
                stars_delta_30d: 0,
                last_commit_at: tool.last_commit_at,
                has_license: true,
            },
            &tool.provenance,
        )?;
        tx.execute("UPDATE plugin_versions SET manifest_json=json_set(manifest_json,'$._source',json(?1))
                    WHERE plugin_id=(SELECT id FROM plugins WHERE repo_url=?2) AND (?3 IS NULL OR version_digest=?3)",
                   params![tool.provenance.to_string(), url, tool.provenance["sha256"].as_str()])
            .map_err(|e| e.to_string())?;
        let after: i64 = tx.query_row("SELECT count(*) FROM plugin_versions v JOIN plugins p ON v.plugin_id=p.id WHERE p.repo_url=?1", [&url], |r| r.get(0)).map_err(|e| e.to_string())?;
        changed |= before != after;
    }
    tx.execute(
        "INSERT OR REPLACE INTO catalog_state VALUES(1,?1)",
        [refreshed],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("UPDATE plugins SET canonical_id=id WHERE id IN (SELECT plugin_id FROM plugin_versions WHERE security_status!='PASS' OR needs_reverify=1) AND repo_url LIKE 'https://github.com/%/tree/%'",[]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    crate::safety::recheck(conn)?;
    Ok(changed)
}

#[test]
fn bundled_tools_resolve_once() {
    let db = crate::db::init_db(std::path::Path::new(":memory:")).unwrap();
    assert!(seed_bundled_tools(&db).unwrap());
    assert!(!seed_bundled_tools(&db).unwrap());
    db.execute("UPDATE catalog_state SET refreshed=1", [])
        .unwrap();
    seed_bundled_tools(&db).unwrap();
    let stamp: i64 = db
        .query_row("SELECT refreshed FROM catalog_state", [], |r| r.get(0))
        .unwrap();
    assert!(stamp > 1);
    db.execute("UPDATE catalog_state SET refreshed=refreshed+1", [])
        .unwrap();
    assert!(!seed_bundled_tools(&db).unwrap());
    assert_eq!(
        db.query_row("SELECT refreshed FROM catalog_state", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        stamp + 1
    );
    let cards = query_plugins(&db, "", "", "", "PASS").unwrap();
    assert_eq!(
        cards.len(),
        verified(include_str!(concat!(env!("OUT_DIR"), "/upstream.json")), 0)
            .unwrap()
            .2
            .len()
    );
    for card in cards {
        let pkg = resolve_package(&db, &card.slug, Some(&card.version_digest)).unwrap();
        if let Some(source) = &card.provenance {
            assert_eq!(source["url"], card.repo_url);
            assert_eq!(source["sha256"], card.version_digest);
        }
        assert!(card.repo_url.starts_with("https://github.com/"));
        assert!(pkg.files.keys().any(|k| k.starts_with("LICENSE")));
        assert!(pkg.files.contains_key(match card.format_type.as_str() {
            "mcp_json" => "mcp.json",
            "agent_plugin_v1" => "plugin.json",
            _ => "SKILL.md",
        }));
    }
}

pub fn query_plugins(
    conn: &Connection,
    q: &str,
    category: &str,
    format_type: &str,
    security: &str,
) -> Result<Vec<PluginCard>, String> {
    let mut sql = String::from(
        "SELECT p.id, p.slug, p.repo_url, p.name, COALESCE(p.description, ''), COALESCE(p.category, 'automation'),
                p.format_type, p.github_stars, p.stars_delta_30d, p.last_commit_at,
                v.id, v.version_digest, v.security_status, v.needs_reverify, json_extract(v.manifest_json,'$._source'), v.raw_content, v.manifest_json, v.scanned_at
         FROM plugins p
         JOIN plugin_versions v ON v.id = (
             SELECT id FROM plugin_versions WHERE plugin_id = p.id ORDER BY scanned_at DESC, rowid DESC LIMIT 1
         )
         WHERE p.canonical_id IS NULL",
    );

    let mut bind_vals: Vec<String> = Vec::new();
    if !q.trim().is_empty() {
        let like = format!("%{}%", q.trim());
        sql.push_str(" AND (p.name LIKE ? OR p.description LIKE ? OR p.slug LIKE ?)");
        bind_vals.push(like.clone());
        bind_vals.push(like.clone());
        bind_vals.push(like);
    }
    if !category.trim().is_empty() {
        sql.push_str(" AND p.category = ?");
        bind_vals.push(category.trim().to_string());
    }
    if !format_type.trim().is_empty() {
        sql.push_str(" AND p.format_type = ?");
        bind_vals.push(format_type.trim().to_string());
    }
    if !security.trim().is_empty() {
        sql.push_str(" AND v.security_status = ?");
        bind_vals.push(security.trim().to_uppercase());
    }
    sql.push_str(" ORDER BY p.stars_delta_30d DESC, p.github_stars DESC");

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("query plugins prepare failed: {e}"))?;
    let param_refs: Vec<&dyn rusqlite::ToSql> = bind_vals
        .iter()
        .map(|s| s as &dyn rusqlite::ToSql)
        .collect();

    let rows = stmt
        .query_map(param_refs.as_slice(), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, String>(10)?,
                row.get::<_, String>(11)?,
                row.get::<_, String>(12)?,
                row.get::<_, i64>(13)? != 0,
                crate::rotator::read_source(row, 14)?,
                row.get::<_, String>(15)?,
                row.get::<_, String>(16)?,
                row.get::<_, Option<String>>(17)?,
            ))
        })
        .map_err(|e| format!("query plugins map failed: {e}"))?;

    let mut items = Vec::new();
    for r in rows.flatten() {
        let fb = aggregate_version_feedback(conn, &r.10);
        items.push(PluginCard {
            id: r.0,
            slug: r.1,
            security_tier: crate::tiers::classify(&r.6, &r.2, &r.11, &r.15, &r.16, &r.12, r.13)
                .into(),
            script_review: crate::script_review::notice(&r.2, &r.11),
            repo_url: r.2,
            name: r.3,
            description: r.4,
            category: r.5,
            manifest_checks: crate::compatibility::issues(&r.6, &r.15),
            scanned_at: r.17,
            format_type: r.6,
            github_stars: r.7,
            stars_delta_30d: r.8,
            last_commit_at: r.9,
            version_digest: r.11,
            provenance: r.14,
            security_status: r.12,
            needs_reverify: r.13,
            score: 0.0,
            pass_rate: fb.pass_rate,
            wilson_lower_bound: fb.wilson_lower_bound,
            feedback_events: fb.events,
        });
    }
    Ok(items)
}

pub fn resolve_package(
    conn: &Connection,
    slug: &str,
    digest: Option<&str>,
) -> Result<ResolvedPackage, String> {
    let (plugin_id, resolved_slug, name, format_type, repo_url): (
        String,
        String,
        String,
        String,
        String,
    ) = conn
        .query_row(
            "SELECT COALESCE(canonical_id, id), slug, name, format_type, repo_url
             FROM plugins WHERE (slug = ?1 OR id = ?1) AND canonical_id IS NOT id",
            params![slug],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|_| format!("plugin '{slug}' not found"))?;

    let (version_digest, manifest_json, raw_content, security_status, needs_reverify): (
        String,
        String,
        String,
        String,
        bool,
    ) = if let Some(d) = digest.filter(|s| !s.trim().is_empty()) {
        conn.query_row(
            "SELECT version_digest, manifest_json, raw_content, security_status, needs_reverify
             FROM plugin_versions WHERE plugin_id = ?1 AND version_digest = ?2",
            params![plugin_id, d],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, i64>(4)? != 0,
                ))
            },
        )
        .map_err(|_| "requested version_digest not found".to_string())?
    } else {
        conn.query_row(
            "SELECT version_digest, manifest_json, raw_content, security_status, needs_reverify
             FROM plugin_versions WHERE plugin_id = ?1 ORDER BY scanned_at DESC, rowid DESC LIMIT 1",
            params![plugin_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, i64>(4)? != 0,
                ))
            },
        )
        .map_err(|_| "no version found for plugin".to_string())?
    };

    let main_filename = match format_type.as_str() {
        "skill_md" => "SKILL.md",
        "mcp_json" => "mcp.json",
        "agent_plugin_v1" => "plugin.json",
        "dsh_bundle" => "package.json",
        _ => "manifest.txt",
    };

    let mut files = BTreeMap::new();
    files.insert(main_filename.to_string(), raw_content);

    if let Ok(manifest_val) = serde_json::from_str::<Value>(&manifest_json) {
        if let Some(extra) = manifest_val.get("_extra_files").and_then(|v| v.as_object()) {
            for (k, v) in extra {
                if let Some(s) = v.as_str() {
                    files.insert(k.clone(), s.to_string());
                }
            }
        }
    }

    Ok(ResolvedPackage {
        provenance: serde_json::from_str::<Value>(&manifest_json).unwrap_or_default()["_source"]
            .clone(),
        slug: resolved_slug,
        name,
        repo_url,
        format_type,
        version_digest,
        security_status,
        needs_reverify,
        files,
    })
}

#[test]
fn signed_snapshot_rejects_tampering_and_rollback() {
    let data = include_str!(concat!(env!("OUT_DIR"), "/upstream.json"));
    let (policy, _, _) = verified(data, 0).unwrap();
    assert!(verified(data, policy.expires).is_err());
    let mut bad: Value = serde_json::from_str(data).unwrap();
    bad["catalog"] = json!("[]");
    assert!(verified(&bad.to_string(), 0).is_err());
    let mut bad: Value = serde_json::from_str(data).unwrap();
    bad["sources"]["payload"] = json!("{}");
    assert!(verified(&bad.to_string(), 0).is_err());
    let db = crate::db::init_db(std::path::Path::new(":memory:")).unwrap();
    seed_bundled_tools(&db).unwrap();
    db.execute("UPDATE source_policy SET version=version+1", [])
        .unwrap();
    assert_eq!(
        apply_catalog(&db, data, 1).unwrap_err(),
        "Source rollback prevented"
    );
}
