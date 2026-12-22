//! Remote R2 Shards x Local Profile Lockfile Sync Engine.
//!
//! Backed by Magpie-inspired StorageRoot (`crate::storage`):
//!   core.meta.json
//!   config/settings.json
//!   profiles/<name>/skill-lock.json
//!   registry/shards/<shard_id>.json
//!   cache/http/{manifest.etag, manifest.json, *.part}
//!   locks/{sync.lock, profile-<name>.lock}
//!   logs/{core.jsonl, circuit-breaker.json}

use chrono::{DateTime, Utc};
use reqwest::blocking::Client;
use reqwest::header::{ETAG, IF_NONE_MATCH, LAST_MODIFIED};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::agents::{detect_lifecycle_scripts, detect_local_agents, InstallResult, InstallTarget};
use crate::db::sha256_hex;
use crate::storage::{
    append_core_log, atomic_write as storage_atomic_write, check_breaker, load_core_meta,
    record_breaker_failure, record_breaker_success, save_core_meta, NamedFileLock, StorageRoot,
};

/// Default minimum interval between remote manifest checks (6h, inspired by dsh-agent-plugins-market).
pub const DEFAULT_MIN_REFRESH_SECS: i64 = 6 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MarketConfig {
    #[serde(default)]
    pub manifest_url: Option<String>,
    #[serde(default)]
    pub default_profile: Option<String>,
    /// UI language preference: "system" | "zh-CN" | "en"
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteShardRef {
    pub id: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub entry_count: usize,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteIndexManifest {
    pub protocol_version: String,
    pub generated_at: String,
    pub catalog_revision: String,
    #[serde(default)]
    pub featured_url: Option<String>,
    pub shards: Vec<RemoteShardRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteShardPlugin {
    pub slug: String,
    pub repo_url: String,
    #[serde(default = "default_format")]
    pub format_type: String,
    pub version_digest: String,
    #[serde(default = "default_pass")]
    pub security_status: String,
    #[serde(default)]
    pub needs_reverify: bool,
}

fn default_format() -> String {
    "skill_md".to_string()
}

fn default_pass() -> String {
    "PASS".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_target: Option<InstallTarget>,
    pub repo_url: String,
    pub format_type: String,
    #[serde(default)]
    pub shard_id: Option<String>,
    pub pinned_digest: String,
    pub remote_latest_digest: Option<String>,
    pub security_status_at_pin: String,
    pub remote_security_status: Option<String>,
    pub needs_reverify: bool,
    pub enabled: bool,
    /// "registry_ref" | "local_unmanaged"
    pub source_mode: String,
    #[serde(default)]
    pub restart_required: bool,
    #[serde(default)]
    pub build_script_warnings: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillLockfile {
    pub lock_version: u32,
    pub profile: String,
    pub presets: BTreeMap<String, Vec<String>>,
    pub active_preset: Option<String>,
    pub entries: BTreeMap<String, LockEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CachedManifestMeta {
    etag: Option<String>,
    last_modified: Option<String>,
    last_synced_at: Option<String>,
    manifest_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOutcome {
    pub profile: String,
    pub not_modified_304: bool,
    pub skipped_within_ttl: bool,
    pub offline_fallback: bool,
    pub stale_age_seconds: Option<i64>,
    pub warning: Option<String>,
    pub catalog_revision: Option<String>,
    pub shards_fetched: Vec<String>,
    pub shards_reused: Vec<String>,
    pub same_origin_rejected: Vec<String>,
    pub skipped_invalid_entries: usize,
    pub paused_for_reverify: Vec<String>,
    pub lockfile: SkillLockfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStatus {
    pub cache_dir: String,
    pub shard_count: usize,
    pub total_bytes: u64,
    pub orphan_shards: Vec<String>,
    pub last_synced_at: Option<String>,
    pub stale_age_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachePruneResult {
    pub removed_shards: Vec<String>,
    pub reclaimed_bytes: u64,
    pub remaining_shards: usize,
}

pub fn market_home() -> PathBuf {
    StorageRoot::resolve().root
}

pub fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    storage_atomic_write(path, content)
}

pub fn load_config() -> MarketConfig {
    let sr = StorageRoot::resolve();
    fs::read_to_string(sr.settings_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &MarketConfig) -> Result<MarketConfig, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let normalized = MarketConfig {
        manifest_url: cfg
            .manifest_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        default_profile: cfg
            .default_profile
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        language: cfg
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| matches!(*s, "system" | "zh-CN" | "en"))
            .map(str::to_string),
    };
    let body = serde_json::to_string_pretty(&normalized)
        .map_err(|e| format!("serialize settings.json failed: {e}"))?;
    atomic_write(&sr.settings_path(), &format!("{body}\n"))?;
    Ok(normalized)
}

pub fn list_profiles() -> Vec<String> {
    profile_names(&StorageRoot::resolve()).into_keys().collect()
}

pub fn profile_names(sr: &StorageRoot) -> BTreeMap<String, String> {
    let mut names = BTreeMap::from([("default".into(), "default".into())]);
    if let Ok(entries) = fs::read_dir(sr.profiles_dir()) {
        for entry in entries.flatten() {
            let Ok(id) = entry.file_name().into_string() else { continue };
            if id == "default" || validate_profile_name(&id).is_err() || id.trim() != id
                || !entry.file_type().is_ok_and(|ty| ty.is_dir()) {
                continue;
            }
            let name = fs::read_to_string(entry.path().join("display-name.txt"))
                .ok().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| id.clone());
            names.insert(id, name);
        }
    }
    names
}

pub fn manage_profile(sr: &StorageRoot, action: &str, id: &str, name: &str) -> Result<String, String> {
    sr.ensure_layout()?;
    let _guard = NamedFileLock::acquire(&sr.locks_dir(), "manage-profiles")?;
    let profiles = profile_names(sr);
    let creating = action == "create";
    if !creating && (id == "default" || !profiles.contains_key(id)) {
        return Err("invalidProfile".into());
    }
    let id = if creating { format!("space-{}", uuid::Uuid::new_v4().simple()) } else { id.to_owned() };
    let _profile = acquire_profile_lock(sr, &id)?;
    let dir = profile_dir(sr, &id)?;
    let name = name.trim();
    match action {
        "create" | "rename" => {
            if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
                return Err("invalidSpaceName".into());
            }
            if ["默认空间", "Default space"].iter().any(|s| name.eq_ignore_ascii_case(s))
                || profiles.iter().any(|(key, n)| key != &id && n.to_lowercase() == name.to_lowercase()) {
                return Err("duplicateSpace".into());
            }
            if creating {
                fs::create_dir(&dir).map_err(|e| e.to_string())?;
            }
            if let Err(e) = atomic_write(&dir.join("display-name.txt"), name) {
                if creating { let _ = fs::remove_dir(&dir); }
                return Err(e);
            }
            Ok(id)
        }
        "delete" => {
            let archive = sr.root.join("deleted-profiles");
            fs::create_dir_all(&archive).map_err(|e| e.to_string())?;
            fs::rename(dir, archive.join(format!("{}-{}", id, uuid::Uuid::new_v4())))
                .map_err(|e| e.to_string())?;
            Ok("default".into())
        }
        _ => Err("invalidProfile".into()),
    }
}

#[test]
fn space_lifecycle() {
    let sr = StorageRoot { root: std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()), mode: "explicit_flag" };
    assert_eq!(profile_names(&sr).len(), 1);
    assert!(manage_profile(&sr, "delete", "default", "").is_err());
    assert!(manage_profile(&sr, "rename", "default", "a").is_err());
    assert!(manage_profile(&sr, "create", "", " ").is_err());
    assert!(manage_profile(&sr, "delete", "../", "").is_err());
    let id = manage_profile(&sr, "create", "", "项目 A").unwrap();
    assert!(manage_profile(&sr, "create", "", "项目 a").is_err());
    let dir = sr.profiles_dir().join(&id);
    fs::write(dir.join("skill-lock.json"), "{}").unwrap();
    manage_profile(&sr, "rename", &id, "工作").unwrap();
    assert_eq!(profile_names(&sr)[&id], "工作");
    assert!(dir.join("skill-lock.json").exists());
    manage_profile(&sr, "delete", &id, "").unwrap();
    assert_eq!(profile_names(&sr).len(), 1);
    let backup = fs::read_dir(sr.root.join("deleted-profiles")).unwrap().next().unwrap().unwrap();
    assert!(backup.path().join("skill-lock.json").exists());
    fs::create_dir(sr.profiles_dir().join("work")).unwrap();
    assert_eq!(profile_names(&sr)["work"], "work");
    fs::remove_dir_all(sr.root).unwrap();
}

fn validate_profile_name(profile: &str) -> Result<String, String> {
    let clean = profile.trim();
    if clean.is_empty()
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("Invalid profile name: '{profile}'"));
    }
    Ok(clean.to_string())
}

fn profile_dir(sr: &StorageRoot, profile: &str) -> Result<PathBuf, String> {
    Ok(sr.profiles_dir().join(validate_profile_name(profile)?))
}

fn acquire_profile_lock(sr: &StorageRoot, profile: &str) -> Result<NamedFileLock, String> {
    let clean = validate_profile_name(profile)?;
    NamedFileLock::acquire(&sr.locks_dir(), &format!("profile-{clean}"))
}

fn default_lockfile(profile: &str) -> SkillLockfile {
    let mut presets = BTreeMap::new();
    presets.insert("default".to_string(), Vec::new());
    SkillLockfile {
        lock_version: 1,
        profile: profile.to_string(),
        presets,
        active_preset: Some("default".to_string()),
        entries: BTreeMap::new(),
    }
}

pub fn load_lockfile(profile: &str) -> Result<SkillLockfile, String> {
    let sr = StorageRoot::resolve();
    let dir = profile_dir(&sr, profile)?;
    let path = dir.join("skill-lock.json");
    if !path.exists() {
        return Ok(default_lockfile(profile));
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("read skill-lock.json failed: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse skill-lock.json failed: {e}"))
}

fn save_lockfile_atomic(dir: &Path, lockfile: &SkillLockfile) -> Result<(), String> {
    let path = dir.join("skill-lock.json");
    let body = serde_json::to_string_pretty(lockfile)
        .map_err(|e| format!("serialize skill-lock.json failed: {e}"))?;
    atomic_write(&path, &format!("{body}\n"))
}

fn normalize_digest(raw: &str) -> String {
    if raw.starts_with("sha256:") {
        raw.to_string()
    } else {
        format!("sha256:{raw}")
    }
}

fn risk_rank(status: &str) -> u8 {
    match status {
        "BLOCK" => 2,
        "WARN" => 1,
        _ => 0,
    }
}

fn extract_origin(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme_l = scheme.to_ascii_lowercase();
    if scheme_l != "https" && scheme_l != "http" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() {
        return None;
    }
    Some((scheme_l, authority.to_ascii_lowercase()))
}

fn is_same_origin(manifest_url: &str, shard_url: &str) -> bool {
    match (extract_origin(manifest_url), extract_origin(shard_url)) {
        (Some(m), Some(s)) => m == s,
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn pin_installed_entry(
    profile: &str,
    slug: &str,
    repo_url: &str,
    format_type: &str,
    shard_id: Option<String>,
    digest: &str,
    security_status: &str,
    result: &InstallResult,
) -> Result<SkillLockfile, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let dir = profile_dir(&sr, profile)?;
    let _guard = acquire_profile_lock(&sr, profile)?;
    let mut lock = load_lockfile(profile)?;
    let pinned = normalize_digest(digest);
    let now = Utc::now().to_rfc3339();

    lock.entries.insert(
        slug.to_string(),
        LockEntry {
            repo_url: repo_url.to_string(),
            format_type: format_type.to_string(),
            shard_id,
            pinned_digest: pinned.clone(),
            remote_latest_digest: Some(pinned),
            security_status_at_pin: security_status.to_string(),
            remote_security_status: Some(security_status.to_string()),
            needs_reverify: false,
            enabled: security_status != "BLOCK",
            source_mode: "registry_ref".to_string(),
            install_target: Some(result.into()),
            restart_required: result.restart_required,
            build_script_warnings: result.build_script_warnings.clone(),
            updated_at: now,
        },
    );

    if let Some(ref active) = lock.active_preset {
        let preset_list = lock.presets.entry(active.clone()).or_default();
        if !preset_list.iter().any(|s| s == slug) {
            preset_list.push(slug.to_string());
        }
    }

    save_lockfile_atomic(&dir, &lock)?;
    append_core_log(&sr, "INFO", "pin_entry", &format!("{profile}/{slug}"));
    Ok(lock)
}

pub fn remove_lock_entry(profile: &str, slug: &str) -> Result<SkillLockfile, String> {
    remove_record(profile, slug, false)
}

#[tauri::command]
pub fn cmd_forget_local(profile: String, slug: String) -> Result<(), String> {
    remove_record(&profile, &slug, true).map(|_| ())
}

fn remove_record(profile: &str, slug: &str, local_only: bool) -> Result<SkillLockfile, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let dir = profile_dir(&sr, profile)?;
    let _guard = acquire_profile_lock(&sr, profile)?;
    let mut lock = load_lockfile(profile)?;
    if local_only && !lock.entries.get(slug).is_some_and(|e| e.source_mode == "local_unmanaged") {
        return Err("Local entry no longer available".into());
    }
    lock.entries.remove(slug);
    for list in lock.presets.values_mut() {
        list.retain(|s| s != slug);
    }
    save_lockfile_atomic(&dir, &lock)?;
    append_core_log(&sr, "INFO", "remove_entry", &format!("{profile}/{slug}"));
    Ok(lock)
}

pub fn toggle_entry_enabled(
    profile: &str,
    slug: &str,
    enabled: bool,
) -> Result<SkillLockfile, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let dir = profile_dir(&sr, profile)?;
    let _guard = acquire_profile_lock(&sr, profile)?;
    let mut lock = load_lockfile(profile)?;
    let entry = lock
        .entries
        .get_mut(slug)
        .ok_or_else(|| format!("Entry '{slug}' not found in profile '{profile}'"))?;

    if enabled {
        crate::safety::check_digest(&entry.pinned_digest)?;
        let remote_status = entry
            .remote_security_status
            .as_deref()
            .unwrap_or(&entry.security_status_at_pin);
        if remote_status == "BLOCK" {
            return Err(format!(
                "Refused to enable '{slug}': security_status is BLOCK."
            ));
        }
        if entry.needs_reverify {
            return Err(format!(
                "Refused to enable '{slug}': needs_reverify is true; review diff and upgrade first."
            ));
        }
    }

    entry.enabled = enabled;
    entry.updated_at = Utc::now().to_rfc3339();
    save_lockfile_atomic(&dir, &lock)?;
    Ok(lock)
}

