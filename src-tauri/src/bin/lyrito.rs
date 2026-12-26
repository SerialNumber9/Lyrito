//! Headless Agent CLI (lyrito.exe) sharing lyrito_lib with lyrito-ui.exe.
//!
//! Exit codes:
//!   0  - Success (including cached incremental sync)
//!   2  - Invalid arguments / profile validation error (does not trip breaker)
//!   10 - BLOCK / shard checksum mismatch / security circuit breaker triggered
//!   11 - WARN or needs_reverify requires human confirmation (never silently bypassed)
//!   20 - Profile/sync lock conflict or storage directory not writable (names PID/lock)
//!   30 - Upstream rate-limit/timeout circuit breaker is OPEN (fast-fail until cooldown)

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::ExitCode;

use lyrito_lib::agents::{
    detect_local_agents, install_package_for_agent, uninstall_package_for_agent,
};
use lyrito_lib::db::init_db;
use lyrito_lib::feedback::{record_feedback, FeedbackRequest};
use lyrito_lib::rotator::rotate_daily_featured;
use lyrito_lib::sample_data::{query_plugins, resolve_package, seed_bundled_tools};
use lyrito_lib::storage::{load_breaker, reset_breaker, set_override_root, StorageRoot};
use lyrito_lib::sync::{
    get_cache_status, list_profiles, load_config, load_lockfile, pin_installed_entry,
    prune_orphan_cache, remove_lock_entry, save_config, scan_unmanaged_local_skills, switch_preset,
    sync_profile_catalog, toggle_entry_enabled, upgrade_lock_entry, MarketConfig,
};

const EXIT_OK: u8 = 0;
const EXIT_BAD_ARGS: u8 = 2;
const EXIT_BLOCKED: u8 = 10;
const EXIT_NEEDS_HUMAN: u8 = 11;
const EXIT_LOCK_BUSY: u8 = 20;
const EXIT_BREAKER_OPEN: u8 = 30;

fn classify_error_code(err: &str) -> u8 {
    if err.contains("[breaker_open]") {
        EXIT_BREAKER_OPEN
    } else if err.contains("lock busy") || err.contains("not writable") {
        EXIT_LOCK_BUSY
    } else if err.contains("BLOCK") || err.contains("SHA-256 mismatch") {
        EXIT_BLOCKED
    } else if err.contains("needs_reverify") || err.contains("WARN") {
        EXIT_NEEDS_HUMAN
    } else {
        EXIT_BAD_ARGS
    }
}

fn emit(json_mode: bool, code: u8, payload: Value) -> ExitCode {
    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
        );
    } else if let Some(err) = payload.get("error").and_then(|v| v.as_str()) {
        eprintln!("[exit={code}] {err}");
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
        );
    }
    ExitCode::from(code)
}

fn get_flag_val(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn positional_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let value_flags = [
        "--data-dir",
        "--profile",
        "--default-profile",
        "--language",
        "--agent",
        "--preset",
        "--scope",
        "--dsh-profile",
        "--digest",
        "--category",
        "--format",
        "--security",
        "--runtime",
        "--outcome",
        "--reason",
        "--tier",
        "--manifest-url",
        "--db",
    ];
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if value_flags.contains(&arg.as_str()) {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--") {
            continue;
        }
        out.push(arg.clone());
    }
    out
}

