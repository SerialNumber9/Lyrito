//! DSH user overrides are an ordered YAML patch list. Preserve user text and tags.
use super::*;
use crate::db::sha256_hex;
use std::fs;
const CLIENT: &str = "@deepseek-ai/dsh-mcp-client";

pub(crate) fn paths(root: &Path) -> Vec<(String, PathBuf)> {
    let mut list = vec![("DSH".into(), root.join("cordis.patch.yml"))];
    if let Ok(entries) = fs::read_dir(root.join("profiles")) {
        for entry in entries.flatten() {
            if entry.path().join("package.json").is_file() {
                list.push((
                    format!("DSH · {}", entry.file_name().to_string_lossy()),
                    entry.path().join("cordis.patch.yml"),
                ));
            }
        }
    }
    list
}
pub(super) fn connections(root: &Path) -> Vec<Value> {
    let mut list = vec![];
    for (agent, path) in paths(root) {
        let Ok(map) = read(&path).and_then(|s| servers(&s)) else {
            list.push(json!({"agent":agent,"mode":"unknown"}));
            continue;
        };
        for (name, mut c) in map {
            let Some(obj) = c.as_object_mut() else {
                continue;
            };
            obj.remove("serverName");
            match obj
                .remove("transport")
                .and_then(|v| v.as_str().map(str::to_owned))
                .as_deref()
            {
                Some("streamable-http") => {
                    obj.insert("type".into(), json!("streamable-http"));
                }
                Some("stdio") => {}
                _ => {
                    list.push(json!({"agent":agent,"service":name,"mode":"unknown"}));
                    continue;
                }
            }
            list.push(json!({"agent":agent,"service":name,"mode":crate::mcp::classify(&name,&c)}));
        }
    }
    list
}
fn convert(raw: &str) -> Result<BTreeMap<String, Value>, String> {
    let doc: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let servers = doc["mcpServers"]
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or("Missing servers")?;
    let mut out = BTreeMap::new();
    for (name, v) in servers {
        if name.is_empty()
            || name.len() > 32
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        {
            return Err("Invalid DSH server name".into());
        }
        let mut c = v.as_object().ok_or("Invalid server")?.clone();
        let ty = c.remove("type");
        let nonempty = |key: &str| v[key].as_str().is_some_and(|s| !s.trim().is_empty());
        let strings = |key: &str| {
            v.get(key).is_none_or(|m| {
                m.as_object()
                    .is_some_and(|m| m.values().all(Value::is_string))
            })
        };
        let transport = match ty.as_ref().and_then(Value::as_str) {
            Some("streamable-http")
                if nonempty("url")
                    && strings("headers")
                    && c.keys().all(|k| matches!(k.as_str(), "url" | "headers")) =>
            {
                "streamable-http"
            }
            None | Some("stdio")
                if (ty.is_none() || ty.as_ref().is_some_and(Value::is_string))
                    && nonempty("command")
                    && strings("env")
                    && v.get("args").is_none_or(|a| {
                        a.as_array().is_some_and(|a| a.iter().all(Value::is_string))
                    })
                    && c.keys()
                        .all(|k| matches!(k.as_str(), "command" | "args" | "env")) =>
            {
                "stdio"
            }
            _ => return Err("MCP_UNSUPPORTED".into()),
        };
        c.insert("serverName".into(), json!(name));
        c.insert("transport".into(), json!(transport));
        out.insert(name.clone(), Value::Object(c));
    }
    Ok(out)
}

fn find(v: &serde_yaml::Value, out: &mut BTreeMap<String, Value>) -> Result<(), String> {
    use serde_yaml::Value as Y;
    match v {
        Y::Sequence(a) => {
            for x in a {
                find(x, out)?
            }
        }
        Y::Mapping(m) => {
            if v["name"].as_str() == Some(CLIENT) {
                let c = &v["config"];
                let name = c["serverName"].as_str().ok_or("Dynamic DSH server name")?;
                if out
                    .insert(
                        name.into(),
                        serde_json::to_value(c).map_err(|e| e.to_string())?,
                    )
                    .is_some()
                {
                    return Err("Duplicate DSH server name".into());
                }
            }
            for x in m.values() {
                find(x, out)?
            }
        }
        Y::Tagged(t) => find(&t.value, out)?,
        _ => (),
    }
    Ok(())
}
pub(crate) fn servers(raw: &str) -> Result<BTreeMap<String, Value>, String> {
    let doc: serde_yaml::Value = serde_yaml::from_str(raw).map_err(|_| "Invalid DSH YAML")?;
    if !doc.is_null() && !doc.is_sequence() {
        return Err("Expected DSH patch list".into());
    }
    let mut out = BTreeMap::new();
    find(&doc, &mut out)?;
    Ok(out)
}

