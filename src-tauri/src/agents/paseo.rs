use super::*;
use std::{fs, io::Write, sync::Mutex};

const PROVIDER: &str = "lyrito-opencode";
const MARK: &str = ".lyrito-paseo";
static CHANGE: Mutex<()> = Mutex::new(());

fn provider(paths: &[String]) -> Value {
    json!({"extends":"opencode","label":"OpenCode (Lyrito)",
        "env":{"OPENCODE_CONFIG_CONTENT":json!({"skills":{"paths":paths}}).to_string()}})
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

// Only attach explicit Skill directories. Other folders under PASEO_HOME are never indexed.
fn change(root: &Path, target: &Path, add: bool) -> Result<(), String> {
    let file = root.join("config.json");
    check_path(&file)?;
    let before = read(&file)?;
    let mut cfg: Value = serde_json::from_str(before.as_deref().unwrap_or("{}"))
        .map_err(|e| format!("Invalid Paseo config.json: {e}"))?;
    let bad = "Invalid Paseo agents.providers";
    let providers = cfg
        .as_object_mut()
        .ok_or(bad)?
        .entry("agents")
        .or_insert(json!({}))
        .as_object_mut()
        .ok_or(bad)?
        .entry("providers")
        .or_insert(json!({}))
        .as_object_mut()
        .ok_or(bad)?;
    if add
        && providers.get("opencode").is_some_and(|p| {
            p.pointer("/env/PASEO_OPENCODE_SERVER_URL").is_some()
                || p.pointer("/env/OPENCODE_CONFIG_CONTENT").is_some()
        })
    {
        return Err("Paseo requires a locally launched OpenCode server".into());
    }
    let conflict = "Paseo lyrito-opencode provider changed or belongs to another installation";
    let mut paths: Vec<String> = Vec::new();
    if let Some(current) = providers.get(PROVIDER) {
        let raw = current
            .pointer("/env/OPENCODE_CONFIG_CONTENT")
            .and_then(Value::as_str)
            .ok_or(conflict)?;
        let content: Value = serde_json::from_str(raw).map_err(|_| conflict)?;
        paths = serde_json::from_value(content["skills"]["paths"].clone()).map_err(|_| conflict)?;
        if paths.is_empty() || *current != provider(&paths) {
            return Err(conflict.into());
        }
        for path in &paths {
            let dir = Path::new(path);
            if dir.parent() != target.parent() || !dir.join(MARK).is_file() {
                return Err(conflict.into());
            }
            check_path(dir)?;
        }
    }
    let path = target
        .to_str()
        .ok_or("Paseo requires a UTF-8 path")?
        .to_owned();
    if add {
        if paths.contains(&path) {
            return Err(conflict.into());
        }
        paths.push(path);
    } else {
        if !paths.contains(&path) {
            return Err(conflict.into());
        }
        paths.retain(|p| p != &path);
    }
    if paths.is_empty() {
        providers.remove(PROVIDER);
    } else {
        providers.insert(PROVIDER.into(), provider(&paths));
    }
    let temp = root.join(format!(".lyrito-{}.tmp", uuid::Uuid::new_v4()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(&temp).map_err(|e| e.to_string())?;
    let result = (|| {
        writeln!(f, "{}", serde_json::to_string_pretty(&cfg).unwrap())
            .map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        if read(&file)? != before {
            return Err("Paseo configuration changed during installation".into());
        }
        fs::rename(&temp, &file).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn directory(root: &Path, slug: &str) -> Result<PathBuf, String> {
    if root.to_string_lossy().contains(['{', '}'])
        || !root.is_absolute()
        || root.components().any(|c| c == Component::ParentDir)
    {
        return Err(
            "PASEO_HOME must be an absolute directory without traversal or interpolation".into(),
        );
    }
    let dir = root.join("lyrito/skills").join(package_dir_name(slug)?);
    check_path(&dir)?;
    Ok(dir)
}

pub(super) fn install(root: &Path, pkg: &ResolvedPackage) -> Result<InstallResult, String> {
    let _guard = CHANGE.lock().map_err(|e| e.to_string())?;
    let target = directory(root, &pkg.slug)?;
    if pkg.slug.contains(['{', '}']) {
        return Err("Invalid Paseo Skill name".into());
    }
    fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::create_dir(&target).map_err(|e| format!("Cannot create a new Paseo skill folder: {e}"))?;
    let mut written_files = vec![];
    let result = (|| {
        for (name, content) in &pkg.files {
            let path = target.join(ensure_safe_relative(name)?);
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::write(&path, content).map_err(|e| e.to_string())?;
            written_files.push(path.display().to_string());
        }
        fs::File::create_new(target.join(MARK))
            .and_then(|mut f| f.write_all(pkg.slug.as_bytes()))
            .map_err(|e| e.to_string())?;
        change(root, &target, true)
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&target);
        return Err(e);
    }
    Ok(InstallResult {
        agent_id: "paseo".into(),
        agent_name: "Paseo · OpenCode (Lyrito)".into(),
        slug: pkg.slug.clone(),
        version_digest: pkg.version_digest.clone(),
        security_status: pkg.security_status.clone(),
        scope: "user".into(),
        installed_dir: target.display().to_string(),
        written_files,
        merged_mcp_config: None,
        merged_mcp_servers: vec![],
        dsh_profile: None,
        dsh_profile_manifest: None,
        dsh_cli_command: None,
        restart_required: true,
        build_script_warnings: vec![],
    })
}

pub(super) fn remove(
    root: &Path,
    slug: &str,
    expected: Option<&InstallTarget>,
) -> Result<UninstallResult, String> {
    let _guard = CHANGE.lock().map_err(|e| e.to_string())?;
    let target = directory(root, slug)?;
    if let Some(t) = expected {
        t.verify("paseo", "user", &target, "")?;
    }
    check_path(&target.join(MARK))?;
    if read(&target.join(MARK))?.as_deref() != Some(slug) {
        return Err("Paseo skill ownership mismatch".into());
    }
    change(root, &target, false)?;
    if let Err(e) = fs::remove_dir_all(&target) {
        return Err(format!(
            "Provider detached but directory cleanup failed: {e}"
        ));
    }
    Ok(UninstallResult {
        agent_id: "paseo".into(),
        slug: slug.into(),
        scope: "user".into(),
        removed_dir: Some(target.display().to_string()),
        dsh_profile_manifest: None,
        dsh_unregistered: false,
        restart_required: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(slug: &str) -> ResolvedPackage {
        let text = format!("---\nname: {slug}\ndescription: Private Paseo fixture\n---\nHello\n");
        ResolvedPackage {
            slug: slug.into(),
            name: slug.into(),
            format_type: "skill_md".into(),
            security_status: "PASS".into(),
            version_digest: crate::db::sha256_hex(&text),
            provenance: Value::Null,
            repo_url: String::new(),
            needs_reverify: false,
            files: BTreeMap::from([("SKILL.md".into(), text)]),
        }
    }
    fn temp() -> PathBuf {
        let root = std::env::temp_dir().join(format!("lyrito-paseo-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        root
    }
    #[test]
    fn private_roundtrip() {
        let root = temp();
        let path = root.join("config.json");
        let other = json!({"agents":{"providers":{"custom":{"extends":"opencode","label":"Work"}}},"keep":42});
        fs::write(&path, other.to_string()).unwrap();
        let one = install(&root, &fixture("first")).unwrap();
        assert!(install(&root, &fixture("first")).is_err());
        let two = install(&root, &fixture("second")).unwrap();
        assert!(remove(&root, "second", Some(&InstallTarget::from(&one))).is_err());
        remove(&root, "first", Some(&InstallTarget::from(&one))).unwrap();
        let cfg: Value = serde_json::from_str(&read(&path).unwrap().unwrap()).unwrap();
        assert_eq!(
            cfg["agents"]["providers"][PROVIDER],
            provider(&[two.installed_dir.clone()])
        );
        assert!(root.join("lyrito/skills/second/SKILL.md").is_file());
        remove(&root, "second", Some(&InstallTarget::from(&two))).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&read(&path).unwrap().unwrap()).unwrap(),
            other
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn preserve_foreign_data() {
        let root = temp();
        for raw in [
            "broken",
            r#"{"agents":{"providers":{"lyrito-opencode":{"label":"Existing"}}}}"#,
            r#"{"agents":{"providers":{"opencode":{"env":{"PASEO_OPENCODE_SERVER_URL":"https://example.org"}}}}}"#,
        ] {
            fs::write(root.join("config.json"), raw).unwrap();
            assert!(install(&root, &fixture("first")).is_err());
            assert!(!root.join("lyrito/skills/first").exists());
            assert_eq!(fs::read_to_string(root.join("config.json")).unwrap(), raw);
        }
        assert!(directory(Path::new("relative"), "a").is_err());
        assert!(directory(&root, "../escape").is_err());
        fs::create_dir(root.join("lyrito/skills/first")).unwrap();
        assert!(remove(&root, "first", None).is_err());
        assert!(root.join("lyrito/skills/first").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn edited_provider_survives_removal() {
        let root = temp();
        let result = install(&root, &fixture("local")).unwrap();
        let file = root.join("config.json");
        let mut cfg: Value = serde_json::from_str(&read(&file).unwrap().unwrap()).unwrap();
        cfg["agents"]["providers"][PROVIDER]["label"] = json!("My profile");
        fs::write(&file, cfg.to_string()).unwrap();
        assert!(remove(&root, "local", Some(&InstallTarget::from(&result))).is_err());
        assert!(Path::new(&result.installed_dir).join("SKILL.md").is_file());
        assert_eq!(read(&file).unwrap().unwrap(), cfg.to_string());
        fs::remove_dir_all(root).unwrap();
    }
}
