//! Magpie-inspired StorageRoot Resolver, cross-process locks, atomic persistence,
//! structured JSONL logging, and persistent circuit breaker state machine.
//!
//! Resolution priority (executed before any R2 fetch or log write):
//!   1. Explicit override (`--data-dir <path>` or `LYRITO_DATA_DIR`, fallback `SKILL_MARKET_HOME`)
//!   2. Portable mode (`<exe_dir>/data/` if the directory already exists and is writable)
//!   3. OS default data dir:
//!        - Windows: `%LOCALAPPDATA%\lyrito\`
//!        - macOS / Linux: `~/.local/share/lyrito/`

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub const SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_BREAKER_THRESHOLD: u32 = 3;
pub const DEFAULT_BREAKER_COOLDOWN_SECS: i64 = 300;
const STALE_LOCK_SECS: u64 = 120;

static OVERRIDE_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Set explicit `--data-dir` override once at process startup (CLI or GUI).
pub fn set_override_root(path: PathBuf) {
    let _ = OVERRIDE_ROOT.set(path);
}

fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".write-probe.{}", std::process::id()));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Pure resolver helper (easy to unit test without global OnceLock mutation).
pub fn resolve_storage_root_with(
    explicit: Option<&Path>,
    env_override: Option<&Path>,
    exe_dir: Option<&Path>,
    os_data_dir: Option<&Path>,
) -> (PathBuf, &'static str) {
    if let Some(p) = explicit {
        return (p.to_path_buf(), "explicit_flag");
    }
    if let Some(p) = env_override {
        return (p.to_path_buf(), "env_override");
    }
    if let Some(base) = exe_dir {
        let portable = base.join("data");
        if is_dir_writable(&portable) {
            return (portable, "portable");
        }
    }
    let root = os_data_dir
        .map(|d| d.join("lyrito"))
        .unwrap_or_else(|| PathBuf::from(".lyrito"));
    let legacy = os_data_dir
        .map(|d| d.join("dsh-skill-market"))
        .unwrap_or_else(|| PathBuf::from(".dsh-skill-market"));
    if !root.exists() && legacy.is_dir() {
        return (legacy, "os_default");
    }
    (root, "os_default")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageInfo {
    pub root: String,
    pub mode: String,
    pub portable: bool,
    pub schema_version: u32,
}

#[derive(Debug, Clone)]
pub struct StorageRoot {
    pub root: PathBuf,
    pub mode: &'static str,
}

impl StorageRoot {
    pub fn resolve() -> Self {
        let explicit = OVERRIDE_ROOT.get().map(PathBuf::as_path);
        let env_path = std::env::var("LYRITO_DATA_DIR")
            .or_else(|_| std::env::var("DSH_MARKET_DATA_DIR"))
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                std::env::var("SKILL_MARKET_HOME")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .map(PathBuf::from);
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let os_data = dirs::data_local_dir().or_else(|| dirs::home_dir().map(|h| h.join(".local/share")));

        let (root, mode) = resolve_storage_root_with(
            explicit,
            env_path.as_deref(),
            exe_dir.as_deref(),
            os_data.as_deref(),
        );
        Self { root, mode }
    }

    pub fn info(&self) -> StorageInfo {
        StorageInfo {
            root: self.root.to_string_lossy().to_string(),
            mode: self.mode.to_string(),
            portable: self.mode == "portable",
            schema_version: SCHEMA_VERSION,
        }
    }

    pub fn ensure_layout(&self) -> Result<(), String> {
        let dirs = [
            self.config_dir(),
            self.profiles_dir(),
            self.shards_dir(),
            self.installed_dir(),
            self.runtimes_dir(),
            self.http_cache_dir(),
            self.previews_cache_dir(),
            self.locks_dir(),
            self.logs_dir(),
        ];
        for d in dirs {
            fs::create_dir_all(&d)
                .map_err(|e| format!("storage dir not writable ({}): {e}", d.display()))?;
        }
        Ok(())
    }

    pub fn core_meta_path(&self) -> PathBuf {
        self.root.join("core.meta.json")
    }

    pub fn config_dir(&self) -> PathBuf {
        self.root.join("config")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.config_dir().join("settings.json")
    }

    pub fn sources_path(&self) -> PathBuf {
        self.config_dir().join("sources.json")
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    pub fn registry_dir(&self) -> PathBuf {
        self.root.join("registry")
    }

    pub fn shards_dir(&self) -> PathBuf {
        self.registry_dir().join("shards")
    }

    pub fn index_sqlite_path(&self) -> PathBuf {
        self.registry_dir().join("index.sqlite")
    }

    pub fn installed_dir(&self) -> PathBuf {
        self.registry_dir().join("installed")
    }

    pub fn runtimes_dir(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn http_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("http")
    }

    pub fn previews_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("previews")
    }

    pub fn locks_dir(&self) -> PathBuf {
        self.root.join("locks")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn core_log_path(&self) -> PathBuf {
        self.logs_dir().join("core.jsonl")
    }

    pub fn circuit_breaker_path(&self) -> PathBuf {
        self.logs_dir().join("circuit-breaker.json")
    }
}

/// Atomic persistence: write `<file>.tmp.<pid>` -> `sync_all()` -> `rename`.
/// Handles Windows transient overwrite collisions safely.
pub fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("storage dir not writable ({}): {e}", parent.display()))?;
    }
    let tmp_name = format!(
        "{}.tmp.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    );
    let tmp = path.with_file_name(tmp_name);
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("create temp file failed: {e}"))?;
        f.write_all(content.as_bytes())
            .map_err(|e| format!("write temp file failed: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("fsync temp file failed: {e}"))?;
    }

    if fs::rename(&tmp, path).is_err() {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("commit atomic file failed ({}): {e}", path.display())
        })?;
    }
    Ok(())
}