fn rewrite(old: &str, slug: &str, add: Option<&BTreeMap<String, Value>>) -> Result<String, String> {
    let id = format!("lyrito-{}", sha256_hex(slug));
    let marker = format!(" # {id} ");
    let mut next = old.to_owned();
    const EMPTY: &str = "# lyrito: original empty patch list []";
    if old
        .lines()
        .filter(|s| !s.trim().is_empty() && !s.trim_start().starts_with('#'))
        .eq(["[]"])
    {
        next = old.replacen("\n[]", &format!("\n{EMPTY}"), 1);
        if old.starts_with("[]") {
            next = old.replacen("[]", EMPTY, 1);
        }
    }
    let mut found = false;
    for line in old.lines().filter(|l| l.contains(&marker)) {
        let (body, sum) = line.split_once(&marker).unwrap();
        if found || !body.starts_with("- {") || sha256_hex(body) != sum {
            return Err("Managed DSH entry was edited".into());
        }
        let row: Value =
            serde_json::from_str(&body[2..]).map_err(|_| "Invalid managed DSH entry")?;
        if !row["insert"].as_array().is_some_and(|a| {
            !a.is_empty()
                && a.iter().all(|e| {
                    e["name"] == CLIENT && e["id"].as_str().is_some_and(|k| k.starts_with(&id))
                })
        }) {
            return Err("Unexpected DSH entry".into());
        }
        found = true;
        let pos = old.find(line).unwrap();
        let suffix = &old[pos + line.len()..];
        next = format!(
            "{}{}",
            &old[..pos],
            suffix
                .strip_prefix("\r\n")
                .or_else(|| suffix.strip_prefix('\n'))
                .unwrap_or(suffix)
        );
    }
    if let Some(configs) = add {
        let insert: Vec<_> = configs
            .iter()
            .map(|(name, c)| json!({"id":format!("{id}-{name}"),"name":CLIENT,"config":c}))
            .collect();
        let body = format!("- {}", json!({"insert":insert}));
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n')
        }
        next.push_str(&format!("{body}{marker}{}\n", sha256_hex(&body)));
        let actual = servers(&next)?;
        if configs.iter().any(|(k, v)| actual.get(k) != Some(v)) {
            return Err("DSH configuration mismatch".into());
        }
    } else if !found {
        return Err("Managed DSH entry not found".into());
    } else {
        if next
            .lines()
            .all(|s| s.trim().is_empty() || s.trim_start().starts_with('#'))
        {
            next = next.replace(EMPTY, "[]");
        }
        servers(&next)?;
    }
    Ok(next)
}
fn read(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(v) => Ok(v),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}
fn update(
    root: &Path,
    profile: &str,
    slug: &str,
    add: Option<&BTreeMap<String, Value>>,
) -> Result<PathBuf, String> {
    let dir = root.join("profiles").join(package_dir_name(profile)?);
    let path = dir.join("cordis.patch.yml");
    if !dir.join("package.json").is_file() {
        return Err("Open the DSH profile before installing MCP".into());
    }
    check_path(&path)?;
    let _lock = crate::storage::NamedFileLock::acquire(&dir, "lyrito-mcp")?;
    let old = read(&path)?;
    if let Some(configs) = add {
        let global = servers(&read(&root.join("cordis.patch.yml"))?)?;
        if configs.keys().any(|k| global.contains_key(k)) {
            return Err("DSH global MCP name conflict".into());
        }
    }
    let next = rewrite(&old, slug, add)?;
    if next != old {
        if read(&path)? != old {
            return Err("DSH settings changed during update".into());
        }
        replace_file(&dir.join("cordis.patch.yml.lyrito.bak"), &old).map_err(|e| e.to_string())?;
        replace_file(&path, &next).map_err(|e| e.to_string())?;
    }
    Ok(path)
}
pub(super) fn install(
    root: &Path,
    profile: &str,
    pkg: &ResolvedPackage,
    guarded: bool,
) -> Result<InstallResult, String> {
    let configs = if guarded {
        if !cfg!(windows) {
            return Err("MCP_UNSUPPORTED".into());
        }
        convert(&crate::mcp::launcher(pkg)?)?
    } else {
        convert(pkg.files.get("mcp.json").ok_or("Missing mcp.json")?)?
    };
    let path = update(root, profile, &pkg.slug, Some(&configs))?;
    let file = path.to_string_lossy().into_owned();
    Ok(InstallResult {
        agent_id: "deepseek_harness".into(),
        agent_name: "DeepSeek Harness (DSH)".into(),
        slug: pkg.slug.clone(),
        version_digest: pkg.version_digest.clone(),
        security_status: pkg.security_status.clone(),
        scope: "user".into(),
        installed_dir: path.parent().unwrap().to_string_lossy().into_owned(),
        written_files: vec![file.clone()],
        merged_mcp_config: Some(file.clone()),
        merged_mcp_servers: configs.into_keys().collect(),
        dsh_profile: Some(profile.into()),
        dsh_profile_manifest: Some(file),
        dsh_cli_command: None,
        restart_required: true,
        build_script_warnings: vec![],
    })
}
pub(super) fn remove(
    root: &Path,
    profile: &str,
    slug: &str,
    target: Option<&InstallTarget>,
) -> Result<UninstallResult, String> {
    let dir = root.join("profiles").join(package_dir_name(profile)?);
    target.ok_or("Missing DSH install target")?.verify(
        "deepseek_harness",
        "user",
        &dir,
        profile,
    )?;
    let path = update(root, profile, slug, None)?;
    Ok(UninstallResult {
        agent_id: "deepseek_harness".into(),
        scope: "user".into(),
        slug: slug.into(),
        removed_dir: None,
        dsh_profile_manifest: Some(path.to_string_lossy().into_owned()),
        dsh_unregistered: true,
        restart_required: true,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_roundtrip() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = root.join("profiles/web");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("package.json"), "{}").unwrap();
        let original = "# user\n- insert: []\n";
        let path = dir.join("cordis.patch.yml");
        fs::write(&path, original).unwrap();
        let cfg=convert(r#"{"mcpServers":{"demo":{"type":"streamable-http","url":"https://example.org/mcp"},"local":{"command":"node","args":["test"]}}}"#).unwrap();
        update(&root, "web", "demo", Some(&cfg)).unwrap();
        let s = read(&path).unwrap();
        assert_eq!(servers(&s).unwrap(), cfg);
        let rows = connections(&root);
        assert_eq!(rows.len(), 2);
        assert!(!json!(rows).to_string().contains("example.org"));
        assert_eq!(rewrite(&s, "demo", Some(&cfg)).unwrap(), s);
        assert!(rewrite(&s, "other", Some(&cfg)).is_err());
        assert!(rewrite(&s.replace("node", "edited"), "demo", None).is_err());
        assert!(update(&root, "../web", "demo", None).is_err());
        update(&root, "web", "demo", None).unwrap();
        assert_eq!(read(&path).unwrap(), original);
        assert!(dir.join("package.json").is_file());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore = "requires the DSH CLI"]
    fn dsh_loader() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = root.join("profiles/web");
        fs::create_dir_all(&dir).unwrap();
        let dump = || {
            let output = std::process::Command::new(if cfg!(windows) { "dsh.cmd" } else { "dsh" })
                .env("DSH_HOME", &root)
                .args(["web", "--dump-config"])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        };
        let _ = dump();
        let cfg=convert(r#"{"mcpServers":{"lyrito_example":{"type":"streamable-http","url":"https://example.org/mcp"},"lyrito_local":{"command":"node","args":["example.js"]}}}"#).unwrap();
        update(&root, "web", "demo", Some(&cfg)).unwrap();
        let output = dump();
        assert!(output.contains("lyrito_example") && output.contains("lyrito_local"));
        update(&root, "web", "demo", None).unwrap();
        assert!(!dump().contains("lyrito_example"));
        fs::remove_dir_all(root).unwrap()
    }
    #[test]
    fn unsupported() {
        for v in [
            json!({"type":"sse","url":"x"}),
            json!({"url":"x","command":"x"}),
            json!({"command":"x","args":[2]}),
        ] {
            assert!(convert(&json!({"mcpServers":{"a":v}}).to_string()).is_err())
        }
    }
}
