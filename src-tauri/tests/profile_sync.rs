use lyrito_lib::{db::sha256_hex, storage::set_override_root, sync::*};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

#[test]
fn shared_manifest_reconciles_each_profile_and_distinguishes_repositories() {
    let root = std::env::temp_dir().join(format!("lyrito-sync-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    set_override_root(root.clone());
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/v1/index/index-manifest.json",
        server.local_addr().unwrap()
    );
    let worker = thread::spawn(move || {
        let shard = r#"[{"slug":"tool","repo_url":"https://example.org/a/tool","version_digest":"new","security_status":"BLOCK"},{"slug":"tool","repo_url":"https://example.org/b/tool","version_digest":"other","security_status":"PASS"}]"#;
        let manifest = serde_json::json!({
            "protocol_version":"1.0","catalog_revision":"1","generated_at":"2026-12-22T00:00:00Z",
            "shards":[{"id":"cli","url":"shards/cli.json","sha256":sha256_hex(shard)}]
        })
        .to_string();
        for (path, status, body) in [
            ("index-manifest.json", "200 OK", manifest.as_str()),
            ("shards/cli.json", "200 OK", shard),
            ("index-manifest.json", "304 Not Modified", ""),
        ] {
            let (mut stream, _) = server.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with(&format!("GET /v1/index/{path} ")));
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
            }
            write!(stream,"HTTP/1.1 {status}\r\nConnection: close\r\nETag: \"1\"\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    for profile in ["first", "cached", "refresh"] {
        pin_installed_entry(
            profile,
            "tool",
            "https://example.org/a/tool",
            "skill_md",
            None,
            "old",
            "PASS",
            &lyrito_lib::agents::InstallResult {
                agent_id: "codex".into(),
                agent_name: "Codex".into(),
                scope: "user".into(),
                installed_dir: "skills/tool".into(),
                slug: "tool".into(),
                version_digest: "old".into(),
                security_status: "PASS".into(),
                written_files: vec![],
                merged_mcp_config: None,
                merged_mcp_servers: vec![],
                dsh_profile: None,
                dsh_profile_manifest: None,
                dsh_cli_command: None,
                restart_required: false,
                build_script_warnings: vec![],
            },
        )
        .unwrap();
        let outcome = sync_profile_catalog(profile, &url, profile == "refresh").unwrap();
        assert_eq!(outcome.skipped_within_ttl, profile == "cached");
        assert_eq!(outcome.not_modified_304, profile == "refresh");
        assert_eq!(outcome.paused_for_reverify, ["tool"]);
        let lock = load_lockfile(profile).unwrap();
        let entry = &lock.entries["tool"];
        assert!(!entry.enabled);
        assert_eq!(entry.install_target.as_ref().unwrap().agent_id, "codex");
        let mut legacy = serde_json::to_value(entry).unwrap();
        legacy.as_object_mut().unwrap().remove("install_target");
        let restored = serde_json::from_value::<LockEntry>(legacy).unwrap();
        assert!(restored.install_target.is_none());
    }
    worker.join().unwrap();
    fs::remove_dir_all(root).unwrap();
}