/// Cross-process advisory lock file under `<STORAGE_ROOT>/locks/<name>.lock`
/// recording PID and timestamp for diagnostics and stale-lock recovery.
pub struct NamedFileLock {
    lock_path: PathBuf,
}

impl NamedFileLock {
    pub fn acquire(locks_dir: &Path, lock_name: &str) -> Result<Self, String> {
        fs::create_dir_all(locks_dir)
            .map_err(|e| format!("storage dir not writable ({}): {e}", locks_dir.display()))?;
        let lock_path = locks_dir.join(format!("{lock_name}.lock"));
        for _ in 0..20 {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut f) => {
                    let meta = json!({
                        "pid": std::process::id(),
                        "lock": lock_name,
                        "acquired_at": Utc::now().to_rfc3339(),
                    });
                    let _ = writeln!(f, "{meta}");
                    return Ok(Self { lock_path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if let Ok(meta) = fs::metadata(&lock_path) {
                        if let Ok(modified) = meta.modified() {
                            if modified.elapsed().unwrap_or_default()
                                > Duration::from_secs(STALE_LOCK_SECS)
                            {
                                let _ = fs::remove_file(&lock_path);
                                continue;
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    return Err(format!(
                        "storage dir not writable (lock '{lock_name}'): {e}"
                    ))
                }
            }
        }
        let holder = fs::read_to_string(&lock_path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("pid").and_then(|p| p.as_u64()))
            .map(|pid| format!("pid={pid}"))
            .unwrap_or_else(|| "unknown pid".to_string());
        Err(format!(
            "lock busy: '{lock_name}' is held by another process ({holder})."
        ))
    }
}

impl Drop for NamedFileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.lock_path);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreMeta {
    pub schema_version: u32,
    pub last_manifest_etag: Option<String>,
    pub last_catalog_revision: Option<String>,
    pub updated_at: String,
}

impl Default for CoreMeta {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            last_manifest_etag: None,
            last_catalog_revision: None,
            updated_at: Utc::now().to_rfc3339(),
        }
    }
}