pub fn switch_preset(profile: &str, preset_name: &str) -> Result<SkillLockfile, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let dir = profile_dir(&sr, profile)?;
    let _guard = acquire_profile_lock(&sr, profile)?;
    let mut lock = load_lockfile(profile)?;
    let target = preset_name.trim();
    if !lock.presets.contains_key(target) {
        return Err(format!("Preset '{target}' not found in profile '{profile}'"));
    }
    let allowed: HashSet<String> = lock.presets[target].iter().cloned().collect();
    lock.active_preset = Some(target.to_string());
    for (slug, entry) in &mut lock.entries {
        if crate::safety::check_digest(&entry.pinned_digest).is_err() || entry.needs_reverify || entry.remote_security_status.as_deref() == Some("BLOCK") {
            entry.enabled = false;
        } else {
            entry.enabled = allowed.contains(slug);
        }
    }
    save_lockfile_atomic(&dir, &lock)?;
    Ok(lock)
}

pub fn upgrade_lock_entry(
    profile: &str,
    slug: &str,
    accept_diff: bool,
) -> Result<SkillLockfile, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let dir = profile_dir(&sr, profile)?;
    let _guard = acquire_profile_lock(&sr, profile)?;
    let mut lock = load_lockfile(profile)?;
    let entry = lock
        .entries
        .get_mut(slug)
        .ok_or_else(|| format!("Entry '{slug}' not found in profile '{profile}'"))?;

    let remote_status = entry
        .remote_security_status
        .clone()
        .unwrap_or_else(|| entry.security_status_at_pin.clone());
    if remote_status == "BLOCK" {
        return Err(format!(
            "Refused to upgrade '{slug}': remote security_status is BLOCK."
        ));
    }
    if entry.needs_reverify && !accept_diff {
        return Err(format!(
            "Entry '{slug}' requires explicit confirmation (accept_diff=true) because needs_reverify is true."
        ));
    }
    if let Some(latest) = entry.remote_latest_digest.clone() {
        crate::safety::check_digest(&latest)?;
        entry.pinned_digest = latest;
        entry.security_status_at_pin = remote_status;
        entry.needs_reverify = false;
        entry.enabled = true;
        entry.updated_at = Utc::now().to_rfc3339();
    }

    save_lockfile_atomic(&dir, &lock)?;
    append_core_log(&sr, "INFO", "upgrade_entry", &format!("{profile}/{slug}"));
    Ok(lock)
}

