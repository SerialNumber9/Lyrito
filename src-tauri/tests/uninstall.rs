use lyrito_lib::storage::{set_override_root, StorageRoot};
use serde_json::json;
use std::{fs, process::Command};

#[test]
fn uninstall_requires_matching_managed_install() {
    let root = std::env::temp_dir().join(format!("lyrito-remove-{}", uuid::Uuid::new_v4()));
    let data = root.join("data");
    let project = root.join("project");
    let target = project.join(".claude/skills/demo");
    fs::create_dir_all(&target).unwrap();
    let file = target.join("SKILL.md");
    fs::write(&file, "keep").unwrap();
    set_override_root(data.clone());
    let profile = StorageRoot::resolve().profiles_dir().join("default");
    fs::create_dir_all(&profile).unwrap();
    let lock = profile.join("skill-lock.json");
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_lyrito"))
            .current_dir(&project)
            .args([
                "uninstall",
                "demo",
                "--json",
                "--agent",
                "claude_code",
                "--scope",
                "project",
                "--data-dir",
            ])
            .arg(&data)
            .args(extra)
            .output()
            .unwrap()
    };
    let write_lock = |source: &str| {
        let value = json!({
            "profile":"default", "lock_version":1, "presets":{},
            "entries":{"demo":{
                "repo_url":"https://example.org/demo", "format_type":"skill_md",
                "pinned_digest":"abc", "security_status_at_pin":"PASS",
                "needs_reverify":false, "enabled":true, "updated_at":"2026-12-21",
                "source_mode":source,
                "install_target":{"scope":"project", "installed_dir":target, "agent_id":"claude_code"}
            }}
        });
        fs::write(&lock, value.to_string()).unwrap();
    };
    write_lock("local_unmanaged");
    assert_eq!(run(&[]).status.code(), Some(2));
    assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
    write_lock("registry_ref");
    for args in [["--profile", "other"], ["--format", "mcp_json"]] {
        assert_eq!(run(&args).status.code(), Some(2));
        assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
    }
    let result = run(&[]);
    assert!(result.status.success(), "{result:?}");
    assert!(!target.exists());
    assert!(!fs::read_to_string(&lock).unwrap().contains("demo"));
    fs::remove_dir_all(root).unwrap();
}
