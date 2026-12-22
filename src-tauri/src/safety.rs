use crate::{
    agents::{audit_contents, ResolvedPackage},
    sample_data::resolve_package,
    storage::{atomic_write, StorageRoot},
    sync, AppState,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    sync::Mutex,
};
use tauri::Manager;

const FEED_URL: &str = "https://serialnumber9.github.io/Lyrito-Registry/feed.json";
const FEED_KEY: &str = "44a60496b7bd6742dea4339132361d79c9284b902a626f8d49a70414ecc78493";

pub(crate) const TEMP_KEY: &str = "319ff8ef77692ce538e8be45ce78f1328e48b8a0035e6c4b10569cb96eefc362";
const TEMP_URL: &str =
    "https://raw.githubusercontent.com/SerialNumber9/Lyrito-Registry/main/quarantine.json";
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Reason {
    Content,
    Identity,
    Remote,
    Advisory,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Policy {
    publishers: BTreeMap<String, String>,
    signatures: BTreeMap<String, String>,
    revoked: BTreeSet<String>,
    require_signed: bool,
    feed_version: u64,
    quarantine_version: u64,
    quarantine: BTreeMap<String, Reason>,
}
fn bytes(s: &str, n: usize) -> Result<Vec<u8>, String> {
    if s.len() != 2 * n || !s.is_ascii() {
        return Err("Invalid length".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| "Invalid hex".into()))
        .collect()
}
pub(crate) fn verify(key: &str, msg: &str, sig: &str) -> Result<(), String> {
    use ring::signature::{UnparsedPublicKey, ED25519};
    UnparsedPublicKey::new(&ED25519, bytes(key, 32)?)
        .verify(msg.as_bytes(), &bytes(sig, 64)?)
        .map_err(|_| "Invalid signature".into())
}
fn path() -> std::path::PathBuf {
    StorageRoot::resolve().config_dir().join("security.json")
}
fn load() -> Result<Policy, String> {
    match std::fs::read(path()) {
        Ok(data) => {
            let p: Policy = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            p.validate()?;
            Ok(p)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Policy::default()),
        Err(e) => Err(e.to_string()),
    }
}
impl Policy {
    fn validate(&self) -> Result<(), String> {
        for d in self
            .revoked
            .iter()
            .chain(self.signatures.keys())
            .chain(self.quarantine.keys())
        {
            bytes(d, 32)?;
            if d.to_lowercase() != *d {
                return Err("Expected lowercase digest".into());
            }
        }
        for (url, k) in &self.publishers {
            if url.trim().is_empty() {
                return Err("Missing source".into());
            }
            bytes(k, 32)?;
        }
        for s in self.signatures.values() {
            bytes(s, 64)?;
        }
        Ok(())
    }
    fn source(&self, p: &ResolvedPackage) -> Result<&'static str, String> {
        if self.revoked.contains(&p.version_digest) {
            return Err("Version withdrawn".into());
        }
        if self.quarantine.contains_key(&p.version_digest) {
            return Err("Version paused".into());
        }
        if let Some(key) = self.publishers.get(&p.repo_url) {
            let msg = format!(
                "lyrito-v1\n{}\n{}\n{}\n{}",
                p.repo_url, p.slug, p.format_type, p.version_digest
            );
            verify(
                key,
                &msg,
                self.signatures
                    .get(&p.version_digest)
                    .ok_or("Missing signature")?,
            )?;
            Ok("verified")
        } else if self.require_signed {
            Err("Unverified publisher".into())
        } else {
            Ok("unknown")
        }
    }
    fn merge(&mut self, key: &str, body: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Envelope {
            payload: String,
            signature: String,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Feed {
            version: u64,
            revoked: BTreeSet<String>,
            #[serde(default)]
            signatures: BTreeMap<String, String>,
        }
        let env: Envelope = serde_json::from_str(body).map_err(|e| e.to_string())?;
        verify(
            key,
            &format!("lyrito-feed-v1\n{}", env.payload),
            &env.signature,
        )?;
        let f: Feed = serde_json::from_str(&env.payload).map_err(|e| e.to_string())?;
        if f.version == 0 || f.version < self.feed_version {
            return Err("Stale withdrawal list".into());
        }
        self.feed_version = f.version;
        self.revoked.extend(f.revoked);
        self.signatures.extend(f.signatures);
        self.validate()
    }
    fn temporary(&mut self, key: &str, body: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Envelope {
            payload: String,
            signature: String,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Snapshot {
            version: u64,
            quarantine: BTreeMap<String, Reason>,
        }
        let env: Envelope = serde_json::from_str(body).map_err(|e| e.to_string())?;
        verify(
            key,
            &format!("lyrito-quarantine-v1\n{}", env.payload),
            &env.signature,
        )?;
        let f: Snapshot = serde_json::from_str(&env.payload).map_err(|e| e.to_string())?;
        if f.version == 0
            || f.version < self.quarantine_version
            || self.quarantine.keys().any(|d| !f.quarantine.contains_key(d))
            || (f.version == self.quarantine_version && f.quarantine != self.quarantine)
            || f.quarantine.keys().any(|d| {
                d.len() != 64
                    || !d
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
        {
            return Err("Invalid quarantine snapshot".into());
        }
        self.quarantine_version = f.version;
        self.quarantine = f.quarantine;
        Ok(())
    }
    fn download(url: &str) -> Result<String, String> {
        let response = reqwest::blocking::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .and_then(|c| c.get(url).send())
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Feed unavailable")?;
        let mut body = String::new();
        response
            .take(1048577)
            .read_to_string(&mut body)
            .map_err(|e| e.to_string())?;
        if body.len() > 1048576 {
            return Err("Oversized feed".into());
        }
        Ok(body)
    }
}
pub fn check_digest(d: &str) -> Result<(), String> {
    let p = load()?;
    let d = d.trim_start_matches("sha256:");
    if p.revoked.contains(d) || p.quarantine.contains_key(d) {
        Err("Version withdrawn".into())
    } else {
        Ok(())
    }
}
pub fn authorize(p: &ResolvedPackage) -> Result<(), String> {
    load()?.source(p).map(|_| ())
}

#[derive(Default, Serialize)]
pub struct Report {
    read: bool,
    write: bool,
    network: bool,
    command: bool,
    pub partial: bool,
    blocked: bool,
    warn: bool,
    hidden: bool,
}
impl Report {
    pub fn inspect(&mut self, name: &str, text: &str) {
        let s = text.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
        self.read |= has(&[
            "readfile",
            "read_text",
            "open(",
            "read file",
            "读取",
            "文件",
            "filesystem",
            "read_file",
        ]);
        self.write |= has(&[
            "writefile",
            "write_text",
            "write_file",
            "save(",
            "delete",
            "写入",
            "删除",
            "保存",
            "生成文件",
            "filesystem",
        ]);
        self.network |= has(&[
            "http:",
            "https:",
            "fetch(",
            "requests.",
            "curl ",
            "wget ",
            "socket",
            "联网",
            "上传",
            "npx",
            "uvx",
        ]);
        self.command |= has(&[
            "\"command\"",
            "exec(",
            "subprocess",
            "shell",
            "bash ",
            "powershell",
            "执行命令",
            "运行脚本",
        ]) || [
            ".py", ".js", ".sh", ".exe", ".ps1", ".bat", ".ts", ".cmd", ".mjs",
        ]
        .iter()
        .any(|x| name.to_lowercase().ends_with(x));
        let result = crate::scanner::scan_content(text, None, None);
        self.blocked |= result.status == "BLOCK";
        self.warn |= result.status == "WARN";
        self.hidden |= result
            .findings
            .iter()
            .any(|f| f.rule_id.contains("INJECTION") || f.rule_id.contains("HIDDEN"));
    }
}
pub fn recheck(conn: &Connection) -> Result<(), String> {
    let policy = load()?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    {
        let mut st=tx.prepare("SELECT v.id,p.slug,v.version_digest FROM plugin_versions v JOIN plugins p ON p.id=v.plugin_id WHERE p.canonical_id IS NULL AND v.security_status='PASS'").map_err(|e|e.to_string())?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        for (id, slug, d) in rows {
            if policy.revoked.contains(&d)
                || resolve_package(&tx, &slug, Some(&d))
                    .and_then(|mut p| {
                        p.needs_reverify = false;
                        audit_contents(&p)
                    })
                    .is_err()
            {
                tx.execute("UPDATE plugin_versions SET security_status='BLOCK',needs_reverify=1 WHERE id=?1",[id]).map_err(|e|e.to_string())?;
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn cmd_security(
    app: tauri::AppHandle,
    config: Option<String>,
    refresh: bool,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || update(app, config, refresh))
        .await
        .map_err(|e| e.to_string())?
}

fn update(app: tauri::AppHandle, config: Option<String>, refresh: bool) -> Result<Value, String> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().map_err(|_| "busy")?;
    let mut p = load()?;
    let save = config.is_some();
    if let Some(raw) = config {
        let mut next: Policy = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        next.validate()?;
        next.quarantine = p.quarantine;
        next.quarantine_version = p.quarantine_version;
        next.feed_version = p.feed_version;
        next.revoked.extend(p.revoked);
        p = next;
    }
    let mut offline = false;
    if refresh {
        let mut next = p.clone();
        if Policy::download(FEED_URL)
            .and_then(|b| next.merge(FEED_KEY, &b))
            .is_ok()
        {
            p = next;
        } else {
            offline = true;
        }
        if Policy::download(TEMP_URL)
            .and_then(|b| p.temporary(TEMP_KEY, &b))
            .is_err()
        {
            offline = true;
        }
    }
    let raw = serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?;
    if save || refresh {
        atomic_write(&path(), &raw)?;
    }
    let state = app.state::<AppState>();
    let conn = state.conn.lock().map_err(|_| "busy")?;
    recheck(&conn)?;
    let mut reports = BTreeMap::new();
    let mut blocked = BTreeSet::new();
    let mut st=conn.prepare("SELECT p.slug,v.version_digest FROM plugin_versions v JOIN plugins p ON p.id=v.plugin_id WHERE p.canonical_id IS NULL").map_err(|e|e.to_string())?;
    for row in st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?
    {
        let (slug, d) = row.map_err(|e| e.to_string())?;
        let pkg = resolve_package(&conn, &slug, Some(&d))?;
        let source = p.source(&pkg).unwrap_or("denied");
        let mut report = Report::default();
        for (n, s) in &pkg.files {
            report.inspect(n, s)
        }
        let denied = crate::mcp::validate(&pkg).is_err()
            || source == "denied"
            || pkg.security_status != "PASS"
            || pkg.needs_reverify;
        if denied {
            blocked.insert((slug.clone(), d.clone()));
        }
        reports.insert(format!("{slug}:{d}"),json!({"source":source,"report":report,"denied":denied,"revoked":p.revoked.contains(&d)}));
    }
    let mut alerts = vec![];
    let mut affected = BTreeMap::<String, Vec<String>>::new();
    for profile in sync::list_profiles() {
        for (slug, e) in sync::load_lockfile(&profile)?.entries {
            let d = e.pinned_digest.trim_start_matches("sha256:");
            if p.revoked.contains(d)
                || p.quarantine.contains_key(d)
                || blocked.contains(&(slug.clone(), d.to_owned()))
                || (e.remote_security_status.as_deref() == Some("BLOCK")
                    && e.remote_latest_digest.as_ref() == Some(&e.pinned_digest))
            {
                affected
                    .entry(d.to_owned())
                    .or_default()
                    .push(format!("{profile} / {slug}"));
                alerts.push(format!("{profile} / {slug}"));
                if e.enabled {
                    sync::toggle_entry_enabled(&profile, &slug, false)?;
                }
            }
        }
    }
    Ok(
        json!({"connections":crate::agents::connections(),"config":raw,"reports":reports,"affected":affected,"alerts":alerts,"offline":offline,"subscribed":true,"version":p.feed_version}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
    #[test]
    fn temporary_is_scoped() {
        let signer = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = hex(signer.public_key().as_ref());
        let mut p = Policy::default();
        let d = "ab".repeat(32);
        let signed = |v, items: Value| {
            let payload = json!({"version":v,"quarantine":items}).to_string();
            let signature = hex(signer
                .sign(format!("lyrito-quarantine-v1\n{payload}").as_bytes())
                .as_ref());
            json!({"payload":payload,"signature":signature}).to_string()
        };
        let notice = signed(2, json!({(d.clone()):"identity"}));
        assert!(p.temporary(FEED_KEY, &notice).is_err());
        p.temporary(&key, &notice).unwrap();
        assert!(p.temporary(&key, &signed(2, json!({}))).is_err());
        assert!(p
            .temporary(&key, &signed(3, json!({"bad":"remote"})))
            .is_err());
        assert!(p.quarantine.contains_key(&d));
        p.revoked.insert(d.clone());
        assert!(p.temporary(&key, &signed(3, json!({}))).is_err());
        p.temporary(&key, &signed(3, json!({(d.clone()):"identity"})))
            .unwrap();
        assert!(p.quarantine.contains_key(&d) && p.revoked.contains(&d));
        assert!(p.temporary(&key, &notice).is_err());
    }
    #[test]
    fn signed_notice() {
        let signer = Ed25519KeyPair::from_seed_unchecked(&[9; 32]).unwrap();
        let key = hex(signer.public_key().as_ref());
        let mut p = Policy::default();
        let d = "ab".repeat(32);
        let payload = json!({"version":1,"revoked":[d]}).to_string();
        let sig = hex(signer
            .sign(format!("lyrito-feed-v1\n{payload}").as_bytes())
            .as_ref());
        assert!(p
            .merge(&key, &json!({"payload":"{}","signature":sig}).to_string())
            .is_err());
        assert!(p.revoked.is_empty());
        p.merge(
            &key,
            &json!({"payload":payload,"signature":sig}).to_string(),
        )
        .unwrap();
        assert!(p.revoked.contains(&d));
        assert_eq!(p.feed_version, 1);
        p.feed_version = 2;
        assert!(p
            .merge(
                &key,
                &json!({"payload":payload,"signature":sig}).to_string()
            )
            .is_err());
        assert_eq!(p.feed_version, 2);
    }

    #[test]
    fn policy_cannot_override_registry() {
        for field in ["feed_url", "feed_key"] {
            assert!(serde_json::from_value::<Policy>(json!({(field): "override"})).is_err());
        }
        let config = serde_json::to_value(Policy::default()).unwrap();
        assert!(config.get("feed_url").is_none() && config.get("feed_key").is_none());
    }

    #[test]
    #[ignore = "requires live GitHub Registry"]
    fn live_quarantine() {
        let mut p = Policy::default();
        p.temporary(TEMP_KEY, &Policy::download(TEMP_URL).unwrap())
            .unwrap();
        assert!(p.quarantine_version > 0);
    }

    #[test]
    #[ignore = "requires live GitHub Pages"]
    fn live_feed() {
        let mut p = Policy::default();
        p.merge(FEED_KEY, &Policy::download(FEED_URL).unwrap()).unwrap();
        assert!(p.feed_version > 0);
    }
    #[test]
    fn capabilities() {
        let mut r = Report::default();
        r.inspect("main.py", "read_text() write_text() https://example.org");
        assert!(r.command && r.read && r.write && r.network);
    }
}

#[test]
fn historical_recheck() {
    let db = crate::db::init_db(std::path::Path::new(":memory:")).unwrap();
    crate::sample_data::seed_bundled_tools(&db).unwrap();
    let card = crate::sample_data::query_plugins(&db, "", "", "", "PASS")
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let mut pkg = resolve_package(&db, &card.slug, None).unwrap();
    let mut p = Policy {
        require_signed: true,
        ..Default::default()
    };
    assert!(p.source(&pkg).is_err());
    pkg.repo_url = "https://example.org/project".into();
    assert!(p.source(&pkg).is_err());
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    p.publishers
        .insert(pkg.repo_url.clone(), hex(key.public_key().as_ref()));
    let msg = format!(
        "lyrito-v1\n{}\n{}\n{}\n{}",
        pkg.repo_url, pkg.slug, pkg.format_type, pkg.version_digest
    );
    p.signatures.insert(
        pkg.version_digest.clone(),
        hex(key.sign(msg.as_bytes()).as_ref()),
    );
    assert_eq!(p.source(&pkg).unwrap(), "verified");
    pkg.slug.push('x');
    assert!(p.source(&pkg).is_err());
    db.execute(
        "UPDATE plugin_versions SET raw_content='edited' WHERE version_digest=?1",
        [&card.version_digest],
    )
    .unwrap();
    recheck(&db).unwrap();
    recheck(&db).unwrap();
    assert_eq!(
        resolve_package(&db, &card.slug, None)
            .unwrap()
            .security_status,
        "BLOCK"
    );
}
