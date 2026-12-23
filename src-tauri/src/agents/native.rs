use super::*;
use std::{fs, process::Command};

pub(super) fn config(spec: &AgentSpec, home: &Path) -> Option<PathBuf> {
    match spec.id {
        "codex" => Some(resolve_agent_root(spec, home).join("config.toml")),
        _ => spec.mcp_config_rel.map(|p| home.join(p)),
    }
}

// Only transform the reviewed streamable HTTP transport. Keep stdio guards intact.
pub(crate) fn adapt(agent: &str, raw: &str) -> Result<Value, String> {
    let mut data: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let servers = data["mcpServers"]
        .as_object_mut()
        .ok_or("Missing servers")?;
    for entry in servers.values_mut() {
        if entry["type"] != "streamable-http" {
            if agent == "opencode" {
                return Err("MCP_UNSUPPORTED".into());
            }
            continue;
        }
        let map = entry.as_object_mut().ok_or("Invalid server")?;
        map.remove("type");
        match agent {
            "gemini_cli" => {
                let url = map.remove("url").ok_or("Missing URL")?;
                map.insert("httpUrl".into(), url);
            }
            "codex" => {
                if let Some(h) = map.remove("headers") {
                    map.insert("http_headers".into(), h);
                }
            }
            "opencode" => {
                map.insert("type".into(), json!("remote"));
            }
            "cursor" | "windsurf" => (),
            _ => {
                map.insert("type".into(), json!("http"));
            }
        }
    }
    Ok(data["mcpServers"].take())
}

pub(super) fn codex_config(path: &Path, servers: Value) -> Result<Vec<String>, String> {
    let old = match fs::read_to_string(path) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let current = toml::from_str::<toml::Table>(&old).map_err(|e| e.to_string())?;
    let mut additions = toml::Table::new();
    let mut names = vec![];
    for (name, value) in servers.as_object().ok_or("Invalid servers")? {
        let value = toml::Value::try_from(value).map_err(|e| e.to_string())?;
        match current.get("mcp_servers").and_then(|t| t.get(name)) {
            Some(v) if v != &value => return Err("MCP_CONFIG_CONFLICT".into()),
            Some(_) => (),
            None => {
                additions.insert(name.clone(), value);
            }
        }
        names.push(name.clone());
    }
    if !additions.is_empty() {
        let extra = toml::to_string(&BTreeMap::from([("mcp_servers", additions)]))
            .map_err(|e| e.to_string())?;
        let new = format!("{old}\n{extra}");
        toml::from_str::<toml::Table>(&new).map_err(|e| e.to_string())?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        replace_file(path, &new).map_err(|e| e.to_string())?;
    }
    Ok(names)
}

pub(super) fn location(spec: &AgentSpec, home: &Path, slug: &Path) -> PathBuf {
    let base = resolve_agent_root(spec, home);
    match spec.id {
        "opencode" => base.join("plugins"),
        "cursor" => base.join("plugins/local"),
        "gemini_cli" => base.join("extensions"),
        _ => home.join(".lyrito/native").join(spec.id),
    }
    .join(slug)
}

fn layout(agent: &str, pkg: &ResolvedPackage) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    let manifest: Value =
        serde_json::from_str(&pkg.files["plugin.json"]).map_err(|e| e.to_string())?;
    let name = manifest["name"].as_str().ok_or("Missing plugin name")?;
    if !regex::Regex::new("^[a-z0-9][a-z0-9_-]*$")
        .unwrap()
        .is_match(name)
    {
        return Err("Invalid plugin name".into());
    }
    let servers = adapt(agent, &pkg.files["mcp.json"])?;
    let market = format!("lyrito-{name}");
    let version = format!("0.0.0-lyrito.{}", &pkg.version_digest[..12]);
    let info = json!({"name":name,"description":manifest["description"],"version":version});
    match agent {
        "opencode" => {
            // OpenCode discovers directory plugins at startup. Keep user configuration intact.
            let entry = format!(
                r#"import {{ Plugin }} from "@opencode/plugin";

export default Plugin.define({{
  id: "{market}",
  async setup(ctx) {{
    await ctx.mcp.transform((editor) => {{
      for (const [name, config] of Object.entries({servers})) {{
        if (editor.get(name) === undefined) editor.set(name, config)
      }}
    }})
  }}
}})
"#
            );
            files.insert("index.js".into(), entry);
        }
        "codex" => {
            files.insert(".agents/plugins/marketplace.json".into(),json!({"name":market,"plugins":[{"name":name,"source":{"source":"local","path":"./plugin"},"category":"Productivity","policy":{"installation":"AVAILABLE","authentication":"ON_INSTALL"}}]}).to_string());
            for (k, v) in &pkg.files {
                files.insert(format!("plugin/{k}"), v.clone());
            }
        }
        "claude_code" => {
            files.insert(".claude-plugin/marketplace.json".into(),json!({"name":market,"owner":{"name":"Lyrito"},"plugins":[{"name":name,"source":"./plugin","description":manifest["description"]}]}).to_string());
            files.insert("plugin/.claude-plugin/plugin.json".into(), info.to_string());
            files.insert("plugin/.mcp.json".into(), servers.to_string());
        }
        "cursor" => {
            files.insert(".cursor-plugin/plugin.json".into(), info.to_string());
            files.insert(
                ".mcp.json".into(),
                json!({"mcpServers":servers}).to_string(),
            );
        }
        "gemini_cli" => {
            files.insert(
                "gemini-extension.json".into(),
                json!({"name":name,"version":version,"mcpServers":servers}).to_string(),
            );
        }
        _ => return Err("Unsupported plugin host".into()),
    }
    if let Some(license) = pkg.files.get("LICENSE-upstream.txt") {
        files.insert("LICENSE-upstream.txt".into(), license.clone());
    }
    files.insert(".lyrito-native".into(), name.into());
    Ok(files)
}

