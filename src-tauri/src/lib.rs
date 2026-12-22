mod inventory;
pub mod safety;
pub mod mcp;
pub mod agents;
pub mod db;
pub mod feedback;
pub mod rotator;
pub mod sample_data;
pub mod scanner;
pub mod storage;
mod github;
pub mod sync;

use rusqlite::Connection;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{Manager, State};

use crate::agents::{
    detect_local_agents, install_package_for_agent, uninstall_package_for_agent, InstallResult,
    LocalAgentsResponse, UninstallResult,
};
use crate::feedback::{record_feedback, FeedbackRecord, FeedbackRequest};
use crate::rotator::{get_featured_today, rotate_daily_featured, FeaturedResponse, PluginCard};
use crate::sample_data::{query_plugins, resolve_package, seed_bundled_tools};
use crate::storage::{
    load_breaker, reset_breaker, CircuitBreakerState, StorageInfo, StorageRoot,
};
use crate::sync::{
    get_cache_status, load_config, load_lockfile, pin_installed_entry,
    prune_orphan_cache, remove_lock_entry, save_config, scan_unmanaged_local_skills, switch_preset,
    sync_profile_catalog, toggle_entry_enabled, upgrade_lock_entry, CachePruneResult,
    CacheStatus, MarketConfig, SkillLockfile, SyncOutcome,
};

struct AppState {
    conn: Mutex<Connection>,
}

#[derive(Debug, Serialize)]
struct SearchResponse {
    items: Vec<PluginCard>,
    count: usize,
}

#[tauri::command]
fn cmd_get_storage_info() -> StorageInfo {
    StorageRoot::resolve().info()
}

#[tauri::command]
fn cmd_get_circuit_breaker() -> CircuitBreakerState {
    load_breaker(&StorageRoot::resolve())
}

#[tauri::command]
fn cmd_reset_circuit_breaker() -> Result<CircuitBreakerState, String> {
    reset_breaker(&StorageRoot::resolve())
}

#[tauri::command]
fn cmd_get_featured_today(state: State<'_, AppState>) -> Result<FeaturedResponse, String> {
    let conn = state.conn.lock().map_err(|_| "db lock poisoned".to_string())?;
    get_featured_today(&conn)
}

#[tauri::command]
fn cmd_rotate_featured(state: State<'_, AppState>) -> Result<FeaturedResponse, String> {
    let conn = state.conn.lock().map_err(|_| "db lock poisoned".to_string())?;
    rotate_daily_featured(&conn)
}

#[tauri::command]
fn cmd_search_plugins(
    state: State<'_, AppState>,
    q: Option<String>,
    category: Option<String>,
    format: Option<String>,
    security: Option<String>,
) -> Result<SearchResponse, String> {
    let conn = state.conn.lock().map_err(|_| "db lock poisoned".to_string())?;
    let items = query_plugins(
        &conn,
        q.as_deref().unwrap_or(""),
        category.as_deref().unwrap_or(""),
        format.as_deref().unwrap_or(""),
        security.as_deref().unwrap_or(""),
    )?;
    let count = items.len();
    Ok(SearchResponse { items, count })
}

#[tauri::command]
fn cmd_submit_feedback(
    state: State<'_, AppState>,
    req: FeedbackRequest,
) -> Result<FeedbackRecord, String> {
    let conn = state.conn.lock().map_err(|_| "db lock poisoned".to_string())?;
    record_feedback(&conn, &req)
}

#[tauri::command]
async fn cmd_open_support(url: String) -> Result<(), String> {
    match url.as_str() {
        "https://github.com/SerialNumber9/Lyrito-Registry/issues/new?template=tool.yml"
        | "https://github.com/SerialNumber9/Lyrito-Registry/security/advisories/new"
        | "https://serialnumber9.github.io/Lyrito-Registry/"
        | "https://github.com/SerialNumber9/Lyrito/issues/new/choose"
        | "https://github.com/SerialNumber9/Lyrito/security/advisories/new" => {}
        _ => return Err("Unknown support page".into()),
    }
    tauri::async_runtime::spawn_blocking(move || webbrowser::open(&url))
        .await
        .map_err(|err| err.to_string())?
        .map_err(|err| err.to_string())
}

