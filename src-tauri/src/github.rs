use reqwest::Client;
use serde_json::{json, Value};
use std::{sync::Mutex, time::Duration};

const CLIENT: &str = match option_env!("LYRITO_GITHUB_CLIENT_ID") {
    Some(id) => id,
    None => "Iv23liJVSEqRXMyV2KM7",
};
static SESSION: Mutex<(u64, Option<String>, Option<String>)> = Mutex::new((0, None, None));
type Result<T> = std::result::Result<T, String>;

fn http() -> Result<Client> {
    Client::builder()
        .user_agent("Lyrito")
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "network".into())
}

async fn oauth(path: &str, fields: &[(&str, &str)]) -> Result<Value> {
    http()?
        .post(format!("https://github.com/login/{}", path))
        .header("Accept", "application/json")
        .form(fields)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "network")?
        .json()
        .await
        .map_err(|_| "network".into())
}

#[tauri::command]
pub fn github_logout() {
    let mut state = SESSION.lock().unwrap();
    *state = (state.0 + 1, None, None);
}

#[tauri::command]
pub async fn github_begin() -> Result<Value> {
    if CLIENT.is_empty() {
        return Err("configuration".into());
    }
    github_logout();
    let id = SESSION.lock().unwrap().0;
    let data = oauth("device/code", &[("client_id", CLIENT)]).await?;
    let code = data["device_code"].as_str().ok_or("configuration")?;
    let mut state = SESSION.lock().unwrap();
    if state.0 != id {
        return Err("cancelled".into());
    }
    state.1 = Some(code.into());
    Ok(
        json!({"id":id,"code":data["user_code"],"interval":data["interval"],"expires":data["expires_in"]}),
    )
}

#[tauri::command]
pub fn github_open(project: bool) -> Result<()> {
    webbrowser::open(if project {
        "https://github.com/SerialNumber9/Lyrito"
    } else {
        "https://github.com/login/device"
    })
    .map_err(|_| "browser".into())
}

#[tauri::command]
pub async fn github_poll(id: u64) -> Result<Value> {
    let code = {
        let state = SESSION.lock().unwrap();
        if state.0 != id {
            return Err("cancelled".into());
        }
        state.1.clone().ok_or("expired")?
    };
    let data = oauth(
        "oauth/access_token",
        &[
            ("client_id", CLIENT),
            ("device_code", &code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ],
    )
    .await?;
    match data["error"].as_str() {
        Some("authorization_pending") => return Ok(json!({})),
        Some("slow_down") => return Ok(json!({"slow":true})),
        Some(_) => return Err("expired".into()),
        None => (),
    }
    let token = data["access_token"].as_str().ok_or("expired")?;
    let user: Value = http()?
        .get("https://api.github.com/user")
        .bearer_auth(token)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "network")?
        .json()
        .await
        .map_err(|_| "network")?;
    let login = user["login"].as_str().ok_or("expired")?;
    let mut state = SESSION.lock().unwrap();
    if state.0 != id {
        return Err("cancelled".into());
    }
    *state = (id, None, Some(token.into()));
    Ok(json!({"login":login}))
}

fn token() -> Result<String> {
    SESSION.lock().unwrap().2.clone().ok_or("expired".into())
}

fn status(r: reqwest::Response) -> Result<reqwest::Response> {
    if r.status() == 401 {
        return Err("expired".into());
    }
    if !r.status().is_success() {
        return Err("permission".into());
    }
    Ok(r)
}

#[tauri::command]
pub async fn github_star() -> Result<()> {
    status(
        http()?
            .put("https://api.github.com/user/starred/SerialNumber9/Lyrito")
            .bearer_auth(token()?)
            .header("Content-Length", 0)
            .send()
            .await
            .map_err(|_| "network")?,
    )?;
    Ok(())
}

fn review(slug: &str, digest: &str, stars: u8, text: &str) -> Result<String> {
    if slug.is_empty()
        || slug.len() > 256
        || !slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || !(1..=5).contains(&stars)
        || text.chars().count() > 280
        || text.chars().any(char::is_control)
    {
        return Err("invalid".into());
    }
    let mut body = format!("Lyrito/v1 {slug} {digest} {stars}");
    if !text.trim().is_empty() {
        body.push_str("\n\n    ");
        body.push_str(text.trim())
    }
    Ok(body)
}

