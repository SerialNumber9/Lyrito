pub(crate) mod dsh;
pub(crate) mod native;
mod paseo;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
struct AgentSpec {
    id: &'static str,
    name: &'static str,
    binaries: &'static [&'static str],
    config_rel: &'static str,
    skills_rel: &'static str,
    mcp_config_rel: Option<&'static str>,
    supported_formats: &'static [&'static str],
    project_skills_rel: &'static str,
    home_env_var: Option<&'static str>,
    dsh_default_profile: Option<&'static str>,
}

const AGENT_SPECS: &[AgentSpec] = &[
    AgentSpec {
        id: "deepseek_harness",
        name: "DeepSeek Harness (DSH)",
        binaries: &["dsh"],
        config_rel: ".dsh",
        skills_rel: ".dsh/skills",
        mcp_config_rel: None,
        supported_formats: &["dsh_bundle", "skill_md", "mcp_json"],
        project_skills_rel: ".dsh/skills",
        home_env_var: Some("DSH_HOME"),
        dsh_default_profile: Some("web"),
    },
    AgentSpec {
        id: "claude_code",
        name: "Claude Code",
        binaries: &["claude"],
        config_rel: ".claude",
        skills_rel: ".claude/skills",
        mcp_config_rel: Some(".claude.json"),
        supported_formats: &["skill_md", "mcp_json", "agent_plugin_v1"],
        project_skills_rel: ".claude/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "cursor",
        name: "Cursor",
        binaries: &["cursor"],
        config_rel: ".cursor",
        skills_rel: ".cursor/skills",
        mcp_config_rel: Some(".cursor/mcp.json"),
        supported_formats: &["skill_md", "mcp_json", "agent_plugin_v1"],
        project_skills_rel: ".cursor/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "codex",
        name: "OpenAI Codex CLI",
        binaries: &["codex"],
        config_rel: ".codex",
        skills_rel: ".codex/skills",
        mcp_config_rel: Some(".codex/config.toml"),
        supported_formats: &["skill_md", "mcp_json", "agent_plugin_v1"],
        project_skills_rel: ".codex/skills",
        home_env_var: Some("CODEX_HOME"),
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "gemini_cli",
        name: "Gemini CLI",
        binaries: &["gemini"],
        config_rel: ".gemini",
        skills_rel: ".gemini/skills",
        mcp_config_rel: Some(".gemini/settings.json"),
        supported_formats: &["skill_md", "mcp_json", "agent_plugin_v1"],
        project_skills_rel: ".gemini/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "github_copilot",
        name: "GitHub Copilot",
        binaries: &["gh"],
        config_rel: ".copilot",
        skills_rel: ".copilot/skills",
        mcp_config_rel: Some(".copilot/mcp-config.json"),
        supported_formats: &["skill_md", "mcp_json"],
        project_skills_rel: ".github/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "windsurf",
        name: "Windsurf",
        binaries: &["windsurf"],
        config_rel: ".codeium/windsurf",
        skills_rel: ".codeium/windsurf/skills",
        mcp_config_rel: Some(".codeium/windsurf/mcp_config.json"),
        supported_formats: &["skill_md", "mcp_json"],
        project_skills_rel: ".windsurf/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "antigravity",
        name: "Antigravity",
        binaries: &["antigravity", "agy"],
        config_rel: ".gemini/config",
        skills_rel: ".gemini/config/skills",
        mcp_config_rel: Some(".gemini/config/mcp_config.json"),
        supported_formats: &["skill_md", "mcp_json"],
        project_skills_rel: ".agents/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "grok_build",
        name: "Grok Build",
        binaries: &["grok"],
        config_rel: ".grok",
        skills_rel: ".grok/skills",
        mcp_config_rel: None,
        supported_formats: &["skill_md"],
        project_skills_rel: ".grok/skills",
        home_env_var: Some("GROK_HOME"),
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "qoder_cn",
        name: "Qoder CN",
        binaries: &["qoder-cn"],
        config_rel: ".qoder-cn",
        skills_rel: ".qoder-cn/skills",
        mcp_config_rel: Some(".qoder-cn/settings.json"),
        supported_formats: &["skill_md", "mcp_json"],
        project_skills_rel: ".agents/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "devin_desktop",
        name: "Devin Desktop",
        binaries: &["devin"],
        config_rel: ".config/devin",
        skills_rel: ".config/devin/skills",
        mcp_config_rel: None,
        supported_formats: &["skill_md"],
        project_skills_rel: ".agents/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "opencode",
        name: "OpenCode",
        binaries: &["opencode", "opencode-cli"],
        config_rel: ".config/opencode",
        skills_rel: ".config/opencode/skills",
        mcp_config_rel: None,
        supported_formats: &["skill_md", "agent_plugin_v1"],
        project_skills_rel: ".opencode/skills",
        home_env_var: Some("OPENCODE_CONFIG_DIR"),
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "hermes",
        name: "Hermes",
        binaries: &["hermes"],
        config_rel: ".hermes",
        skills_rel: ".hermes/skills",
        mcp_config_rel: None,
        supported_formats: &["skill_md"],
        project_skills_rel: ".hermes/skills",
        home_env_var: Some("HERMES_HOME"),
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "kiro",
        name: "Kiro",
        binaries: &["kiro", "kiro-cli"],
        config_rel: ".kiro",
        skills_rel: ".kiro/skills",
        mcp_config_rel: Some(".kiro/settings/mcp.json"),
        supported_formats: &["skill_md", "mcp_json"],
        project_skills_rel: ".kiro/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "oh_my_pi",
        name: "Oh My Pi",
        binaries: &["omp"],
        config_rel: ".omp/agent",
        skills_rel: ".omp/agent/skills",
        mcp_config_rel: Some(".omp/agent/mcp.json"),
        supported_formats: &["skill_md", "mcp_json"],
        project_skills_rel: ".omp/skills",
        home_env_var: None,
        dsh_default_profile: None,
    },
    AgentSpec {
        id: "paseo",
        name: "Paseo · OpenCode (Lyrito)",
        binaries: &["paseo"],
        config_rel: ".paseo",
        skills_rel: ".paseo/lyrito/skills",
        mcp_config_rel: None,
        supported_formats: &["skill_md"],
        project_skills_rel: "",
        home_env_var: Some("PASEO_HOME"),
        dsh_default_profile: None,
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAgentInfo {
    pub id: String,
    pub name: String,
    pub detected: bool,
    pub binary_path: Option<String>,
    pub config_dir: String,
    pub config_exists: bool,
    pub skills_dir: String,
    pub mcp_config_path: Option<String>,
    pub mcp_config_exists: bool,
    pub supported_formats: Vec<String>,
    pub profiles: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAgentsResponse {
    pub agents: Vec<LocalAgentInfo>,
    pub detected_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedPackage {
    pub provenance: Value,
    pub slug: String,
    pub name: String,
    pub repo_url: String,
    pub format_type: String,
    pub version_digest: String,
    pub security_status: String,
    pub needs_reverify: bool,
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallResult {
    pub agent_id: String,
    pub agent_name: String,
    pub slug: String,
    pub version_digest: String,
    pub security_status: String,
    pub scope: String,
    pub installed_dir: String,
    pub written_files: Vec<String>,
    pub merged_mcp_config: Option<String>,
    pub merged_mcp_servers: Vec<String>,
    pub dsh_profile: Option<String>,
    pub dsh_profile_manifest: Option<String>,
    pub dsh_cli_command: Option<String>,
    pub restart_required: bool,
    pub build_script_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallTarget {
    pub agent_id: String,
    pub scope: String,
    pub installed_dir: String,
    pub dsh_profile: Option<String>,
}

impl From<&InstallResult> for InstallTarget {
    fn from(result: &InstallResult) -> Self {
        Self {
            agent_id: result.agent_id.clone(),
            scope: result.scope.clone(),
            installed_dir: result.installed_dir.clone(),
            dsh_profile: result.dsh_profile.clone(),
        }
    }
}

impl InstallTarget {
    fn verify(&self, agent: &str, scope: &str, dir: &Path, profile: &str) -> Result<(), String> {
        if self.agent_id != agent
            || self.scope != scope
            || Path::new(&self.installed_dir) != dir
            || self
                .dsh_profile
                .as_deref()
                .is_some_and(|name| name != profile)
        {
            return Err("INSTALL_TARGET_CHANGED".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallResult {
    pub agent_id: String,
    pub slug: String,
    pub scope: String,
    pub removed_dir: Option<String>,
    pub dsh_profile_manifest: Option<String>,
    pub dsh_unregistered: bool,
    pub restart_required: bool,
}

/// Inspect a package.json for lifecycle/build scripts (dsh-agent-plugins-market allowBuilds guard).
/// Lyrito never executes build scripts during install; this surfaces them explicitly.
pub fn detect_lifecycle_scripts(package_json_raw: &str) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<Value>(package_json_raw) else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    let risky = [
        "preinstall",
        "install",
        "postinstall",
        "prepare",
        "prepublishOnly",
    ];
    if let Some(scripts) = val.get("scripts").and_then(|v| v.as_object()) {
        for key in risky {
            if let Some(cmd) = scripts.get(key).and_then(|v| v.as_str()) {
                if !cmd.trim().is_empty() {
                    warnings.push(format!("scripts.{key}: {cmd}"));
                }
            }
        }
    }
    if val.get("allowBuilds").is_some() {
        warnings
            .push("declares allowBuilds (auto-build execution is disabled by Lyrito)".to_string());
    }
    if let Some(pnpm) = val.get("pnpm").and_then(|v| v.as_object()) {
        if pnpm.get("onlyBuiltDependencies").is_some() {
            warnings
                .push("declares pnpm.onlyBuiltDependencies (manual review advised)".to_string());
        }
    }
    warnings
}

fn resolve_agent_root(spec: &AgentSpec, home: &Path) -> PathBuf {
    if let Some(env_var) = spec.home_env_var {
        if let Ok(val) = std::env::var(env_var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    if spec.id == "opencode" {
        if let Some(base) = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            return base.join("opencode");
        }
    }
    home.join(spec.config_rel)
}

fn resolve_skills_dir(spec: &AgentSpec, home: &Path) -> PathBuf {
    if spec.id == "paseo" {
        return resolve_agent_root(spec, home).join("lyrito/skills");
    }
    if let Some(env_var) = spec.home_env_var {
        if let Ok(val) = std::env::var(env_var) {
            if !val.trim().is_empty() {
                return resolve_agent_root(spec, home).join("skills");
            }
        }
    }
    if spec.id == "opencode" {
        return resolve_agent_root(spec, home).join("skills");
    }
    home.join(spec.skills_rel)
}

pub fn detect_local_agents(only_detected: bool) -> LocalAgentsResponse {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let mut agents = Vec::new();

    for spec in AGENT_SPECS {
        let mut binary_path = None;
        for bin in spec.binaries {
            if let Ok(found) = which::which(bin) {
                binary_path = Some(found.to_string_lossy().to_string());
                break;
            }
        }

        #[cfg(windows)]
        if spec.id == "opencode" && binary_path.is_none() {
            binary_path = std::env::var_os("LOCALAPPDATA")
                .map(|root| {
                    PathBuf::from(root).join("Programs/ai.opencode.desktop/opencode-cli.exe")
                })
                .filter(|p| p.is_file())
                .map(|p| p.display().to_string());
        }
        let config_dir = resolve_agent_root(spec, &home);
        let skills_dir = resolve_skills_dir(spec, &home);
        let mcp_path = native::config(spec, &home);

        let config_exists = config_dir.exists();
        let mcp_exists = mcp_path.as_ref().map(|p| p.exists()).unwrap_or(false);
        let antigravity_data = spec.id == "antigravity"
            && [
                ".gemini/antigravity",
                ".gemini/antigravity-cli",
                ".antigravity",
            ]
            .iter()
            .any(|rel| home.join(rel).is_dir());
        let detected = binary_path.is_some() || config_exists || mcp_exists || antigravity_data;

        if only_detected && !detected {
            continue;
        }

        let profiles = spec.dsh_default_profile.map(|default_prof| {
            let prof_dir = config_dir.join("profiles");
            let mut found = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&prof_dir) {
                for entry in rd.flatten() {
                    if entry.path().join("package.json").is_file() {
                        if let Some(name) = entry.file_name().to_str() {
                            found.push(name.to_string());
                        }
                    }
                }
            }
            found.sort();
            if found.is_empty() {
                found.push(default_prof.to_string());
            }
            found
        });

        agents.push(LocalAgentInfo {
            id: spec.id.to_string(),
            name: spec.name.to_string(),
            detected,
            binary_path,
            config_dir: config_dir.to_string_lossy().to_string(),
            config_exists,
            skills_dir: skills_dir.to_string_lossy().to_string(),
            mcp_config_path: mcp_path.map(|p| p.to_string_lossy().to_string()),
            mcp_config_exists: mcp_exists,
            supported_formats: spec
                .supported_formats
                .iter()
                .map(|s| s.to_string())
                .collect(),
            profiles,
        });
    }

    let detected_count = agents.iter().filter(|a| a.detected).count();
    LocalAgentsResponse {
        agents,
        detected_count,
    }
}

fn validate_install_options(scope: &str, dsh_profile: &str) -> Result<(), String> {
    if !matches!(scope, "user" | "project") {
        return Err("Expected --scope user or project".into());
    }
    if !dsh_profile.trim().is_empty() {
        package_dir_name(dsh_profile.trim()).map_err(|_| "Invalid DSH profile name")?;
    }
    Ok(())
}

fn package_dir_name(slug: &str) -> Result<PathBuf, String> {
    if slug.is_empty()
        || slug.ends_with('.')
        || slug.trim() != slug
        || slug.contains(['/', '\\', ':'])
        || slug.chars().any(char::is_control)
    {
        return Err(format!("Invalid package name: {slug}"));
    }
    ensure_safe_relative(slug)
}

pub fn audit_package(pkg: &ResolvedPackage) -> Result<(), String> {
    audit_contents(pkg)?;
    crate::safety::authorize(pkg)
}

pub(crate) fn audit_contents(pkg: &ResolvedPackage) -> Result<(), String> {
    if pkg.security_status != "PASS" || pkg.needs_reverify {
        return Err("Installation requires PASS and completed review".into());
    }
    let main = match pkg.format_type.as_str() {
        "skill_md" => "SKILL.md",
        "agent_plugin_v1" => "plugin.json",
        "mcp_json" => "mcp.json",
        "dsh_bundle" => "package.json",
        _ => return Err("Unknown package type".into()),
    };
    crate::mcp::validate(pkg)?;
    let mut combined = pkg.files.get(main).ok_or("Missing manifest")?.clone();
    let mut seen = std::collections::HashSet::new();
    for (name, content) in &pkg.files {
        ensure_safe_relative(name)?;
        if content.contains("\n--- FILE: ")
            || !seen.insert(name.to_lowercase())
            || crate::scanner::scan_content(content, None, None).status != "PASS"
        {
            return Err("Local package audit failed".into());
        }
        if name != main {
            combined.push_str(&format!("\n--- FILE: {name} ---\n{content}"));
        }
    }
    if crate::db::sha256_hex(&combined) != pkg.version_digest {
        return Err("Package digest mismatch".into());
    }
    if main == "SKILL.md" {
        let mut extras = pkg.files.clone();
        let manifest = extras.remove(main).ok_or("Missing manifest")?;
        crate::script_review::check(&pkg.repo_url, &pkg.version_digest, &manifest, &extras)?;
    }
    Ok(())
}

// Replace directory entries instead of writing through pre-existing hard links.
fn replace_file(out: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    let temp = out.with_file_name(format!(".lyrito-{}", uuid::Uuid::new_v4()));
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = f.write_all(content.as_bytes());
    drop(f);
    result
        .and_then(|_| std::fs::rename(&temp, out))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
}

fn check_install_paths(target: &Path, pkg: &ResolvedPackage) -> Result<(), String> {
    for name in pkg.files.keys() {
        check_path(&target.join(name))?;
    }
    Ok(())
}
fn check_path(file: &Path) -> Result<(), String> {
    for part in file.ancestors() {
        match std::fs::symlink_metadata(part) {
            Ok(meta) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 {
                        return Err("Refused reparse point in install path".into());
                    }
                }
                if meta.is_symlink() {
                    return Err("Refused symlink in install path".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

fn ensure_safe_relative(rel: &str) -> Result<PathBuf, String> {
    if rel.contains(['\\', ':'])
        || rel.chars().any(char::is_control)
        || rel.split('/').any(|part| {
            let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
            part.is_empty()
                || part.ends_with(['.', ' '])
                || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.len() == 4
                    && stem.as_bytes()[3].is_ascii_digit())
        })
    {
        return Err("Unsafe package path".into());
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(format!("Unsafe absolute path in package: {rel}"));
    }
    for comp in p.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(format!("Unsafe path traversal in package: {rel}"));
        }
    }
    Ok(p.to_path_buf())
}

fn merge_mcp_servers(mcp_path: &Path, incoming_raw: &str) -> Result<Vec<String>, String> {
    let incoming: Value =
        serde_json::from_str(incoming_raw).map_err(|e| format!("invalid mcp.json: {e}"))?;
    let servers_obj = incoming
        .get("mcpServers")
        .or_else(|| incoming.get("servers"))
        .and_then(|v| v.as_object());
    let Some(incoming_servers) = servers_obj else {
        return Ok(Vec::new());
    };
    if incoming_servers.is_empty() {
        return Ok(Vec::new());
    }

    let mut existing = if mcp_path.exists() {
        let raw = std::fs::read_to_string(mcp_path)
            .map_err(|e| format!("read existing MCP config failed: {e}"))?;
        if raw.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<Value>(&raw)
                .map_err(|e| format!("existing MCP config is invalid JSON: {e}"))?
        }
    } else {
        json!({})
    };

    let map = existing
        .as_object_mut()
        .ok_or_else(|| "MCP config root must be a JSON object".to_string())?;
    let target = map
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| "mcpServers field must be a JSON object".to_string())?;

    let mut merged = Vec::new();
    for (k, v) in incoming_servers {
        if target.get(k).is_some_and(|old| old != v) {
            return Err("MCP_CONFIG_CONFLICT".into());
        }
        target.insert(k.clone(), v.clone());
        merged.push(k.clone());
    }

    if mcp_path.exists() {
        let bak = PathBuf::from(format!("{}.bak", mcp_path.display()));
        std::fs::copy(mcp_path, bak).map_err(|e| format!("write backup failed: {e}"))?;
    }
    if let Some(parent) = mcp_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create mcp dir failed: {e}"))?;
    }
    let formatted = serde_json::to_string_pretty(&existing)
        .map_err(|e| format!("serialize mcp failed: {e}"))?;
    std::fs::write(mcp_path, format!("{formatted}\n"))
        .map_err(|e| format!("write mcp config failed: {e}"))?;
    Ok(merged)
}

fn register_dsh_profile_bundle(
    dsh_home: &Path,
    profile: &str,
    package_name: &str,
    bundle_dir: &Path,
) -> Result<PathBuf, String> {
    let profile_dir = dsh_home.join("profiles").join(profile);
    std::fs::create_dir_all(&profile_dir)
        .map_err(|e| format!("create DSH profile dir failed: {e}"))?;
    let pkg_path = profile_dir.join("package.json");

    let mut existing = if pkg_path.exists() {
        let raw = std::fs::read_to_string(&pkg_path)
            .map_err(|e| format!("read DSH profile package.json failed: {e}"))?;
        let bak = profile_dir.join("package.json.bak");
        std::fs::write(&bak, &raw).map_err(|e| format!("write DSH backup failed: {e}"))?;
        if raw.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<Value>(&raw)
                .map_err(|e| format!("existing DSH profile package.json is invalid JSON: {e}"))?
        }
    } else {
        json!({})
    };

    let root = existing
        .as_object_mut()
        .ok_or_else(|| "DSH profile package.json root must be a JSON object".to_string())?;
    root.entry("name")
        .or_insert_with(|| json!(format!("dsh-profile-{profile}")));
    root.entry("private").or_insert_with(|| json!(true));

    let link_path = bundle_dir.to_string_lossy().replace('\\', "/");
    let deps = root
        .entry("dependencies")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| "dependencies must be an object".to_string())?;
    deps.insert(package_name.to_string(), json!(format!("link:{link_path}")));

    let dsh = root
        .entry("dsh")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| "dsh must be an object".to_string())?;
    let prof = dsh
        .entry("profile")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| "dsh.profile must be an object".to_string())?;
    let bundles = prof
        .entry("bundles")
        .or_insert_with(|| json!(["@deepseek-ai/dsh-base"]))
        .as_array_mut()
        .ok_or_else(|| "dsh.profile.bundles must be an array".to_string())?;

    if !bundles.iter().any(|v| v.as_str() == Some(package_name)) {
        bundles.push(json!(package_name));
    }

    let formatted = serde_json::to_string_pretty(&existing)
        .map_err(|e| format!("serialize DSH profile failed: {e}"))?;
    std::fs::write(&pkg_path, format!("{formatted}\n"))
        .map_err(|e| format!("write DSH profile failed: {e}"))?;
    Ok(pkg_path)
}

fn unregister_dsh_profile_bundle(
    dsh_home: &Path,
    profile: &str,
    package_name: &str,
) -> Result<(Option<PathBuf>, bool), String> {
    let profile_dir = dsh_home.join("profiles").join(profile);
    let pkg_path = profile_dir.join("package.json");
    if !pkg_path.exists() {
        return Ok((None, false));
    }
    let raw = std::fs::read_to_string(&pkg_path)
        .map_err(|e| format!("read DSH profile package.json failed: {e}"))?;
    let mut existing: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("existing DSH profile package.json is invalid JSON: {e}"))?;

    let mut changed = false;
    if let Some(root) = existing.as_object_mut() {
        if let Some(deps) = root.get_mut("dependencies").and_then(|v| v.as_object_mut()) {
            if deps.remove(package_name).is_some() {
                changed = true;
            }
        }
        if let Some(bundles) = root
            .get_mut("dsh")
            .and_then(|v| v.get_mut("profile"))
            .and_then(|v| v.get_mut("bundles"))
            .and_then(|v| v.as_array_mut())
        {
            let before = bundles.len();
            bundles.retain(|v| v.as_str() != Some(package_name));
            if bundles.len() != before {
                changed = true;
            }
        }
    }

    if changed {
        let bak = profile_dir.join("package.json.bak");
        std::fs::write(&bak, &raw).map_err(|e| format!("write DSH backup failed: {e}"))?;
        let formatted = serde_json::to_string_pretty(&existing)
            .map_err(|e| format!("serialize DSH profile failed: {e}"))?;
        std::fs::write(&pkg_path, format!("{formatted}\n"))
            .map_err(|e| format!("write DSH profile failed: {e}"))?;
    }

    Ok((Some(pkg_path), changed))
}

pub fn install_package_for_agent(
    pkg: &ResolvedPackage,
    agent_id: &str,
    scope: &str,
    dsh_profile: &str,
    guarded: bool,
) -> Result<InstallResult, String> {
    validate_install_options(scope, dsh_profile)?;
    let spec = AGENT_SPECS
        .iter()
        .find(|s| s.id == agent_id)
        .ok_or_else(|| format!("Unknown agent_id: {agent_id}"))?;

    audit_package(pkg)?;
    if !spec.supported_formats.contains(&pkg.format_type.as_str()) {
        return Err(format!(
            "Agent '{}' does not support format '{}'.",
            spec.name, pkg.format_type
        ));
    }

    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    if agent_id == "paseo" {
        if scope != "user" || guarded {
            return Err("Paseo requires user scope and Skill format".into());
        }
        return paseo::install(&resolve_agent_root(spec, &home), pkg);
    }
    let build_script_warnings = pkg
        .files
        .get("package.json")
        .map(|raw| detect_lifecycle_scripts(raw))
        .unwrap_or_default();

    if agent_id == "deepseek_harness" && pkg.format_type == "mcp_json" {
        if scope != "user" {
            return Err("DSH MCP requires user scope".into());
        }
        return dsh::install(&resolve_agent_root(spec, &home), dsh_profile, pkg, guarded);
    }
    // DeepSeek Harness bundle installation
    if spec.id == "deepseek_harness" && pkg.format_type == "dsh_bundle" {
        let dsh_home = resolve_agent_root(spec, &home);
        let target_dir = if scope == "project" {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(".dsh")
                .join("plugins")
                .join(package_dir_name(&pkg.slug)?)
        } else {
            dsh_home.join("plugins").join(package_dir_name(&pkg.slug)?)
        };
        check_install_paths(&target_dir, pkg)?;
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| format!("create DSH plugin dir failed: {e}"))?;

        let mut written_files = Vec::new();
        for (rel, content) in &pkg.files {
            let safe = ensure_safe_relative(rel)?;
            let out = target_dir.join(safe);
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create subdir failed: {e}"))?;
            }
            replace_file(&out, content)
                .map_err(|e| format!("write file {} failed: {e}", out.display()))?;
            written_files.push(out.to_string_lossy().to_string());
        }

        let pkg_name = pkg
            .files
            .get("package.json")
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .and_then(|v| {
                v.get("name")
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| pkg.slug.clone());

        let profile_name = if dsh_profile.trim().is_empty() {
            spec.dsh_default_profile.unwrap_or("web")
        } else {
            dsh_profile.trim()
        };
        let profile_manifest =
            register_dsh_profile_bundle(&dsh_home, profile_name, &pkg_name, &target_dir)?;

        let cli_cmd = format!(
            "dsh plugin --profile {} add \"link:{}\"",
            profile_name,
            target_dir.to_string_lossy().replace('\\', "/")
        );

        return Ok(InstallResult {
            agent_id: spec.id.to_string(),
            agent_name: spec.name.to_string(),
            slug: pkg.slug.clone(),
            version_digest: pkg.version_digest.clone(),
            security_status: pkg.security_status.clone(),
            scope: scope.to_string(),
            installed_dir: target_dir.to_string_lossy().to_string(),
            written_files,
            merged_mcp_config: None,
            merged_mcp_servers: Vec::new(),
            dsh_profile: Some(profile_name.to_string()),
            dsh_profile_manifest: Some(profile_manifest.to_string_lossy().to_string()),
            dsh_cli_command: Some(cli_cmd),
            restart_required: true,
            build_script_warnings,
        });
    }

    // Standard skill_md / mcp_json / agent_plugin_v1 installation
    let base_dir = if scope == "project" {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(spec.project_skills_rel)
    } else {
        resolve_skills_dir(spec, &home)
    };
    let target_dir = base_dir.join(package_dir_name(&pkg.slug)?);
    check_install_paths(&target_dir, pkg)?;
    let mut prepared;
    let pkg = if guarded {
        if !cfg!(windows) || scope != "user" || !matches!(agent_id, "cursor" | "claude_code") {
            return Err("MCP_UNSUPPORTED".into());
        }
        prepared = pkg.clone();
        prepared
            .files
            .insert("mcp.json".into(), crate::mcp::launcher(pkg)?);
        &prepared
    } else {
        pkg
    };
    if pkg.format_type == "agent_plugin_v1" {
        if scope != "user" {
            return Err("Native plugins require user scope".into());
        }
        return native::install(spec, &home, pkg);
    }
    if pkg.format_type == "mcp_json" && scope != "user" {
        return Err("MCP registration requires user scope".into());
    }
    let mut merged_mcp_config = None;
    let mut merged_mcp_servers = Vec::new();
    if pkg.files.contains_key("mcp.json") && scope == "user" {
        if let (Some(_), Some(mcp_raw)) = (spec.mcp_config_rel, pkg.files.get("mcp.json")) {
            let mcp_path = native::config(spec, &home).ok_or("MCP_UNSUPPORTED")?;
            let servers = native::adapt(agent_id, mcp_raw)?;
            let merged = if agent_id == "codex" {
                native::codex_config(&mcp_path, servers)?
            } else {
                merge_mcp_servers(&mcp_path, &json!({"mcpServers":servers}).to_string())?
            };
            if !merged.is_empty() {
                merged_mcp_servers = merged;
                merged_mcp_config = Some(mcp_path.to_string_lossy().to_string());
            }
        }
    }

    std::fs::create_dir_all(&target_dir).map_err(|e| format!("create install dir failed: {e}"))?;

    let mut written_files = Vec::new();
    for (rel, content) in &pkg.files {
        let safe = ensure_safe_relative(rel)?;
        let out = target_dir.join(safe);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create subdir failed: {e}"))?;
        }
        replace_file(&out, content)
            .map_err(|e| format!("write file {} failed: {e}", out.display()))?;
        written_files.push(out.to_string_lossy().to_string());
    }

    let restart_required = merged_mcp_config.is_some() || pkg.format_type == "agent_plugin_v1";

    Ok(InstallResult {
        agent_id: spec.id.to_string(),
        agent_name: spec.name.to_string(),
        slug: pkg.slug.clone(),
        version_digest: pkg.version_digest.clone(),
        security_status: pkg.security_status.clone(),
        scope: scope.to_string(),
        installed_dir: target_dir.to_string_lossy().to_string(),
        written_files,
        merged_mcp_config,
        merged_mcp_servers,
        dsh_profile: None,
        dsh_profile_manifest: None,
        dsh_cli_command: None,
        restart_required,
        build_script_warnings,
    })
}

