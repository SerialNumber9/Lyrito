use regex::Regex;
use serde_json::{json, Value};
use std::{io::Read, time::Duration};

fn source(url: &str) -> Result<(String, String, String), String> {
    let re = Regex::new(r"^https://github\.com/([\w.-]+/[\w.-]+)/tree/([0-9a-f]{40})/([\w./-]+)$")
        .unwrap();
    let c = re.captures(url).ok_or("Invalid source")?;
    if url.split('/').any(|p| matches!(p, "." | "..")) {
        return Err("Invalid source".into());
    }
    Ok((c[1].into(), c[2].into(), c[3].into()))
}

#[tauri::command]
pub async fn upstream_readme(url: String, open: bool, root: bool) -> Result<Value, String> {
    let (repo, rev, path) = source(&url)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        if open {
            let page = if root {
                format!("https://github.com/{repo}/tree/{rev}")
            } else {
                url
            };
            webbrowser::open(&format!("{page}#readme")).map_err(|e| e.to_string())?;
            return Ok(Value::Null);
        }
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| e.to_string())?;
        let path = if root {
            String::new()
        } else {
            format!("{path}/")
        };
        let response = client
            .get(format!(
                "https://raw.githubusercontent.com/{repo}/{rev}/{path}README.md"
            ))
            .send()
            .and_then(|v| v.error_for_status())
            .map_err(|e| e.to_string())?;
        let mut body = String::new();
        response
            .take(524289)
            .read_to_string(&mut body)
            .map_err(|e| e.to_string())?;
        if body.len() > 524288 {
            return Err("README too large".into());
        }
        Ok(json!(body))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[test]
fn pinned_sources_only() {
    let url = format!("https://github.com/a/b/tree/{}/tools/foo", "a".repeat(40));
    assert!(source(&url).is_ok());
    assert!(source(&url.replace("github.com", "other.com")).is_err());
    assert!(source(&url.replace("tools", "..")).is_err());
}