fn register(agent: &str, dir: &Path, name: &str, install: bool) -> Result<(), String> {
    let (bin, add, remove) = match agent {
        "codex" => ("codex", "add", "remove"),
        "claude_code" => ("claude", "install", "uninstall"),
        _ => return Ok(()),
    };
    let exe = which::which(bin).map_err(|_| format!("{bin} CLI not found"))?;
    let market = format!("lyrito-{name}");
    let id = format!("{name}@{market}");
    let run = |args: &[&str]| -> Result<(), String> {
        let mut cmd = Command::new(&exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let out = cmd
            .current_dir(dir)
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "{bin} {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
                    .chars()
                    .take(300)
                    .collect::<String>()
            ));
        }
        Ok(())
    };
    if install {
        run(&["plugin", "marketplace", "add", "./"])?;
        if let Err(e) = run(&["plugin", add, &id]) {
            let _ = run(&["plugin", "marketplace", "remove", &market]);
            return Err(e);
        }
    } else {
        run(&["plugin", remove, &id])?;
        run(&["plugin", "marketplace", "remove", &market])?;
    }
    Ok(())
}

pub(super) fn install(
    spec: &AgentSpec,
    home: &Path,
    pkg: &ResolvedPackage,
) -> Result<InstallResult, String> {
    let dir = location(spec, home, &package_dir_name(&pkg.slug)?);
    let mut staged = pkg.clone();
    staged.files = layout(spec.id, pkg)?;
    check_install_paths(&dir, &staged)?;
    fs::create_dir_all(dir.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::create_dir(&dir).map_err(|e| format!("Native plugin directory unavailable: {e}"))?;
    let write = || -> Result<(), String> {
        for (rel, content) in &staged.files {
            let p = dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
            replace_file(&p, content).map_err(|e| e.to_string())?;
        }
        register(spec.id, &dir, &staged.files[".lyrito-native"], true)
    };
    if let Err(e) = write() {
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(InstallResult {
        agent_id: spec.id.into(),
        agent_name: spec.name.into(),
        slug: pkg.slug.clone(),
        version_digest: pkg.version_digest.clone(),
        security_status: pkg.security_status.clone(),
        scope: "user".into(),
        installed_dir: dir.display().to_string(),
        written_files: staged
            .files
            .keys()
            .map(|p| dir.join(p).display().to_string())
            .collect(),
        merged_mcp_config: None,
        merged_mcp_servers: vec![],
        dsh_profile: None,
        dsh_profile_manifest: None,
        dsh_cli_command: None,
        restart_required: true,
        build_script_warnings: vec![],
    })
}

pub(super) fn unregister(agent: &str, dir: &Path) -> Result<(), String> {
    let name = fs::read_to_string(dir.join(".lyrito-native")).map_err(|e| e.to_string())?;
    if !regex::Regex::new("^[a-z0-9][a-z0-9_-]*$")
        .unwrap()
        .is_match(&name)
    {
        return Err("Invalid plugin name".into());
    }
    register(agent, dir, &name, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> ResolvedPackage {
        let data: Value = serde_json::from_str(include_str!("../../../registry/mcp.json")).unwrap();
        let r = &data["github"];
        ResolvedPackage {
            slug: "github".into(),
            name: "github".into(),
            repo_url: r["source"]["url"].as_str().unwrap().into(),
            provenance: r["source"].clone(),
            format_type: "agent_plugin_v1".into(),
            version_digest: r["source"]["sha256"].as_str().unwrap().into(),
            files: serde_json::from_value(r["files"].clone()).unwrap(),
            security_status: "PASS".into(),
            needs_reverify: false,
        }
    }
    #[test]
    fn opencode_roundtrip() {
        // Isolate the config override from other tests and the user's real plugins.
        const CHILD: &str = "LYRITO_OPENCODE_TEST_ROOT";
        if std::env::var_os(CHILD).is_none() {
            let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            fs::create_dir(&root).unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["opencode_roundtrip", "--nocapture"])
                .env(CHILD, &root)
                .env("OPENCODE_CONFIG_DIR", &root)
                .status()
                .unwrap();
            fs::remove_dir_all(root).unwrap();
            assert!(status.success());
            return;
        }
        let root = PathBuf::from(std::env::var_os(CHILD).unwrap());
        assert_eq!(
            resolve_agent_root(
                AGENT_SPECS.iter().find(|s| s.id == "opencode").unwrap(),
                Path::new(".")
            ),
            root
        );
        let plugin = root.join("plugins/github");
        let mut pkg = fixture();
        pkg.files.insert(
            "LICENSE-upstream.txt".into(),
            include_str!("../../tests/fixtures/github-LICENSE.txt").replace("\r\n", "\n"),
        );
        let install_once = || install_package_for_agent(&pkg, "opencode", "user", "", false);
        let remove = || {
            uninstall_package_for_agent("github", "opencode", "user", "", "agent_plugin_v1", None)
        };
        assert!(install_once().unwrap().restart_required);
        assert!(plugin.join("index.js").is_file());
        assert!(install_once().is_err());
        assert!(!root.join("opencode.json").exists());
        remove().unwrap();
        assert!(!plugin.exists());
        let skill = root.join("skills/github");
        fs::create_dir_all(&skill).unwrap();
        assert!(remove().is_err());
        assert!(skill.exists());
    }

    #[test]
    fn opencode_plugin() {
        let spec = AGENT_SPECS.iter().find(|s| s.id == "opencode").unwrap();
        assert!(spec.supported_formats.contains(&"agent_plugin_v1"));
        let mut pkg = fixture();
        let files = layout("opencode", &pkg).unwrap();
        let js = &files["index.js"];
        assert!(js.contains("lyrito-github"));
        assert!(js.contains(r#""type":"remote""#));
        assert!(js.contains("https://api.githubcopilot.com/mcp/"));
        assert_eq!(files[".lyrito-native"], "github");
        pkg.files.insert(
            "mcp.json".into(),
            r#"{"mcpServers":{"test":{"command":"node"}}}"#.into(),
        );
        assert!(layout("opencode", &pkg).is_err());
    }

    #[test]
    fn host_layouts() {
        let p = fixture();
        for (agent, file) in [
            ("codex", "plugin/plugin.json"),
            ("claude_code", "plugin/.claude-plugin/plugin.json"),
            ("cursor", ".cursor-plugin/plugin.json"),
            ("gemini_cli", "gemini-extension.json"),
        ] {
            let files = layout(agent, &p).unwrap();
            let info: Value = serde_json::from_str(&files[file]).unwrap();
            assert_eq!(info["name"], "github");
            if agent == "gemini_cli" {
                assert!(info["mcpServers"]["github"]["httpUrl"].is_string());
            }
            if agent == "codex" {
                assert_eq!(files["plugin/mcp.json"], p.files["mcp.json"]);
            }
        }
    }
    #[test]
    fn codex_preserves_settings() {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::write(&path, "# note\nmodel='test'\n").unwrap();
        let input=adapt("codex",r#"{"mcpServers":{"a":{"url":"https://example.com","type":"streamable-http","headers":{"x-test":"yes"}}}}"#).unwrap();
        codex_config(&path, input.clone()).unwrap();
        codex_config(&path, input).unwrap();
        let out = fs::read_to_string(&path).unwrap();
        assert!(out.starts_with("# note") && out.contains("http_headers"));
        assert!(codex_config(&path, json!({"a":{"url":"changed"}})).is_err());
        assert_eq!(out, fs::read_to_string(&path).unwrap());
        fs::remove_file(path).unwrap();
    }
    #[test]
    #[ignore = "requires installed Codex and Claude CLIs"]
    fn native_roundtrip() {
        let home = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        for (id, var) in [
            ("codex", "CODEX_HOME"),
            ("claude_code", "CLAUDE_CONFIG_DIR"),
        ] {
            let root = home.join(id);
            fs::create_dir_all(&root).unwrap();
            std::env::set_var(var, &root);
            let spec = AGENT_SPECS.iter().find(|s| s.id == id).unwrap();
            let result = install(spec, &home, &fixture()).unwrap();
            unregister(id, Path::new(&result.installed_dir)).unwrap();
            std::env::remove_var(var);
        }
        fs::remove_dir_all(home).unwrap();
    }
}