/// Remove a previously installed plugin directory (and unregister from DSH profile manifest if applicable).
pub fn uninstall_package_for_agent(
    slug: &str,
    agent_id: &str,
    scope: &str,
    dsh_profile: &str,
    format_type: &str,
    expected: Option<&InstallTarget>,
) -> Result<UninstallResult, String> {
    validate_install_options(scope, dsh_profile)?;
    let spec = AGENT_SPECS
        .iter()
        .find(|s| s.id == agent_id)
        .ok_or_else(|| format!("Unknown agent_id: {agent_id}"))?;
    let safe_slug = package_dir_name(slug)?;
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));

    if agent_id == "paseo" {
        if scope != "user" || format_type != "skill_md" {
            return Err("Paseo requires user scope and Skill format".into());
        }
        return paseo::remove(&resolve_agent_root(spec, &home), slug, expected);
    }
    if agent_id == "deepseek_harness" && format_type == "mcp_json" {
        if scope != "user" {
            return Err("DSH MCP requires user scope".into());
        }
        return dsh::remove(
            &resolve_agent_root(spec, &home),
            dsh_profile,
            slug,
            expected,
        );
    }
    let native_dir = native::location(spec, &home, &safe_slug);
    let is_native = format_type == "agent_plugin_v1"
        && scope == "user"
        && native_dir.join(".lyrito-native").is_file()
        && expected.is_none_or(|t| Path::new(&t.installed_dir) == native_dir);
    if agent_id == "opencode" && format_type == "agent_plugin_v1" && !is_native {
        return Err("OpenCode plugin path or Lyrito marker mismatch".into());
    }
    let (target_dir, is_dsh_bundle) = if is_native {
        (native_dir, false)
    } else if spec.id == "deepseek_harness" && format_type == "dsh_bundle" {
        let dir = if scope == "project" {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(".dsh")
                .join("plugins")
                .join(&safe_slug)
        } else {
            resolve_agent_root(spec, &home)
                .join("plugins")
                .join(&safe_slug)
        };
        (dir, true)
    } else {
        let base_dir = if scope == "project" {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(spec.project_skills_rel)
        } else {
            resolve_skills_dir(spec, &home)
        };
        (base_dir.join(&safe_slug), false)
    };

    if let Some(target) = expected {
        target.verify(agent_id, scope, &target_dir, dsh_profile)?;
    }
    if !target_dir.is_dir() || target_dir.is_symlink() {
        return Err("INSTALL_DIRECTORY_UNAVAILABLE".to_string());
    }

    let mut dsh_profile_manifest = None;
    if is_native {
        native::unregister(agent_id, &target_dir)?;
    }
    let mut dsh_unregistered = false;
    if is_dsh_bundle {
        let pkg_name = target_dir
            .join("package.json")
            .exists()
            .then(|| std::fs::read_to_string(target_dir.join("package.json")).ok())
            .flatten()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| {
                v.get("name")
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| slug.to_string());

        let profile_name = if dsh_profile.trim().is_empty() {
            spec.dsh_default_profile.unwrap_or("web")
        } else {
            dsh_profile.trim()
        };
        let (manifest_opt, changed) = unregister_dsh_profile_bundle(
            &resolve_agent_root(spec, &home),
            profile_name,
            &pkg_name,
        )?;
        dsh_profile_manifest = manifest_opt.map(|p| p.to_string_lossy().to_string());
        dsh_unregistered = changed;
    }

    let removed_dir = if target_dir.exists() {
        std::fs::remove_dir_all(&target_dir)
            .map_err(|e| format!("remove installed dir failed: {e}"))?;
        Some(target_dir.to_string_lossy().to_string())
    } else {
        None
    };

    Ok(UninstallResult {
        agent_id: spec.id.to_string(),
        slug: slug.to_string(),
        scope: scope.to_string(),
        removed_dir,
        dsh_profile_manifest,
        dsh_unregistered,
        restart_required: is_dsh_bundle
            || format_type == "agent_plugin_v1"
            || format_type == "mcp_json",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_attachments_are_checked_even_with_matching_digest() {
        for (path, text, allowed) in [
            ("docs/readme.md", "normal guide", true),
            ("agents/openai.yaml", "interface: {}", true),
            ("lib/helper.mjs", "plain", false),
            ("package.json", "{}", false),
            ("notes.md", "runInThisContext(", false),
            ("notes.md", "inflateRawSync(", false),
            ("guide.md", "Before first use:\nnode setup", false),
            ("guide.txt", "hi\u{200b}there", false),
        ] {
            let pkg = ResolvedPackage {
                provenance: Value::Null,
                slug: "test".into(),
                name: "test".into(),
                repo_url: String::new(),
                format_type: "skill_md".into(),
                security_status: "PASS".into(),
                needs_reverify: false,
                files: BTreeMap::from([
                    ("SKILL.md".into(), "hello".into()),
                    (path.into(), text.into()),
                ]),
                version_digest: crate::db::sha256_hex(&format!(
                    "hello\n--- FILE: {path} ---\n{text}"
                )),
            };
            assert_eq!(audit_contents(&pkg).is_ok(), allowed, "{path}: {text}");
        }
    }

    #[test]
    fn install_directory_is_a_single_named_child() {
        for invalid in ["", ".", "..", "a/b", " a ", "a.", "a:b", "a\\b"] {
            assert!(package_dir_name(invalid).is_err());
        }
        assert!(package_dir_name("mini-tool.v1").is_ok());
    }

    #[test]
    fn reject_invalid_install_options() {
        assert!(validate_install_options("project", "work").is_ok());
        assert!(validate_install_options("user", "").is_ok());
        assert!(validate_install_options("projet", "web").is_err());
        assert!(validate_install_options("user", "../demo").is_err());
        assert!(validate_install_options("user", "..").is_err());
    }

    #[test]
    fn verify_install_target_before_removing() {
        let target = InstallTarget {
            agent_id: "a".into(),
            scope: "user".into(),
            installed_dir: "skills/demo".into(),
            dsh_profile: Some("web".into()),
        };
        let dir = Path::new("skills/demo");
        assert!(target.verify("a", "user", dir, "web").is_ok());
        assert!(target.verify("b", "user", dir, "web").is_err());
        assert!(target.verify("a", "project", dir, "web").is_err());
        assert!(target
            .verify("a", "user", Path::new("other/demo"), "web")
            .is_err());
        assert!(target.verify("a", "user", dir, "other").is_err());
    }

    #[test]
    fn lifecycle_scripts_and_allow_builds_detected() {
        let pkg = r#"{
            "name": "demo-bundle",
            "scripts": { "postinstall": "node evil.js", "test": "vitest" },
            "allowBuilds": { "esbuild": true },
            "pnpm": { "onlyBuiltDependencies": ["sharp"] }
        }"#;
        let warnings = detect_lifecycle_scripts(pkg);
        assert!(warnings.iter().any(|w| w.contains("scripts.postinstall")));
        assert!(warnings.iter().any(|w| w.contains("allowBuilds")));
        assert!(warnings.iter().any(|w| w.contains("onlyBuiltDependencies")));
        assert!(!warnings.iter().any(|w| w.contains("scripts.test")));
    }

    #[test]
    fn safe_relative_rejects_traversal() {
        assert!(ensure_safe_relative("../escape").is_err());
        assert!(ensure_safe_relative("a/../../b").is_err());
        assert!(ensure_safe_relative("ok/path.md").is_ok());
    }
}

pub(crate) fn connections() -> Vec<Value> {
    let mut list = vec![];
    let Some(home) = dirs::home_dir() else {
        return list;
    };
    for spec in AGENT_SPECS {
        if spec.id == "deepseek_harness" {
            list.extend(dsh::connections(&resolve_agent_root(spec, &home)));
            continue;
        }
        let Some(rel) = spec.mcp_config_rel else {
            continue;
        };
        let path = home.join(rel);
        if !path.exists() {
            continue;
        }
        let Ok(v) = std::fs::read(&path)
            .ok()
            .filter(|r| r.len() < 4194304)
            .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
            .ok_or(())
        else {
            list.push(json!({"agent":spec.name,"mode":"unknown"}));
            continue;
        };
        for key in ["mcpServers", "servers"] {
            if let Some(map) = v[key].as_object() {
                for (name, config) in map {
                    let mode = crate::mcp::classify(name, config);
                    list.push(json!({"agent":spec.name,"service":name,"mode":mode}));
                }
            }
        }
    }
    list
}
