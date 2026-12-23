use serde_json::Value;
use std::collections::BTreeMap;

fn endpoint(body: &Value) -> Option<&serde_json::Map<String, Value>> {
    let servers = body.get("mcpServers")?.as_object()?;
    if servers.len() != 1 {
        return None;
    }
    servers.values().next()?.as_object()
}

fn https(s: &serde_json::Map<String, Value>) -> bool {
    s.get("url")
        .and_then(Value::as_str)
        .is_some_and(|u| u.starts_with("https://") && u.len() > 8)
}
fn doc(k: &str) -> bool {
    if k.split('/').any(|part| part.starts_with('.')) {
        return false;
    }
    matches!(k, "LICENSE" | "agents/openai.yaml") || k.ends_with(".txt") || k.ends_with(".md")
}

pub fn classify(
    fmt: &str,
    url: &str,
    digest: &str,
    raw: &str,
    manifest: &str,
    status: &str,
    reverify: bool,
) -> &'static str {
    classify_with_reviews(
        fmt,
        url,
        digest,
        raw,
        manifest,
        status,
        reverify,
        crate::script_review::reviews(),
    )
}
#[allow(clippy::too_many_arguments)]
fn classify_with_reviews(
    fmt: &str,
    url: &str,
    digest: &str,
    raw: &str,
    manifest: &str,
    status: &str,
    reverify: bool,
    reviews: &[crate::script_review::Review],
) -> &'static str {
    let (warn, block) = match fmt {
        "skill_md" => ("S3-WARN-REVIEW", "S4-BLOCK-REJECT"),
        "agent_plugin_v1" => ("P3-WARN-REVIEW", "P4-BLOCK-REJECT"),
        "mcp_json" => ("M3-WARN-REVIEW", "M4-BLOCK-REJECT"),
        _ => return "",
    };
    if status == "BLOCK" {
        return block;
    }
    if status != "PASS" || reverify || raw.trim().is_empty() {
        return warn;
    }
    let Ok(mut meta) = serde_json::from_str::<serde_json::Map<String, Value>>(manifest) else {
        return warn;
    };
    let extras: BTreeMap<String, String> = match meta.remove("_extra_files") {
        None => BTreeMap::new(),
        Some(v) => match serde_json::from_value(v) {
            Ok(e) => e,
            Err(_) => return warn,
        },
    };
    if fmt == "skill_md" {
        if crate::script_review::validate(reviews, url, digest, raw, &extras).is_err() {
            return warn;
        }
        if extras.keys().all(|k| doc(k)) {
            return "S0-VERIFIED-CLEAN";
        }
        return match crate::script_review::find(reviews, url, digest).map(|r| r.risk.as_str()) {
            Some("low") => "S1-SCRIPT-LOW",
            Some("sensitive") => "S2-SCRIPT-SENSITIVE",
            _ => warn,
        };
    }
    let Ok(body) = serde_json::from_str::<Value>(raw) else {
        return warn;
    };
    if fmt == "agent_plugin_v1" {
        let Some(obj) = body.as_object() else {
            return warn;
        };
        let sensitive = "P2-PLUGIN-SENSITIVE-RUNTIME";
        if obj.keys().any(|k| {
            matches!(
                k.as_str(),
                "hooks" | "permissions" | "env" | "command" | "scripts" | "headers" | "credentials"
            )
        }) {
            return sensitive;
        }
        if !body["name"].as_str().is_some_and(|n| !n.is_empty())
            || obj.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "$schema"
                        | "name"
                        | "version"
                        | "description"
                        | "author"
                        | "homepage"
                        | "repository"
                        | "license"
                        | "keywords"
                )
            })
            || extras.keys().any(|k| k != "mcp.json" && !doc(k))
        {
            return warn;
        }
        let Some(mcp) = extras.get("mcp.json") else {
            return "P0-MANIFEST-DOCS-ONLY";
        };
        let Ok(m) = serde_json::from_str::<Value>(mcp) else {
            return warn;
        };
        let Some(s) = endpoint(&m) else { return warn };
        if s.keys()
            .any(|k| matches!(k.as_str(), "env" | "headers" | "command" | "credentials"))
        {
            return sensitive;
        }
        if https(s) && s.keys().all(|k| matches!(k.as_str(), "type" | "url")) {
            return "P1-PLUGIN-LOW-RUNTIME";
        }
        return warn;
    }
    let Some(s) = endpoint(&body) else {
        return warn;
    };
    if s.contains_key("url") {
        return if https(s) && !s.contains_key("command") {
            "M0-REMOTE-HTTPS"
        } else {
            warn
        };
    }
    let sep = match s.get("command").and_then(Value::as_str) {
        Some("npx") => "@",
        Some("uvx") => "==",
        _ => return warn,
    };
    let Some(pkg) = s
        .get("args")
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter()
                .find(|v| !matches!(v.as_str(), Some("-y" | "--yes")))
        })
        .and_then(Value::as_str)
    else {
        return warn;
    };
    if !regex::Regex::new(r"^(?:@[\w.-]+/)?[\w.-]+(?:(?:@|==)[\w.*^~-]+)?$")
        .unwrap()
        .is_match(pkg)
    {
        return warn;
    }
    if pkg.rsplit_once(sep).is_some_and(|(_, v)| {
        regex::Regex::new(r"^[0-9]+\.[0-9]+\.[0-9]+$")
            .unwrap()
            .is_match(v)
    }) {
        "M1-STDIO-PINNED"
    } else {
        "M2-STDIO-UNPINNED"
    }
}

#[test]
fn shared_cases() {
    use serde_json::json;
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../tests/security_tiers.json")).unwrap();
    let url = format!(
        "https://github.com/demo/project/tree/{}/demo",
        "a".repeat(40)
    );
    let digest = "b".repeat(64);
    for x in cases {
        let reviews: Vec<crate::script_review::Review> = if x["risk"].is_null() {
            vec![]
        } else {
            serde_json::from_value(json!([{"repo_url":url,"version_digest":digest,"reviewer":"test","permissions":"read data","risk":x["risk"],"scripts":["check.py"]}])).unwrap()
        };
        let tier = classify_with_reviews(
            x["format_type"].as_str().unwrap(),
            &url,
            &digest,
            x["raw"].as_str().unwrap(),
            &json!({"_extra_files":x["extras"]}).to_string(),
            x["security_status"].as_str().unwrap(),
            x["needs_reverify"].as_bool().unwrap(),
            &reviews,
        );
        assert_eq!(tier, x["security_tier"], "{x}");
    }
}
