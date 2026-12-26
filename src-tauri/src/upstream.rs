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

// User-initiated only. Compare the extension subtree, not unrelated repo commits.
fn comparison(data: &Value) -> Result<Value, String> {
    let repo = &data["data"]["repository"];
    let base = repo["base"]["oid"].as_str().ok_or("Missing indexed path")?;
    let current = repo["current"]["oid"]
        .as_str()
        .ok_or("Upstream path unavailable")?;
    Ok(
        json!({"changed":base!=current,"last_commit":repo["defaultBranchRef"]["target"]["committedDate"]}),
    )
}
#[tauri::command]
pub async fn check_revision(url: String) -> Result<Value, String> {
    let (repo, rev, path) = source(&url)?;
    tauri::async_runtime::spawn_blocking(move || {
 let (owner,name)=repo.split_once('/').ok_or("Invalid repo")?;
 let gh=which::which("gh").map_err(|_|"GitHub CLI unavailable")?;
 let mut cmd=std::process::Command::new(gh);
 #[cfg(windows)]{
 use std::os::windows::process::CommandExt;
 cmd.creation_flags(0x08000000);
 }
 let output=cmd.args(["api","--hostname","github.com","graphql","-f",
 "query=query($owner:String!,$name:String!,$pin:String!,$tip:String!){repository(owner:$owner,name:$name){base:object(expression:$pin){oid} current:object(expression:$tip){oid} defaultBranchRef{target{...on Commit{committedDate}}}}}",
 "-f",&format!("owner={owner}"),"-f",&format!("name={name}"),"-f",&format!("pin={rev}:{path}"),"-f",&format!("tip=HEAD:{path}")])
 .env("GH_PROMPT_DISABLED","1").stdin(std::process::Stdio::null()).output().map_err(|_|"GitHub CLI unavailable")?;
 if !output.status.success(){return Err("GitHub query failed".into())}
 comparison(&serde_json::from_slice(&output.stdout).map_err(|_|"Invalid GitHub response")?)
 }).await.map_err(|e|e.to_string())?
}
#[test]
fn check_subtree() {
    for (tip, expected) in [("a", false), ("b", true)] {
        let v = json!({"data":{"repository":{"base":{"oid":"a"},"current":{"oid":tip}}}});
        assert_eq!(comparison(&v).unwrap()["changed"], expected);
    }
    assert!(comparison(&json!({})).is_err());
}