pub fn load_core_meta(sr: &StorageRoot) -> CoreMeta {
    fs::read_to_string(sr.core_meta_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_core_meta(sr: &StorageRoot, meta: &CoreMeta) -> Result<(), String> {
    let body = serde_json::to_string_pretty(meta)
        .map_err(|e| format!("serialize core.meta.json failed: {e}"))?;
    atomic_write(&sr.core_meta_path(), &format!("{body}\n"))
}

/// Append a single redacted JSONL event to `<STORAGE_ROOT>/logs/core.jsonl`.
pub fn append_core_log(sr: &StorageRoot, level: &str, event: &str, detail: &str) {
    let _ = fs::create_dir_all(sr.logs_dir());
    let line = json!({
        "ts": Utc::now().to_rfc3339(),
        "level": level,
        "event": event,
        "pid": std::process::id(),
        "detail": detail.chars().take(400).collect::<String>(),
    });
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(sr.core_log_path())
    {
        let _ = writeln!(f, "{line}");
    }
}

/// Persistent circuit breaker stored in `<STORAGE_ROOT>/logs/circuit-breaker.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircuitBreakerState {
    /// "CLOSED" | "OPEN" | "HALF_OPEN"
    pub state: String,
    pub consecutive_failures: u32,
    pub cooldown_until: Option<String>,
    pub last_reason: Option<String>,
    pub updated_at: String,
}

impl Default for CircuitBreakerState {
    fn default() -> Self {
        Self {
            state: "CLOSED".to_string(),
            consecutive_failures: 0,
            cooldown_until: None,
            last_reason: None,
            updated_at: Utc::now().to_rfc3339(),
        }
    }
}

pub fn load_breaker(sr: &StorageRoot) -> CircuitBreakerState {
    fs::read_to_string(sr.circuit_breaker_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_breaker(sr: &StorageRoot, state: &CircuitBreakerState) -> Result<(), String> {
    let body = serde_json::to_string_pretty(state)
        .map_err(|e| format!("serialize circuit-breaker.json failed: {e}"))?;
    atomic_write(&sr.circuit_breaker_path(), &format!("{body}\n"))
}

/// Check whether upstream sync is allowed right now.
/// Returns `Err("[breaker_open] ...")` if still within cooldown window (maps to exit code 30).
pub fn check_breaker(sr: &StorageRoot) -> Result<CircuitBreakerState, String> {
    let mut br = load_breaker(sr);
    if br.state == "OPEN" {
        if let Some(ref until_raw) = br.cooldown_until {
            if let Ok(until) = DateTime::parse_from_rfc3339(until_raw) {
                let now = Utc::now();
                let until_utc = until.with_timezone(&Utc);
                if now < until_utc {
                    let remaining = (until_utc - now).num_seconds().max(1);
                    return Err(format!(
                        "[breaker_open] Upstream circuit breaker is OPEN (retry in {remaining}s): {}",
                        br.last_reason.as_deref().unwrap_or("repeated upstream failures")
                    ));
                }
                br.state = "HALF_OPEN".to_string();
                br.updated_at = now.to_rfc3339();
                let _ = save_breaker(sr, &br);
            }
        }
    }
    Ok(br)
}

pub fn record_breaker_success(sr: &StorageRoot) {
    let br = CircuitBreakerState::default();
    let _ = save_breaker(sr, &br);
}

pub fn record_breaker_failure(sr: &StorageRoot, reason: &str) -> CircuitBreakerState {
    let mut br = load_breaker(sr);
    br.consecutive_failures += 1;
    br.last_reason = Some(reason.chars().take(240).collect());
    br.updated_at = Utc::now().to_rfc3339();
    if br.consecutive_failures >= DEFAULT_BREAKER_THRESHOLD {
        br.state = "OPEN".to_string();
        br.cooldown_until = Some(
            (Utc::now() + ChronoDuration::seconds(DEFAULT_BREAKER_COOLDOWN_SECS)).to_rfc3339(),
        );
    }
    let _ = save_breaker(sr, &br);
    append_core_log(sr, "WARN", "breaker_failure", reason);
    br
}

pub fn reset_breaker(sr: &StorageRoot) -> Result<CircuitBreakerState, String> {
    let br = CircuitBreakerState::default();
    save_breaker(sr, &br)?;
    append_core_log(sr, "INFO", "breaker_reset", "manual reset");
    Ok(br)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolver_prefers_explicit_then_env_then_portable_then_os() {
        let tmp = std::env::temp_dir().join(format!("lyrito_res_{}", uuid::Uuid::new_v4()));
        let exe_dir = tmp.join("bin");
        let portable = exe_dir.join("data");
        fs::create_dir_all(&portable).unwrap();
        let explicit = tmp.join("explicit");
        let env_dir = tmp.join("env");
        let os_dir = tmp.join("os");

        let (p1, m1) = resolve_storage_root_with(
            Some(&explicit),
            Some(&env_dir),
            Some(&exe_dir),
            Some(&os_dir),
        );
        assert_eq!(p1, explicit);
        assert_eq!(m1, "explicit_flag");

        let (p2, m2) = resolve_storage_root_with(None, Some(&env_dir), Some(&exe_dir), Some(&os_dir));
        assert_eq!(p2, env_dir);
        assert_eq!(m2, "env_override");

        let (p3, m3) = resolve_storage_root_with(None, None, Some(&exe_dir), Some(&os_dir));
        assert_eq!(p3, portable);
        assert_eq!(m3, "portable");

        let (p4, m4) = resolve_storage_root_with(None, None, Some(&tmp.join("no_data")), Some(&os_dir));
        assert_eq!(p4, os_dir.join("lyrito"));
        assert_eq!(m4, "os_default");
        let legacy = os_dir.join("dsh-skill-market");
        fs::create_dir_all(&legacy).unwrap();
        assert_eq!(resolve_storage_root_with(None, None, None, Some(&os_dir)).0, legacy);
        fs::create_dir_all(&p4).unwrap();
        assert_eq!(resolve_storage_root_with(None, None, None, Some(&os_dir)).0, p4);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn circuit_breaker_opens_after_threshold_and_resets() {
        let tmp = std::env::temp_dir().join(format!("lyrito_br_{}", uuid::Uuid::new_v4()));
        let sr = StorageRoot {
            root: tmp.clone(),
            mode: "explicit_flag",
        };
        sr.ensure_layout().unwrap();

        record_breaker_failure(&sr, "timeout 1");
        record_breaker_failure(&sr, "timeout 2");
        assert!(check_breaker(&sr).is_ok());

        let opened = record_breaker_failure(&sr, "rate limit 429");
        assert_eq!(opened.state, "OPEN");
        let err = check_breaker(&sr).unwrap_err();
        assert!(err.contains("[breaker_open]"));

        let reset = reset_breaker(&sr).unwrap();
        assert_eq!(reset.state, "CLOSED");
        assert_eq!(reset.consecutive_failures, 0);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn named_lock_blocks_second_holder_and_reports_pid() {
        let tmp = std::env::temp_dir().join(format!("lyrito_lk_{}", uuid::Uuid::new_v4()));
        let _first = NamedFileLock::acquire(&tmp, "sync").unwrap();
        let err = NamedFileLock::acquire(&tmp, "sync").err().unwrap();
        assert!(err.contains("lock busy"));
        assert!(err.contains(&std::process::id().to_string()));
        drop(_first);
        assert!(NamedFileLock::acquire(&tmp, "sync").is_ok());
        let _ = fs::remove_dir_all(&tmp);
    }
}
