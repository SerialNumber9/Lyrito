//! Advisory manifest checks. Never grant installation or security approval.
use serde_json::Value;

pub fn issues(kind: &str, raw: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut check = |ok: bool, k: &str| {
        if !ok {
            errors.push(k.to_string())
        }
    };
    if kind == "skill_md" {
        let mut lines = raw.trim_start_matches('\u{feff}').lines();
        if lines.next().map(str::trim_end) != Some("---") {
            return vec!["frontmatter".into()];
        }
        let mut head = String::new();
        loop {
            match lines.next() {
                Some(line) if line.trim_end() == "---" => break,
                Some(line) => {
                    head.push_str(line);
                    head.push('\n');
                }
                None => return vec!["frontmatter".into()],
            }
        }
        let Ok(doc) = serde_yaml::from_str::<Value>(&head) else {
            return vec!["YAML".into()];
        };
        let name = doc["name"].as_str().unwrap_or("");
        check(
            (1..=64).contains(&name.len())
                && !name.starts_with('-')
                && !name.ends_with('-')
                && !name.contains("--")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "name",
        );
        check(
            doc["description"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 1024),
            "description",
        );
        if let Some(v) = doc.get("compatibility") {
            check(
                v.as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 500),
                "compatibility",
            )
        }
        if let Some(v) = doc.get("metadata") {
            check(
                v.as_object()
                    .is_some_and(|m| m.values().all(Value::is_string)),
                "metadata",
            )
        }
    } else {
        let Ok(v) = serde_json::from_str::<Value>(raw) else {
            return vec!["JSON".into()];
        };
        let text = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
        match kind {
            "agent_plugin_v1" => {
                check(text(&v["name"]), "name");
                check(text(&v["description"]), "description");
            }
            "dsh_bundle" => {
                check(text(&v["name"]), "name");
                check(
                    v.pointer("/dsh/bundle/patch").is_some_and(|p| {
                        text(p)
                            || p.as_array()
                                .is_some_and(|a| !a.is_empty() && a.iter().all(text))
                    }),
                    "dsh.bundle.patch",
                );
            }
            "mcp_json" => check(
                v["mcpServers"].as_object().is_some_and(|m| {
                    !m.is_empty()
                        && m.iter().all(|(k, s)| {
                            !k.trim().is_empty()
                                && (text(&s["command"]) ^ text(&s["url"]))
                                && s.get("args").is_none_or(|a| {
                                    a.as_array().is_some_and(|a| a.iter().all(Value::is_string))
                                })
                        })
                }),
                "mcpServers",
            ),
            _ => check(false, "format"),
        }
    }
    errors
}
#[test]
fn manifest_checks() {
    assert!(issues(
        "skill_md",
        "---\r\nname: my-tool\r\ndescription: |\r\n  some text\r\n---\r\n"
    )
    .is_empty());
    assert_eq!(
        issues(
            "skill_md",
            "---\nname: bad--name\nmetadata: {version: 1}\n---"
        ),
        ["name", "description", "metadata"]
    );
    assert_eq!(issues("skill_md", "---\nname: a"), ["frontmatter"]);
    assert!(!issues(
        "mcp_json",
        r#"{"mcpServers":{"a":{"url":"x","command":"y"}}}"#
    )
    .is_empty());
    assert_eq!(issues("agent_plugin_v1", "{}").len(), 2);
    assert_eq!(
        issues("dsh_bundle", r#"{"name":"demo"}"#),
        ["dsh.bundle.patch"]
    );
}