fn open_shared_db(args: &[String]) -> Result<rusqlite::Connection, String> {
    let sr = StorageRoot::resolve();
    sr.ensure_layout()?;
    let db_path = get_flag_val(args, "--db")
        .map(PathBuf::from)
        .unwrap_or_else(|| sr.index_sqlite_path());
    let conn = init_db(&db_path)?;
    if seed_bundled_tools(&conn)? {
        let _ = rotate_daily_featured(&conn);
    }
    if let Err(error) = lyrito_lib::sample_data::refresh_catalog(&conn) {
        eprintln!("Catalog refresh failed: {error}");
    }
    Ok(conn)
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let json_mode = has_flag(&raw_args, "--json");
    let _non_interactive = has_flag(&raw_args, "--non-interactive");

    // Resolve --data-dir BEFORE any config read, fetch, or log write
    if let Some(data_dir) = get_flag_val(&raw_args, "--data-dir") {
        set_override_root(PathBuf::from(data_dir));
    }

    let cfg = load_config();
    let profile = get_flag_val(&raw_args, "--profile")
        .or_else(|| cfg.default_profile.clone())
        .unwrap_or_else(|| "default".to_string());

    let pos = positional_args(&raw_args);
    let Some(cmd) = pos.first().map(|s| s.as_str()) else {
        return emit(
            json_mode,
            EXIT_BAD_ARGS,
            json!({
                "error": "Usage: lyrito <storage|breaker|search|inspect|install|uninstall|enable|preset|profiles|config|cache|sync|upgrade|scan-local|report|agents> [--data-dir <path>] [--json] [--non-interactive] [--profile <name>]",
                "exit_codes": { "0": "ok", "2": "bad_args", "10": "blocked_or_hash_mismatch", "11": "needs_reverify_or_warn", "20": "lock_busy_or_unwritable", "30": "breaker_open" }
            }),
        );
    };

    match cmd {
        "storage" => {
            let sr = StorageRoot::resolve();
            if let Err(e) = sr.ensure_layout() {
                return emit(json_mode, EXIT_LOCK_BUSY, json!({ "error": e }));
            }
            emit(
                json_mode,
                EXIT_OK,
                serde_json::to_value(sr.info()).unwrap_or(json!({})),
            )
        }
        "breaker" => {
            let sr = StorageRoot::resolve();
            let action = pos.get(1).map(|s| s.as_str()).unwrap_or("status");
            match action {
                "status" => emit(
                    json_mode,
                    EXIT_OK,
                    serde_json::to_value(load_breaker(&sr)).unwrap_or(json!({})),
                ),
                "reset" => match reset_breaker(&sr) {
                    Ok(state) => emit(
                        json_mode,
                        EXIT_OK,
                        serde_json::to_value(state).unwrap_or(json!({})),
                    ),
                    Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
                },
                _ => emit(
                    json_mode,
                    EXIT_BAD_ARGS,
                    json!({ "error": "Usage: lyrito breaker <status|reset> [--json]" }),
                ),
            }
        }
        "agents" => {
            let only_detected = has_flag(&raw_args, "--only-detected");
            let res = detect_local_agents(only_detected);
            emit(json_mode, EXIT_OK, serde_json::to_value(res).unwrap_or(json!({})))
        }
        "profiles" => {
            let profiles = list_profiles();
            emit(json_mode, EXIT_OK, json!({ "profiles": profiles }))
        }
        "config" => {
            let action = pos.get(1).map(|s| s.as_str()).unwrap_or("show");
            match action {
                "show" => emit(json_mode, EXIT_OK, serde_json::to_value(cfg).unwrap_or(json!({}))),
                "set" => {
                    let next = MarketConfig {
                        manifest_url: get_flag_val(&raw_args, "--manifest-url").or(cfg.manifest_url),
                        default_profile: get_flag_val(&raw_args, "--default-profile")
                            .or(cfg.default_profile),
                        language: get_flag_val(&raw_args, "--language").or(cfg.language),
                    };
                    match save_config(&next) {
                        Ok(saved) => emit(
                            json_mode,
                            EXIT_OK,
                            serde_json::to_value(saved).unwrap_or(json!({})),
                        ),
                        Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
                    }
                }
                _ => emit(
                    json_mode,
                    EXIT_BAD_ARGS,
                    json!({ "error": "Usage: lyrito config <show|set> [--manifest-url <url>] [--default-profile <name>] [--language <system|zh-CN|en>]" }),
                ),
            }
        }
        "cache" => {
            let action = pos.get(1).map(|s| s.as_str()).unwrap_or("status");
            match action {
                "status" => emit(
                    json_mode,
                    EXIT_OK,
                    serde_json::to_value(get_cache_status()).unwrap_or(json!({})),
                ),
                "prune" => match prune_orphan_cache() {
                    Ok(res) => emit(json_mode, EXIT_OK, serde_json::to_value(res).unwrap_or(json!({}))),
                    Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
                },
                _ => emit(
                    json_mode,
                    EXIT_BAD_ARGS,
                    json!({ "error": "Usage: lyrito cache <status|prune> [--json]" }),
                ),
            }
        }
        "search" => {
            let conn = match open_shared_db(&raw_args) {
                Ok(c) => c,
                Err(e) => return emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            };
            let q = pos.get(1).map(|s| s.as_str()).unwrap_or("");
            let category = get_flag_val(&raw_args, "--category").unwrap_or_default();
            let format = get_flag_val(&raw_args, "--format").unwrap_or_default();
            let security = get_flag_val(&raw_args, "--security").unwrap_or_else(|| "PASS".to_string());
            match query_plugins(&conn, q, &category, &format, &security) {
                Ok(items) => emit(
                    json_mode,
                    EXIT_OK,
                    json!({ "count": items.len(), "items": items }),
                ),
                Err(e) => emit(json_mode, EXIT_BAD_ARGS, json!({ "error": e })),
            }
        }
        "inspect" => {
            let Some(slug) = pos.get(1) else {
                return emit(json_mode, EXIT_BAD_ARGS, json!({ "error": "inspect requires <slug>" }));
            };
            let conn = match open_shared_db(&raw_args) {
                Ok(c) => c,
                Err(e) => return emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            };
            let digest = get_flag_val(&raw_args, "--digest");
            match resolve_package(&conn, slug, digest.as_deref()) {
                Ok(pkg) => emit(json_mode, EXIT_OK, serde_json::to_value(pkg).unwrap_or(json!({}))),
                Err(e) => emit(json_mode, EXIT_BAD_ARGS, json!({ "error": e })),
            }
        }
        "install" => {
            let Some(slug) = pos.get(1) else {
                return emit(json_mode, EXIT_BAD_ARGS, json!({ "error": "install requires <slug>" }));
            };
            let conn = match open_shared_db(&raw_args) {
                Ok(c) => c,
                Err(e) => return emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            };
            let digest = get_flag_val(&raw_args, "--digest");
            let scope = get_flag_val(&raw_args, "--scope").unwrap_or_else(|| "user".to_string());
            let dsh_profile = get_flag_val(&raw_args, "--dsh-profile").unwrap_or_else(|| "web".to_string());
            let dry_run = has_flag(&raw_args, "--dry-run");
            let preset = get_flag_val(&raw_args, "--preset");

            let pkg = match resolve_package(&conn, slug, digest.as_deref()) {
                Ok(p) => p,
                Err(e) => return emit(json_mode, EXIT_BAD_ARGS, json!({ "error": e })),
            };

            if pkg.security_status == "BLOCK" {
                return emit(
                    json_mode,
                    EXIT_BLOCKED,
                    json!({
                        "error": "Blocked by security scanner (security_status == BLOCK).",
                        "slug": pkg.slug,
                        "version_digest": pkg.version_digest,
                        "security_status": pkg.security_status,
                        "action_required": "abort"
                    }),
                );
            }
            if pkg.security_status != "PASS" || pkg.needs_reverify {
                return emit(
                    json_mode,
                    EXIT_NEEDS_HUMAN,
                    json!({
                        "error": "Installation paused: only reviewed PASS versions can be installed.",
                        "slug": pkg.slug,
                        "version_digest": pkg.version_digest,
                        "security_status": pkg.security_status,
                        "needs_reverify": pkg.needs_reverify,
                        "action_required": "agent_review"
                    }),
                );
            }

            if let Err(error) = lyrito_lib::agents::audit_package(&pkg) {
                return emit(json_mode, EXIT_BLOCKED, json!({ "error": error }));
            }

            let agent_id = match get_flag_val(&raw_args, "--agent") {
                Some(a) => a,
                None => {
                    let detected = detect_local_agents(true);
                    match detected.agents.first() {
                        Some(first) => first.id.clone(),
                        None => {
                            return emit(
                                json_mode,
                                EXIT_BAD_ARGS,
                                json!({ "error": "No local agent detected. Pass --agent <id> explicitly." }),
                            )
                        }
                    }
                }
            };

            if dry_run {
                let target_agent = detect_local_agents(false)
                    .agents
                    .into_iter()
                    .find(|a| a.id == agent_id);
                let is_dsh_mcp = agent_id == "deepseek_harness" && pkg.format_type == "mcp_json";
                let config = target_agent.as_ref().and_then(|a| {
                    if is_dsh_mcp {
                        Some(std::path::Path::new(&a.config_dir).join("profiles").join(&dsh_profile)
                            .join("cordis.patch.yml").display().to_string())
                    } else { a.mcp_config_path.clone() }
                });
                return emit(
                    json_mode,
                    EXIT_OK,
                    json!({
                        "dry_run": true,
                        "profile": profile,
                        "preset": preset,
                        "agent_id": agent_id,
                        "slug": pkg.slug,
                        "format_type": pkg.format_type,
                        "version_digest": pkg.version_digest,
                        "security_status": pkg.security_status,
                        "files_to_write": if is_dsh_mcp {vec!["cordis.patch.yml"]} else {pkg.files.keys().map(String::as_str).collect::<Vec<_>>()},
                        "target_skills_dir": target_agent.as_ref().map(|a| &a.skills_dir),
                        "target_mcp_config": config,
                    }),
                );
            }

            match install_package_for_agent(&pkg, &agent_id, &scope, &dsh_profile, false) {
                Ok(res) => {
                    if let Err(e) = pin_installed_entry(
                        &profile,
                        &pkg.slug,
                        &pkg.repo_url,
                        &pkg.format_type,
                        None,
                        &pkg.version_digest,
                        &pkg.security_status,
                        &res,
                    ) {
                        return emit(json_mode, classify_error_code(&e), json!({ "error": e }));
                    }
                    if let Some(ref p_name) = preset {
                        let _ = switch_preset(&profile, p_name);
                    }
                    emit(json_mode, EXIT_OK, serde_json::to_value(res).unwrap_or(json!({})))
                }
                Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            }
        }
        "uninstall" => {
            let Some(slug) = pos.get(1) else {
                return emit(json_mode, EXIT_BAD_ARGS, json!({ "error": "uninstall requires <slug>" }));
            };
            let lock = match load_lockfile(&profile) {
                Ok(lock) => lock,
                Err(e) => return emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            };
            let Some(entry) = lock.entries.get(slug).filter(|e| e.source_mode == "registry_ref") else {
                return emit(json_mode, EXIT_BAD_ARGS, json!({
                    "error": "No managed install in this profile. Check --profile and the package name."
                }));
            };
            if get_flag_val(&raw_args, "--format").is_some_and(|f| f != entry.format_type) {
                return emit(json_mode, EXIT_BAD_ARGS, json!({
                    "error": "The requested format differs from the installed format."
                }));
            }
            let target = entry.install_target.as_ref();
            let scope = get_flag_val(&raw_args, "--scope")
                .or_else(|| target.map(|t| t.scope.clone())).unwrap_or_else(|| "user".into());
            let dsh_profile = get_flag_val(&raw_args, "--dsh-profile")
                .or_else(|| target.and_then(|t| t.dsh_profile.clone())).unwrap_or_else(|| "web".into());
            let Some(agent_id) = get_flag_val(&raw_args, "--agent").or_else(|| target.map(|t| t.agent_id.clone())) else {
                return emit(json_mode, EXIT_BAD_ARGS, json!({ "error": "No recorded target. Pass --agent <id> explicitly." }));
            };
            match uninstall_package_for_agent(
                slug, &agent_id, &scope, &dsh_profile, &entry.format_type, target,
            ) {
                Ok(res) => {
                    if let Err(e) = remove_lock_entry(&profile, slug) {
                        return emit(json_mode, classify_error_code(&e), json!({ "error": e }));
                    }
                    emit(json_mode, EXIT_OK, serde_json::to_value(res).unwrap_or(json!({})))
                }
                Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            }
        }
        "enable" => {
            let Some(slug) = pos.get(1) else {
                return emit(
                    json_mode,
                    EXIT_BAD_ARGS,
                    json!({ "error": "Usage: lyrito enable <slug> [--off] [--profile <name>] [--json]" }),
                );
            };
            let enabled = !has_flag(&raw_args, "--off");
            match toggle_entry_enabled(&profile, slug, enabled) {
                Ok(lock) => emit(json_mode, EXIT_OK, serde_json::to_value(lock).unwrap_or(json!({}))),
                Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            }
        }
        "sync" => {
            let Some(url) = get_flag_val(&raw_args, "--manifest-url")
                .or_else(|| std::env::var("LYRITO_MANIFEST_URL").ok())
                .or(cfg.manifest_url)
            else {
                return emit(
                    json_mode,
                    EXIT_BAD_ARGS,
                    json!({ "error": "sync requires --manifest-url <url>, LYRITO_MANIFEST_URL, or config/settings.json manifest_url" }),
                );
            };
            let force_refresh = has_flag(&raw_args, "--force-refresh");
            match sync_profile_catalog(&profile, &url, force_refresh) {
                Ok(outcome) => {
                    let code = if !outcome.paused_for_reverify.is_empty() {
                        EXIT_NEEDS_HUMAN
                    } else {
                        EXIT_OK
                    };
                    emit(json_mode, code, serde_json::to_value(outcome).unwrap_or(json!({})))
                }
                Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            }
        }
        "upgrade" => {
            let Some(slug) = pos.get(1) else {
                return emit(json_mode, EXIT_BAD_ARGS, json!({ "error": "upgrade requires <slug>" }));
            };
            let accept_diff = has_flag(&raw_args, "--accept-diff");
            match upgrade_lock_entry(&profile, slug, accept_diff) {
                Ok(lock) => emit(json_mode, EXIT_OK, serde_json::to_value(lock).unwrap_or(json!({}))),
                Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            }
        }
        "preset" => {
            if let Some(preset_name) = pos.get(1) {
                match switch_preset(&profile, preset_name) {
                    Ok(lock) => emit(json_mode, EXIT_OK, serde_json::to_value(lock).unwrap_or(json!({}))),
                    Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
                }
            } else {
                match load_lockfile(&profile) {
                    Ok(lock) => emit(json_mode, EXIT_OK, serde_json::to_value(lock).unwrap_or(json!({}))),
                    Err(e) => emit(json_mode, EXIT_BAD_ARGS, json!({ "error": e })),
                }
            }
        }
        "scan-local" => match scan_unmanaged_local_skills(&profile) {
            Ok(lock) => emit(json_mode, EXIT_OK, serde_json::to_value(lock).unwrap_or(json!({}))),
            Err(e) => emit(json_mode, classify_error_code(&e), json!({ "error": e })),
        },
        "report" => {
            let conn = match open_shared_db(&raw_args) {
                Ok(c) => c,
                Err(e) => return emit(json_mode, classify_error_code(&e), json!({ "error": e })),
            };
            let req = FeedbackRequest {
                version_digest: get_flag_val(&raw_args, "--digest").unwrap_or_default(),
                client_runtime: get_flag_val(&raw_args, "--runtime").unwrap_or_else(|| "lyrito".to_string()),
                outcome: get_flag_val(&raw_args, "--outcome").unwrap_or_default(),
                sandbox_level: get_flag_val(&raw_args, "--scope"),
                fail_reason: get_flag_val(&raw_args, "--reason"),
                voter_tier: get_flag_val(&raw_args, "--tier"),
                voter_id: Some("lyrito_local".to_string()),
            };
            match record_feedback(&conn, &req) {
                Ok(rec) => emit(json_mode, EXIT_OK, serde_json::to_value(rec).unwrap_or(json!({}))),
                Err(e) => emit(json_mode, EXIT_BAD_ARGS, json!({ "error": e })),
            }
        }
        _ => emit(
            json_mode,
            EXIT_BAD_ARGS,
            json!({ "error": format!("Unknown subcommand: '{cmd}'") }),
        ),
    }
}