// Only predefined chat homepages. Never accept arbitrary URLs or draft content.
#[tauri::command]
async fn cmd_open_chat(provider: String) -> Result<(), String> {
    let url = match provider.as_str() {
        "doubao" => "https://www.doubao.com/chat/",
        "deepseek" => "https://chat.deepseek.com/",
        "yuanbao" => "https://yuanbao.tencent.com/",
        _ => return Err("Unknown chat provider".into()),
    };
    tauri::async_runtime::spawn_blocking(move || webbrowser::open(url))
        .await
        .map_err(|err| err.to_string())?
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn cmd_detect_local_agents(only_detected: Option<bool>) -> LocalAgentsResponse {
    detect_local_agents(only_detected.unwrap_or(false))
}

#[tauri::command]
fn cmd_install_plugin_for_agent(
    state: State<'_, AppState>,
    slug: String,
    agent_id: String,
    digest: Option<String>,
    scope: Option<String>,
    profile: Option<String>,
    dsh_profile: Option<String>,
    guarded: Option<bool>,
) -> Result<InstallResult, String> {
    let pkg = {
        let conn = state.conn.lock().map_err(|_| "db lock poisoned".to_string())?;
        resolve_package(&conn, &slug, digest.as_deref())?
    };
    let result = install_package_for_agent(
        &pkg,
        &agent_id,
        scope.as_deref().unwrap_or("user"),
        dsh_profile.as_deref().unwrap_or("web"),
        guarded.unwrap_or(false),
    )?;

    let target_profile = profile.as_deref().unwrap_or("default");
    pin_installed_entry(
        target_profile,
        &pkg.slug,
        &pkg.repo_url,
        &pkg.format_type,
        None,
        &pkg.version_digest,
        &pkg.security_status,
        &result,
    )
    .map_err(|e| {
        format!(
            "Package installed to {}, but failed to update profile lockfile '{target_profile}': {e}",
            result.installed_dir
        )
    })?;

    Ok(result)
}

#[tauri::command]
fn cmd_uninstall_plugin(
    slug: String,
    agent_id: String,
    scope: Option<String>,
    profile: Option<String>,
    dsh_profile: Option<String>,
    format_type: Option<String>,
) -> Result<UninstallResult, String> {
    let target_profile = profile.as_deref().unwrap_or("default");
    let lock = load_lockfile(target_profile)?;
    let entry = lock.entries.get(&slug).ok_or("INSTALL_TARGET_CHANGED")?;
    if entry.source_mode != "registry_ref" || format_type.as_ref().is_some_and(|f| f != &entry.format_type) {
        return Err("INSTALL_TARGET_CHANGED".into());
    }
    let res = uninstall_package_for_agent(
        &slug,
        &agent_id,
        scope.as_deref().unwrap_or("user"),
        dsh_profile.as_deref().unwrap_or("web"),
        &entry.format_type,
        entry.install_target.as_ref(),
    )?;

    remove_lock_entry(target_profile, &slug)?;
    Ok(res)
}

#[tauri::command]
fn cmd_get_config() -> MarketConfig {
    load_config()
}

#[tauri::command]
fn cmd_save_config(cfg: MarketConfig) -> Result<MarketConfig, String> {
    save_config(&cfg)
}

#[tauri::command]
fn cmd_list_profiles() -> std::collections::BTreeMap<String, String> {
    sync::profile_names(&StorageRoot::resolve())
}

#[tauri::command]
fn cmd_manage_profile(action: String, id: String, name: String) -> Result<String, String> {
    sync::manage_profile(&StorageRoot::resolve(), &action, &id, &name)
}

#[tauri::command]
fn cmd_get_profile_lock(profile: Option<String>) -> Result<SkillLockfile, String> {
    load_lockfile(profile.as_deref().unwrap_or("default"))
}

#[tauri::command]
fn cmd_sync_profile_catalog(
    profile: Option<String>,
    manifest_url: String,
    force_refresh: Option<bool>,
) -> Result<SyncOutcome, String> {
    sync_profile_catalog(
        profile.as_deref().unwrap_or("default"),
        &manifest_url,
        force_refresh.unwrap_or(false),
    )
}

#[tauri::command]
fn cmd_upgrade_lock_entry(
    profile: Option<String>,
    slug: String,
    accept_diff: bool,
) -> Result<SkillLockfile, String> {
    upgrade_lock_entry(profile.as_deref().unwrap_or("default"), &slug, accept_diff)
}

#[tauri::command]
fn cmd_toggle_lock_entry(
    profile: Option<String>,
    slug: String,
    enabled: bool,
) -> Result<SkillLockfile, String> {
    toggle_entry_enabled(profile.as_deref().unwrap_or("default"), &slug, enabled)
}

#[tauri::command]
fn cmd_switch_preset(
    profile: Option<String>,
    preset_name: String,
) -> Result<SkillLockfile, String> {
    switch_preset(profile.as_deref().unwrap_or("default"), &preset_name)
}

#[tauri::command]
fn cmd_scan_unmanaged_local(profile: Option<String>) -> Result<SkillLockfile, String> {
    scan_unmanaged_local_skills(profile.as_deref().unwrap_or("default"))
}

#[tauri::command]
fn cmd_get_cache_status() -> CacheStatus {
    get_cache_status()
}

#[tauri::command]
fn cmd_prune_cache() -> Result<CachePruneResult, String> {
    prune_orphan_cache()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let sr = StorageRoot::resolve();
            sr.ensure_layout()?;
            // Shared derived search index: <STORAGE_ROOT>/registry/index.sqlite
            let db_path = sr.index_sqlite_path();
            let conn = db::init_db(&db_path)?;
            if seed_bundled_tools(&conn)? {
                let _ = rotate_daily_featured(&conn);
            }
            std::thread::spawn(move || {
                if let Ok(db) = db::init_db(&db_path) {
                    if let Err(e) = crate::sample_data::refresh_catalog(&db) {
                        eprintln!("Catalog refresh failed: {e}");
                    }
                }
            });
            app.manage(AppState {
                conn: Mutex::new(conn),
            });
            let config = &app.config().app.windows[0];
            let window = tauri::WebviewWindowBuilder::from_config(app, config)?;
            // Keep existing WebView2 favorites and preferences after the bundle ID change.
            #[cfg(windows)]
            let window = match dirs::data_local_dir().map(|dir| dir.join("io.skillstore.registry")) {
                Some(old) if old.join("EBWebView").is_dir()
                    && !app.path().app_local_data_dir()?.join("EBWebView").exists() =>
                {
                    window.data_directory(old)
                }
                _ => window,
            };
            window.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            github::github_begin,
            github::github_poll,
            github::github_star,
            github::github_open,
            github::github_logout,
            github::github_review,
            github::github_ratings,
            cmd_get_storage_info,
            cmd_get_circuit_breaker,
            cmd_reset_circuit_breaker,
            cmd_get_featured_today,
            cmd_rotate_featured,
            cmd_search_plugins,
            cmd_submit_feedback,
            inventory::cmd_inventory,
            inventory::cmd_health,
            safety::cmd_security,
            inventory::cmd_reveal_item,
            cmd_detect_local_agents,
            cmd_open_chat,
            cmd_open_support,
            mcp::mcp_status,
            cmd_install_plugin_for_agent,
            sync::cmd_forget_local,
            cmd_uninstall_plugin,
            cmd_get_config,
            cmd_save_config,
            cmd_list_profiles,
            cmd_manage_profile,
            cmd_get_profile_lock,
            cmd_sync_profile_catalog,
            cmd_upgrade_lock_entry,
            cmd_toggle_lock_entry,
            cmd_switch_preset,
            cmd_scan_unmanaged_local,
            cmd_get_cache_status,
            cmd_prune_cache,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lyrito Tauri application");
}