pub fn scan_unmanaged_local_skills(profile: &str) -> Result<SkillLockfile, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let dir = profile_dir(&sr, profile)?;
    let _guard = acquire_profile_lock(&sr, profile)?;
    let mut lock = load_lockfile(profile)?;
    let now = Utc::now().to_rfc3339();

    let detected = detect_local_agents(false);
    for agent in detected.agents {
        let mut roots = vec![PathBuf::from(&agent.skills_dir)];
        if agent.id == "deepseek_harness" {
            roots.push(PathBuf::from(&agent.config_dir).join("plugins"));
        }

        for scan_root in roots {
            let Ok(rd) = fs::read_dir(&scan_root) else {
                continue;
            };
            for item in rd.flatten() {
                let p = item.path();
                if !p.is_dir() {
                    continue;
                }
                let Some(slug) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if lock.entries.contains_key(slug) {
                    continue;
                }

                let mut build_warnings = Vec::new();
                let (fmt, content) = if p.join("SKILL.md").exists() {
                    (
                        "skill_md",
                        fs::read_to_string(p.join("SKILL.md")).unwrap_or_default(),
                    )
                } else if p.join("mcp.json").exists() {
                    let raw = fs::read_to_string(p.join("mcp.json")).unwrap_or_default();
                    if serde_json::from_str::<Value>(&raw).is_err() {
                        continue;
                    }
                    ("mcp_json", raw)
                } else if p.join("package.json").exists() {
                    let raw = fs::read_to_string(p.join("package.json")).unwrap_or_default();
                    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
                        continue;
                    };
                    let is_dsh = parsed
                        .get("dsh")
                        .and_then(|v| v.get("bundle"))
                        .is_some();
                    if !is_dsh {
                        continue;
                    }
                    build_warnings = detect_lifecycle_scripts(&raw);
                    ("dsh_bundle", raw)
                } else {
                    continue;
                };

                let digest = normalize_digest(&sha256_hex(&content));
                lock.entries.insert(
                    slug.to_string(),
                    LockEntry {
                        install_target: None,
                        repo_url: format!("local://{}", p.to_string_lossy().replace('\\', "/")),
                        format_type: fmt.to_string(),
                        shard_id: None,
                        pinned_digest: digest,
                        remote_latest_digest: None,
                        security_status_at_pin: "UNVERIFIED".to_string(),
                        remote_security_status: None,
                        needs_reverify: false,
                        enabled: true,
                        source_mode: "local_unmanaged".to_string(),
                        restart_required: fmt != "skill_md",
                        build_script_warnings: build_warnings,
                        updated_at: now.clone(),
                    },
                );
            }
        }
    }

    save_lockfile_atomic(&dir, &lock)?;
    Ok(lock)
}