#[tauri::command]
pub async fn github_review(slug: String, digest: String, stars: u8, text: String) -> Result<()> {
    let body = review(&slug, &digest, stars, &text)?;
    post_comment("D_kwDOWc5-Nc4Asaba", body, token()?).await
}

fn repository(url: &str) -> Result<String> {
    let (owner, name) = url
        .trim()
        .strip_prefix("https://github.com/")
        .and_then(|s| s.strip_suffix('/').unwrap_or(s).split_once('/'))
        .ok_or("invalid")?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    if owner.is_empty()
        || owner.len() > 39
        || owner.starts_with('-')
        || owner.ends_with('-')
        || owner.contains("--")
        || !owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || matches!(name, "" | "." | "..")
        || name.len() > 100
        || name.to_ascii_lowercase().ends_with(".git")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err("invalid".into());
    }
    Ok(format!("{owner}/{name}"))
}

#[tauri::command]
pub async fn github_recommend(url: String, self_submission: bool) -> Result<()> {
    let auth = token()?;
    let repo = repository(&url)?;
    // Verify public visibility without account credentials.
    let res = http()?
        .get(format!("https://api.github.com/repos/{repo}"))
        .send()
        .await
        .map_err(|_| "network")?;
    if res.status() == 404 || res.status().is_redirection() {
        return Err("unavailable".into());
    }
    let data: Value = res
        .error_for_status()
        .map_err(|_| "network")?
        .json()
        .await
        .map_err(|_| "network")?;
    if data["private"] != false || token()? != auth {
        return Err("unavailable".into());
    }
    post_comment(
        "D_kwDOWc5-Nc4AsaqJ",
        recommendation_body(&repo, self_submission),
        auth,
    )
    .await
}

fn recommendation_body(repo: &str, self_submission: bool) -> String {
    let mut body = format!("Lyrito/recommend-v1 https://github.com/{repo}");
    if self_submission {
        body.push_str("\n\n开发者自荐 / Developer submission");
    }
    body
}

#[test]
fn distinguish_developer_submissions() {
    let base = "Lyrito/recommend-v1 https://github.com/org/tool";
    assert_eq!(recommendation_body("org/tool", false), base);
    let author = recommendation_body("org/tool", true);
    assert_eq!(author.lines().next(), Some(base));
    assert!(author.contains("Developer submission"));
}

#[test]
fn validate_recommendation() {
    assert_eq!(
        repository(" https://github.com/Org/test.git/ ").unwrap(),
        "Org/test"
    );
    for path in [
        "https://github.com/a/..",
        "https://github.com/a/b?secret",
        "https://github.com/a/b/issues",
        "https://example.com/a/b",
        "https://github.com/a/b\nfoo",
    ] {
        assert!(repository(path).is_err());
    }
}

async fn post_comment(thread: &str, body: String, auth: String) -> Result<()> {
    let response=status(http()?.post("https://api.github.com/graphql").bearer_auth(auth)
        .json(&json!({"query":r#"mutation($thread:ID!,$body:String!){addDiscussionComment(input:{discussionId:$thread,body:$body}){comment{id}}}"#,
        "variables":{"body":body,"thread":thread}})).send().await.map_err(|_|"network")?)?;
    let data: Value = response.json().await.map_err(|_| "network")?;
    data["data"]["addDiscussionComment"]["comment"]["id"]
        .as_str()
        .map(|_| ())
        .ok_or("permission".into())
}

#[tauri::command]
pub async fn github_ratings() -> Result<Value> {
    let mut r = status(
        http()?
            .get(
                "https://raw.githubusercontent.com/SerialNumber9/Lyrito-Registry/main/ratings.json",
            )
            .send()
            .await
            .map_err(|_| "network")?,
    )?;
    let mut bytes = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| "network")? {
        if bytes.len() + chunk.len() > 8_388_608 {
            return Err("size".into());
        }
        bytes.extend_from_slice(&chunk)
    }
    serde_json::from_slice(&bytes).map_err(|_| "invalid".into())
}

#[test]
fn review_format() {
    let d = "a".repeat(64);
    assert_eq!(
        review("x", &d, 4, " 好 ").unwrap(),
        format!("Lyrito/v1 x {d} 4\n\n    好")
    );
    assert!(review("x", &d, 6, "").is_err());
    assert!(review("x", &d, 1, "\n").is_err());
    assert!(review("x", "bad", 1, "").is_err());
}