fn load_cached_meta(http_cache_dir: &Path) -> CachedManifestMeta {
    fs::read_to_string(http_cache_dir.join("manifest.etag"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_cached_meta(http_cache_dir: &Path, meta: &CachedManifestMeta) {
    if let Ok(body) = serde_json::to_string_pretty(meta) {
        let _ = atomic_write(&http_cache_dir.join("manifest.etag"), &format!("{body}\n"));
    }
}

fn stale_seconds(meta: &CachedManifestMeta) -> Option<i64> {
    meta.last_synced_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| (Utc::now() - dt.with_timezone(&Utc)).num_seconds().max(0))
}

fn active_manifest_shard_ids(http_cache_dir: &Path) -> HashSet<String> {
    fs::read_to_string(http_cache_dir.join("manifest.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<RemoteIndexManifest>(&raw).ok())
        .map(|m| m.shards.into_iter().map(|s| s.id).collect())
        .unwrap_or_default()
}

pub fn get_cache_status() -> CacheStatus {
    let sr = StorageRoot::resolve();
    let shards_dir = sr.shards_dir();
    let http_cache = sr.http_cache_dir();
    let meta = load_cached_meta(&http_cache);
    let known = active_manifest_shard_ids(&http_cache);

    let mut shard_count = 0usize;
    let mut total_bytes = 0u64;
    let mut orphan_shards = Vec::new();

    if let Ok(rd) = fs::read_dir(&shards_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            shard_count += 1;
            total_bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                if !known.is_empty() && !known.contains(stem) {
                    orphan_shards.push(stem.to_string());
                }
            }
        }
    }
    orphan_shards.sort();

    CacheStatus {
        cache_dir: shards_dir.to_string_lossy().to_string(),
        shard_count,
        total_bytes,
        orphan_shards,
        last_synced_at: meta.last_synced_at.clone(),
        stale_age_seconds: stale_seconds(&meta),
    }
}

pub fn prune_orphan_cache_in(shards_dir: &Path, http_cache_dir: &Path) -> Result<CachePruneResult, String> {
    let known = active_manifest_shard_ids(http_cache_dir);
    if known.is_empty() {
        return Ok(CachePruneResult {
            removed_shards: Vec::new(),
            reclaimed_bytes: 0,
            remaining_shards: 0,
        });
    }

    let mut removed_shards = Vec::new();
    let mut reclaimed_bytes = 0u64;
    let mut remaining_shards = 0usize;

    if let Ok(rd) = fs::read_dir(shards_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if known.contains(stem) {
                remaining_shards += 1;
            } else {
                let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(&p).is_ok() {
                    reclaimed_bytes += len;
                    removed_shards.push(stem.to_string());
                }
            }
        }
    }
    removed_shards.sort();

    Ok(CachePruneResult {
        removed_shards,
        reclaimed_bytes,
        remaining_shards,
    })
}

pub fn prune_orphan_cache() -> Result<CachePruneResult, String> {
    let sr = StorageRoot::resolve();
    prune_orphan_cache_in(&sr.shards_dir(), &sr.http_cache_dir())
}

pub fn sync_profile_catalog(
    profile: &str,
    manifest_url: &str,
    force_refresh: bool,
) -> Result<SyncOutcome, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;

    // Fast-fail if persistent circuit breaker is OPEN (maps to exit code 30 in lyrito)
    let _breaker = check_breaker(&sr)?;

    let shards_dir = sr.shards_dir();
    let http_cache_dir = sr.http_cache_dir();

    // Acquire cross-process sync lock first, then profile lock (consistent lock ordering avoids deadlock)
    let _sync_guard = NamedFileLock::acquire(&sr.locks_dir(), "sync")?;
    let dir = profile_dir(&sr, profile)?;
    let _profile_guard = acquire_profile_lock(&sr, profile)?;

    let mut lock = load_lockfile(profile)?;
    let mut meta = load_cached_meta(&http_cache_dir);

    let age = stale_seconds(&meta);
    let same_url = meta.manifest_url.as_deref() == Some(manifest_url);
    // Only the manifest is shared. Each profile still needs its own shard reconciliation.
    let cached = if same_url {
        fs::read_to_string(http_cache_dir.join("manifest.json"))
            .ok()
            .and_then(|body| serde_json::from_str::<RemoteIndexManifest>(&body).ok())
    } else {
        None
    };
    let within_ttl = !force_refresh && cached.is_some()
        && age.is_some_and(|secs| secs < DEFAULT_MIN_REFRESH_SECS);
    let mut not_modified = false;

    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .user_agent("lyrito-desktop/0.1")
        .build()
        .map_err(|e| format!("build http client failed: {e}"))?;

    let mut req = client.get(manifest_url);
    if cached.is_some() {
        if let Some(ref etag) = meta.etag {
            req = req.header(IF_NONE_MATCH, etag);
        }
    }

    let manifest = if within_ttl {
        cached.expect("TTL requires a valid manifest")
    } else {
        match req.send() {
            Ok(resp) if resp.status() == StatusCode::NOT_MODIFIED => {
                record_breaker_success(&sr);
                meta.last_synced_at = Some(Utc::now().to_rfc3339());
                meta.manifest_url = Some(manifest_url.to_string());
                save_cached_meta(&http_cache_dir, &meta);
                append_core_log(&sr, "INFO", "sync_304", manifest_url);
                not_modified = true;
                cached.ok_or("304 without a valid cached manifest")?
            }
            Ok(resp) if resp.status().is_success() => {
                let new_etag = resp
                    .headers()
                    .get(ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                let new_lm = resp
                    .headers()
                    .get(LAST_MODIFIED)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                let body_text = resp
                    .text()
                    .map_err(|e| format!("read manifest body failed: {e}"))?;
                let parsed: RemoteIndexManifest = serde_json::from_str(&body_text)
                    .map_err(|e| format!("invalid remote index-manifest.json: {e}"))?;
                atomic_write(&http_cache_dir.join("manifest.json"), &body_text)?;
                meta.etag = new_etag.clone();
                meta.last_modified = new_lm;
                meta.last_synced_at = Some(Utc::now().to_rfc3339());
                meta.manifest_url = Some(manifest_url.to_string());
                save_cached_meta(&http_cache_dir, &meta);

                let mut core_meta = load_core_meta(&sr);
                core_meta.last_manifest_etag = new_etag;
                core_meta.last_catalog_revision = Some(parsed.catalog_revision.clone());
                core_meta.updated_at = Utc::now().to_rfc3339();
                let _ = save_core_meta(&sr, &core_meta);

                record_breaker_success(&sr);
                parsed
            }
            Ok(resp) => {
                let reason = format!("HTTP {}", resp.status());
                let br = record_breaker_failure(&sr, &reason);
                return Ok(SyncOutcome {
                    profile: profile.to_string(),
                    not_modified_304: false,
                    skipped_within_ttl: false,
                    offline_fallback: true,
                    stale_age_seconds: age,
                    warning: Some(format!(
                        "Remote manifest returned {reason}; fell back to local read-only cache (breaker: {}).",
                        br.state
                    )),
                    catalog_revision: None,
                    shards_fetched: Vec::new(),
                    shards_reused: Vec::new(),
                    same_origin_rejected: Vec::new(),
                    skipped_invalid_entries: 0,
                    paused_for_reverify: Vec::new(),
                    lockfile: lock,
                });
            }
            Err(err) => {
                let reason = err.to_string();
                let br = record_breaker_failure(&sr, &reason);
                return Ok(SyncOutcome {
                    profile: profile.to_string(),
                    not_modified_304: false,
                    skipped_within_ttl: false,
                    offline_fallback: true,
                    stale_age_seconds: age,
                    warning: Some(format!(
                        "Network unreachable ({reason}); fell back to local read-only cache (breaker: {}).",
                        br.state
                    )),
                    catalog_revision: None,
                    shards_fetched: Vec::new(),
                    shards_reused: Vec::new(),
                    same_origin_rejected: Vec::new(),
                    skipped_invalid_entries: 0,
                    paused_for_reverify: Vec::new(),
                    lockfile: lock,
                });
            }
        }
    };

    let needed_shards: HashSet<String> = lock
        .entries
        .values()
        .filter(|e| e.source_mode == "registry_ref")
        .filter_map(|e| e.shard_id.clone())
        .collect();

    let all_shards = lock.entries.values().any(|e|
        e.source_mode == "registry_ref" && e.shard_id.is_none());
    let base = reqwest::Url::parse(manifest_url).map_err(|e| e.to_string())?;
    let mut shards_fetched = Vec::new();
    let mut shards_reused = Vec::new();
    let mut same_origin_rejected = Vec::new();
    let mut skipped_invalid_entries = 0usize;
    let mut remote_plugins: BTreeMap<(String, String), RemoteShardPlugin> = BTreeMap::new();

    for shard in &manifest.shards {
        if !all_shards && !needed_shards.is_empty() && !needed_shards.contains(&shard.id) {
            continue;
        }
        if shard.id.is_empty() || !shard.id.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            || shard.sha256.len() != 64 || !shard.sha256.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(format!("Invalid shard id or digest: {}", shard.id));
        }
        // Older publishers emitted paths relative to the CDN root.
        let url = if shard.url.starts_with("v1/index/shards/") {
            base.join(&format!("/{}", shard.url))
        } else {
            base.join(&shard.url)
        }.map_err(|e| format!("Invalid shard URL: {e}"))?;
        if !is_same_origin(manifest_url, url.as_str()) {
            same_origin_rejected.push(shard.id.clone());
            continue;
        }

        let local_shard_path = shards_dir.join(format!("{}.json", shard.id));
        let cached_matches = local_shard_path
            .exists()
            .then(|| fs::read_to_string(&local_shard_path).ok())
            .flatten()
            .filter(|body| {
                sha256_hex(body.trim_end_matches('\n')) == shard.sha256
                    || sha256_hex(body) == shard.sha256
            });

        let shard_body = if let Some(body) = cached_matches {
            shards_reused.push(shard.id.clone());
            body
        } else {
            let resp = client
                .get(url)
                .send()
                .map_err(|e| format!("download shard {} failed: {e}", shard.id))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "download shard {} returned HTTP {}",
                    shard.id,
                    resp.status()
                ));
            }
            let body = resp
                .text()
                .map_err(|e| format!("read shard {} failed: {e}", shard.id))?;
            // Write to cache/http/<id>.part first, verify SHA-256, then atomically commit to registry/shards/
            let part_path = http_cache_dir.join(format!("{}.part", shard.id));
            atomic_write(&part_path, &body)?;
            let actual_hash = sha256_hex(body.trim_end_matches('\n'));
            if !shard.sha256.is_empty()
                && actual_hash != shard.sha256
                && sha256_hex(&body) != shard.sha256
            {
                let _ = fs::remove_file(&part_path);
                let msg = format!(
                    "SHA-256 mismatch on shard '{}': expected {}, got {}",
                    shard.id, shard.sha256, actual_hash
                );
                append_core_log(&sr, "ERROR", "shard_hash_mismatch", &msg);
                return Err(format!("BLOCK: {msg}"));
            }
            atomic_write(&local_shard_path, &body)?;
            let _ = fs::remove_file(&part_path);
            shards_fetched.push(shard.id.clone());
            body
        };

        if let Ok(raw_items) = serde_json::from_str::<Vec<Value>>(&shard_body) {
            for raw in raw_items {
                match serde_json::from_value::<RemoteShardPlugin>(raw) {
                    Ok(item) => {
                        remote_plugins.insert((item.slug.clone(), item.repo_url.clone()), item);
                    }
                    Err(_) => {
                        skipped_invalid_entries += 1;
                    }
                }
            }
        }
    }

    let now = Utc::now().to_rfc3339();
    let mut paused_for_reverify = Vec::new();
    for (slug, entry) in &mut lock.entries {
        if entry.source_mode == "local_unmanaged" {
            continue;
        }
        if let Some(remote) = remote_plugins.get(&(slug.clone(), entry.repo_url.clone())) {
            let remote_digest = normalize_digest(&remote.version_digest);
            let escalated =
                risk_rank(&remote.security_status) > risk_rank(&entry.security_status_at_pin);
            entry.remote_latest_digest = Some(remote_digest);
            entry.remote_security_status = Some(remote.security_status.clone());
            entry.needs_reverify = remote.needs_reverify || escalated;
            entry.updated_at = now.clone();

            if remote.security_status == "BLOCK" || entry.needs_reverify {
                entry.enabled = false;
                paused_for_reverify.push(slug.clone());
            }
        }
    }

    save_lockfile_atomic(&dir, &lock)?;
    append_core_log(
        &sr,
        "INFO",
        "sync_ok",
        &format!(
            "rev={} fetched={} reused={} paused={}",
            manifest.catalog_revision,
            shards_fetched.len(),
            shards_reused.len(),
            paused_for_reverify.len()
        ),
    );

    Ok(SyncOutcome {
        profile: profile.to_string(),
        not_modified_304: not_modified,
        skipped_within_ttl: within_ttl,
        offline_fallback: false,
        stale_age_seconds: if within_ttl { age } else { Some(0) },
        warning: None,
        catalog_revision: Some(manifest.catalog_revision),
        shards_fetched,
        shards_reused,
        same_origin_rejected,
        skipped_invalid_entries,
        paused_for_reverify,
        lockfile: lock,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_origin_blocks_cross_host_and_downgrade() {
        assert!(is_same_origin(
            "https://cdn.example.invalid/v1/index-manifest.json",
            "https://cdn.example.invalid/v1/shards/cli.1234.json"
        ));
        assert!(!is_same_origin(
            "https://cdn.example.invalid/v1/index-manifest.json",
            "https://evil.example.invalid/v1/shards/cli.1234.json"
        ));
        assert!(!is_same_origin(
            "https://cdn.example.invalid/v1/index-manifest.json",
            "http://cdn.example.invalid/v1/shards/cli.1234.json"
        ));
    }

    #[test]
    fn prune_orphan_cache_removes_only_unreferenced_shards() {
        let base = std::env::temp_dir().join(format!("lyrito_prune_test_{}", uuid::Uuid::new_v4()));
        let shards = base.join("registry").join("shards");
        let http_cache = base.join("cache").join("http");
        fs::create_dir_all(&shards).unwrap();
        fs::create_dir_all(&http_cache).unwrap();
        let manifest = r#"{
            "protocol_version": "1.0",
            "generated_at": "2026-12-22T00:00:00Z",
            "catalog_revision": "2026.12.22.1",
            "shards": [
                { "id": "cli", "url": "https://cdn.example.invalid/cli.json", "sha256": "abc" }
            ]
        }"#;
        atomic_write(&http_cache.join("manifest.json"), manifest).unwrap();
        atomic_write(&shards.join("cli.json"), "[]").unwrap();
        atomic_write(&shards.join("old_unused.json"), "[{\"slug\":\"x\"}]").unwrap();

        let res = prune_orphan_cache_in(&shards, &http_cache).unwrap();
        assert_eq!(res.removed_shards, vec!["old_unused".to_string()]);
        assert_eq!(res.remaining_shards, 1);
        assert!(shards.join("cli.json").exists());
        assert!(!shards.join("old_unused.json").exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn atomic_write_overwrites_existing_file() {
        let file = std::env::temp_dir().join(format!("lyrito_atomic_{}.json", uuid::Uuid::new_v4()));
        atomic_write(&file, "{\"v\":1}").unwrap();
        atomic_write(&file, "{\"v\":2}").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"v\":2}");
        let _ = fs::remove_file(&file);
    }
}
