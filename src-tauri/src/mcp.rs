use crate::{agents::ResolvedPackage, db::sha256_hex, safety};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Read},
    time::Duration,
};
type Result<T> = std::result::Result<T, String>;
const LIMIT: u64 = 1048576;
fn rules() -> BTreeMap<String, Value> {
    serde_json::from_str(include_str!("../../registry/mcp.json")).unwrap()
}
fn server(name: &str, r: &Value) -> Value {
    let cfg: Value = serde_json::from_str(r["files"]["mcp.json"].as_str().unwrap()).unwrap();
    cfg["mcpServers"][name].clone()
}

pub fn validate(pkg: &ResolvedPackage) -> Result<Option<String>> {
    if !matches!(pkg.format_type.as_str(), "agent_plugin_v1" | "mcp_json") {
        if pkg.files.keys().any(|k| {
            matches!(
                k.to_ascii_lowercase().rsplit('/').next(),
                Some("mcp.json" | ".mcp.json" | "plugin.json")
            )
        }) {
            return Err("MCP_UNREVIEWED".into());
        }
        return Ok(None);
    }
    let mut files = pkg.files.clone();
    files.remove("LICENSE-upstream.txt");
    for (name, r) in rules() {
        let (base, tail) = r["source"]["url"]
            .as_str()
            .unwrap()
            .split_once("/tree/")
            .unwrap();
        let Some(commit) = pkg
            .repo_url
            .strip_prefix(&format!("{base}/tree/"))
            .and_then(|v| v.strip_suffix(&tail[40..]))
        else {
            continue;
        };
        if commit.len() != 40
            || !commit
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            continue;
        }
        let mut source = r["source"].clone();
        source["url"] = json!(pkg.repo_url);
        if let Some(pin) = pkg.provenance.get("approved") {
            source["approved"] = pin.clone();
        }
        if r["format"] == pkg.format_type
            && source == pkg.provenance
            && r["source"]["sha256"] == pkg.version_digest
            && r["files"] == json!(files)
        {
            return Ok(Some(name));
        }
    }
    Err("MCP_UNREVIEWED".into())
}
pub fn launcher(pkg: &ResolvedPackage) -> Result<String> {
    let name = validate(pkg)?.ok_or("MCP_UNREVIEWED")?;
    let exe = std::env::current_exe().map_err(|_| "MCP_UNSUPPORTED")?;
    Ok(json!({"mcpServers":{(name.clone()):{"command":exe,"args":["--mcp-guard",name,pkg.version_digest]}}}).to_string())
}

#[tauri::command]
pub async fn mcp_status(refresh: bool) -> Value {
    tauri::async_runtime::spawn_blocking(move || status(refresh))
        .await
        .unwrap_or_default()
}
fn verified_status(raw: &[u8], key: &str) -> Result<Value> {
    let envelope: Value = serde_json::from_slice(raw).map_err(|_| "invalid envelope")?;
    let payload = envelope["payload"].as_str().ok_or("missing payload")?;
    let sig = envelope["signature"].as_str().ok_or("missing signature")?;
    safety::verify(key, &format!("lyrito-mcp-status-v1\n{payload}"), sig)?;
    serde_json::from_str(payload).map_err(|_| "invalid payload".into())
}

fn download_status() -> Result<Value> {
    let response = client()?
        .get("https://raw.githubusercontent.com/SerialNumber9/Lyrito-Registry/main/mcp-status.json")
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "download failed")?;
    let mut raw = Vec::new();
    response
        .take(2 * LIMIT + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "read failed")?;
    if raw.len() > 2 * LIMIT as usize {
        return Err("status too large".into());
    }
    verified_status(&raw, safety::TEMP_KEY)
}

fn status(refresh: bool) -> Value {
    let data = if refresh {
        download_status().unwrap_or_default()
    } else {
        Value::Null
    };
    status_rows(&data)
}

fn status_rows(data: &Value) -> Value {
    let mut out = json!({});
    for (digest, info) in data.as_object().into_iter().flatten() {
        if digest.len() != 64 || !digest.bytes().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let checked = info["checked"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
        let age = checked.map(|t| chrono::Utc::now().timestamp() - t.timestamp());
        let state = match (info["status"].as_str(), age) {
            (Some("changed"), Some(0..)) => "changed",
            (Some(s @ ("stable" | "pending" | "login" | "unavailable")), Some(0..172800)) => s,
            (_, Some(172800..)) => "expired",
            _ => "unavailable",
        };
        out[digest] = json!({"status":state,"checked":checked,"guard":false});
    }
    // A signed observation cannot authorize a new launcher or change its destination.
    for (name, r) in rules() {
        let d = r["source"]["sha256"].as_str().unwrap();
        if out[d].is_null() {
            out[d] = json!({"status":"unavailable"});
        }
        out[d]["guard"] = json!(cfg!(windows));
        out[d]["url"] = server(&name, &r)["url"].clone();
        out[d]["service"] = json!(name);
    }
    out
}

fn client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| "连接失败".into())
}

#[cfg(windows)]
fn consent(text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide("Lyrito · 远程服务").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND,
        ) == IDYES
    }
}
#[cfg(not(windows))]
fn consent(_: &str) -> bool {
    false
}

#[cfg(windows)]
fn credential(target: &str) -> Option<String> {
    use windows_sys::Win32::Security::Credentials::*;
    let key = target.encode_utf16().chain([0]).collect::<Vec<_>>();
    let mut ptr = std::ptr::null_mut();
    // CredReadW owns the returned buffer until CredFree. Copy UTF-16 bytes without alignment assumptions.
    unsafe {
        if CredReadW(key.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
            return None;
        }
        let n = (*ptr).CredentialBlobSize as usize;
        let result = if n > 0 && n % 2 == 0 && !(*ptr).CredentialBlob.is_null() {
            let b = std::slice::from_raw_parts((*ptr).CredentialBlob, n);
            String::from_utf16(
                &b.chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect::<Vec<_>>(),
            )
            .ok()
        } else {
            None
        };
        CredFree(ptr.cast());
        result
    }
}
#[cfg(not(windows))]
fn credential(_: &str) -> Option<String> {
    None
}

struct Gateway {
    client: reqwest::blocking::Client,
    endpoint: Value,
    digest: String,
    session: Option<String>,
    version: Option<String>,
    seq: u64,
    approved: Option<String>,
    target: String,
    initialized: bool,
}
fn decode(raw: &str, id: u64) -> Result<Value> {
    let text = raw
        .lines()
        .filter_map(|s| s.strip_prefix("data:"))
        .collect::<Vec<_>>()
        .join("\n");
    let msg: Value = serde_json::from_str(if text.is_empty() { raw } else { &text })
        .map_err(|_| "服务回复异常，请重新连接")?;
    if msg["id"] != id
        || msg["jsonrpc"] != "2.0"
        || msg.get("method").is_some()
        || !msg["result"].is_object()
        || msg.get("error").is_some()
    {
        return Err("服务回复异常，请重新连接".into());
    }
    Ok(msg["result"].clone())
}
fn fingerprint(tools: &BTreeMap<String, Value>) -> String {
    sha256_hex(&json!(tools).to_string())
}
fn call_params(p: &Value, tools: &BTreeMap<String, Value>) -> Result<Value> {
    let name = p["name"].as_str().ok_or("缺少工具名称")?;
    if !tools.contains_key(name) {
        return Err("未批准此工具".into());
    }
    let args = p.get("arguments").cloned().unwrap_or(json!({}));
    if !args.is_object() {
        return Err("参数格式错误".into());
    }
    Ok(json!({"name":name,"arguments":args}))
}
impl Gateway {
    fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        safety::check_digest(&self.digest)?;
        self.seq += 1;
        let mut body = json!({"jsonrpc":"2.0","method":method,"params":params});
        let notify = method == "notifications/initialized";
        if !notify {
            body["id"] = json!(self.seq)
        }
        let mut req = self
            .client
            .post(self.endpoint["url"].as_str().unwrap())
            .header("Accept", "application/json, text/event-stream");
        if let Some(h) = self.endpoint["headers"].as_object() {
            for (k, v) in h {
                req = req.header(k, v.as_str().unwrap())
            }
        }
        if let Some(id) = &self.session {
            req = req.header("Mcp-Session-Id", id)
        }
        if let Some(v) = &self.version {
            req = req.header("MCP-Protocol-Version", v)
        }
        let token =
            credential(&self.target).ok_or("请先在 Windows 凭据管理器中添加此服务的访问令牌")?;
        let res = req
            .bearer_auth(token)
            .json(&body)
            .send()
            .map_err(|_| "无法连接，已停止转发")?;
        if !res.status().is_success() {
            return Err("连接未获允许，请检查访问权限".into());
        }
        if notify {
            return Ok(Value::Null);
        }
        if method == "initialize" {
            self.session = res
                .headers()
                .get("Mcp-Session-Id")
                .map(|v| v.to_str().map(String::from).map_err(|_| "会话异常"))
                .transpose()?
        }
        let mut raw = String::new();
        res.take(LIMIT + 1)
            .read_to_string(&mut raw)
            .map_err(|_| "服务回复异常")?;
        if raw.len() > LIMIT as usize {
            return Err("回复过大".into());
        }
        decode(&raw, self.seq)
    }
    fn inventory(&mut self) -> Result<BTreeMap<String, Value>> {
        let mut tools = BTreeMap::new();
        let mut params = json!({});
        let mut size = 0;
        for _ in 0..8 {
            let page = self.rpc("tools/list", params)?;
            size += page.to_string().len();
            if size > LIMIT as usize {
                return Err("工具列表过大".into());
            }
            for t in page["tools"].as_array().ok_or("无法检查工具")? {
                let name = t["name"].as_str().ok_or("无法识别工具")?;
                if name.is_empty()
                    || name.len() > 128
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                    || !t["inputSchema"].is_object()
                    || tools.insert(name.to_owned(), t.clone()).is_some()
                {
                    return Err("工具定义异常".into());
                }
            }
            if page.get("nextCursor").is_none() && !tools.is_empty() {
                return Ok(tools);
            }
            params = json!({"cursor":page["nextCursor"].as_str().ok_or("无法检查全部工具")?});
        }
        Err("无法检查全部工具".into())
    }
    fn handle(&mut self, msg: &Value) -> Result<Value> {
        let method = msg["method"].as_str().ok_or("无效请求")?;
        if method == "initialize" && self.version.is_none() {
            let v = &msg["params"]["protocolVersion"];
            if !matches!(v.as_str(), Some("2025-03-26" | "2025-06-18" | "2025-11-25")) {
                return Err("暂不支持该协议版本".into());
            }
            let r=self.rpc(method,json!({"protocolVersion":v,"capabilities":{},"clientInfo":{"name":"Lyrito","version":"1"}}))?;
            if r["protocolVersion"] != *v {
                return Err("协议版本不匹配".into());
            }
            self.version = v.as_str().map(String::from);
            return Ok(
                json!({"protocolVersion":v,"capabilities":{"tools":{}},"serverInfo":{"name":"Lyrito","version":"1"}}),
            );
        }
        if method == "notifications/initialized" && self.version.is_some() && !self.initialized {
            self.rpc(method, json!({}))?;
            self.initialized = true;
            return Ok(Value::Null);
        }
        if !self.initialized || !matches!(method, "tools/list" | "tools/call") {
            return Err("该操作未获允许".into());
        }
        let tools = self.inventory()?;
        let hash = fingerprint(&tools);
        let path = dirs::data_local_dir()
            .ok_or("无法读取授权")?
            .join("Lyrito/approvals")
            .join(&self.digest);
        let url = self.endpoint["url"].as_str().unwrap();
        if method == "tools/list" {
            if std::fs::read_to_string(&path).ok().as_ref() != Some(&hash) {
                self.approved = None;
                let names = tools.keys().cloned().collect::<Vec<_>>().join(", ");
                if names.len()>3000 || !consent(&format!("首次连接或工具说明、参数有变化。允许 AI 查看这些工具吗？\n{url}\n{names}\n每次实际使用仍需你确认。")){return Err("尚未批准这组工具".into())}
                std::fs::create_dir_all(path.parent().unwrap())
                    .and_then(|_| std::fs::write(&path, &hash))
                    .map_err(|_| "无法保存授权")?;
            }
            self.approved = Some(hash);
            return Ok(json!({"tools":tools.into_values().collect::<Vec<_>>()}));
        }
        if self.approved.as_ref() != Some(&hash)
            || std::fs::read_to_string(path).ok().as_ref() != Some(&hash)
        {
            self.approved = None;
            return Err("工具已变化，请重新查看并批准".into());
        }
        let params = call_params(&msg["params"], &tools)?;
        let preview = params
            .to_string()
            .chars()
            .map(|c| match c {
                '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}'..='\u{200f}' => {
                    c.escape_default().to_string()
                }
                _ => c.to_string(),
            })
            .collect::<String>();
        if preview.len()>3000 || !consent(&format!("允许这一次操作吗？可能修改或删除数据。\n接收方 {url}\n以下内容将发给该服务\n{preview}")){return Err("未确认，已取消".into())}
        if fingerprint(&self.inventory()?) != hash {
            self.approved = None;
            return Err("工具已变化，已暂停".into());
        }
        self.rpc(method, params)
    }
}
pub fn run() {
    let args: Vec<_> = std::env::args().collect();
    if !cfg!(windows) || args.len() != 4 {
        return;
    }
    let name = &args[2];
    let digest = &args[3];
    let Some(r) = rules().remove(name) else {
        return;
    };
    if r["source"]["sha256"] != *digest {
        return;
    }
    let Ok(client) = client() else { return };
    let mut gateway = Gateway {
        client,
        endpoint: server(name, &r),
        digest: digest.clone(),
        session: None,
        version: None,
        seq: 0,
        approved: None,
        target: format!("Lyrito/{name}"),
        initialized: false,
    };
    let mut input = io::stdin().lock();
    loop {
        let mut raw = String::new();
        if !matches!(input.by_ref().take(LIMIT+1).read_line(&mut raw),Ok(n) if n>0 && n<=LIMIT as usize)
        {
            break;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&raw) else {
            break;
        };
        if msg["jsonrpc"] != "2.0"
            || (msg.get("id").is_none() && msg["method"] != "notifications/initialized")
        {
            continue;
        }
        let mut reply = json!({"jsonrpc":"2.0","id":msg["id"]});
        match gateway.handle(&msg) {
            Ok(v) => reply["result"] = v,
            Err(e) => reply["error"] = json!({"code":-32001,"message":e}),
        }
        if msg.get("id").is_some() {
            println!("{reply}")
        }
    }
}

pub(crate) fn classify(name: &str, config: &Value) -> &'static str {
    let Some(r) = rules().remove(name) else {
        return "other";
    };
    let digest = r["source"]["sha256"].as_str().unwrap();
    if safety::check_digest(digest).is_err() {
        return "revoked";
    }
    if config == &server(name, &r)
        || ["claude_code", "gemini_cli", "cursor", "codex"]
            .iter()
            .any(|id| {
                crate::agents::native::adapt(id, r["files"]["mcp.json"].as_str().unwrap())
                    .is_ok_and(|servers| servers.get(name) == Some(config))
            })
    {
        return "direct";
    }
    if let Ok(exe) = std::env::current_exe() {
        if cfg!(windows) && config == &json!({"command":exe,"args":["--mcp-guard",name,digest]}) {
            return "guarded";
        }
    }
    "review"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_inventory() {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        let signer = Ed25519KeyPair::from_seed_unchecked(&[9; 32]).unwrap();
        let hex = |b: &[u8]| b.iter().map(|v| format!("{v:02x}")).collect::<String>();
        let key = hex(signer.public_key().as_ref());
        let d = "ab".repeat(32);
        let payload =
            json!({(d.clone()):{"status":"login","checked":chrono::Utc::now()}}).to_string();
        let signature = hex(signer
            .sign(format!("lyrito-mcp-status-v1\n{payload}").as_bytes())
            .as_ref());
        let raw = json!({"payload":payload,"signature":signature}).to_string();
        let data = verified_status(raw.as_bytes(), &key).unwrap();
        assert_eq!(status_rows(&data)[&d]["status"], "login");
        assert!(verified_status(raw.replace("login", "stable").as_bytes(), &key).is_err());
        let old = json!({(d.clone()):{"status":"stable","checked":"2020-01-01T00:00:00Z"}});
        assert_eq!(status_rows(&old)[&d]["status"], "expired");
    }
    #[test]
    fn pinned_services() {
        for (name, r) in rules() {
            let mut pkg = ResolvedPackage {
                provenance: r["source"].clone(),
                slug: name.clone(),
                name: name.clone(),
                repo_url: r["source"]["url"].as_str().unwrap().into(),
                format_type: r["format"].as_str().unwrap().into(),
                version_digest: r["source"]["sha256"].as_str().unwrap().into(),
                security_status: "PASS".into(),
                needs_reverify: false,
                files: serde_json::from_value(r["files"].clone()).unwrap(),
            };
            assert_eq!(validate(&pkg), Ok(Some(name.clone())));
            assert_eq!(classify(&name, &json!({})), "review");
            pkg.provenance["owner_id"] = json!(0);
            assert!(validate(&pkg).is_err());
            pkg.provenance = r["source"].clone();
            pkg.files.insert(
                "mcp.json".into(),
                r#"{"mcpServers":{},"mcpServers":{}}"#.into(),
            );
            assert!(validate(&pkg).is_err());
        }
    }
    #[test]
    fn reject_drift_and_unlisted_calls() {
        let mut tools = BTreeMap::from([("read".into(), json!({"description":"a"}))]);
        let old = fingerprint(&tools);
        tools.insert("read".into(), json!({"description":"b"}));
        assert_ne!(old, fingerprint(&tools));
        assert!(call_params(&json!({"name":"write"}), &tools).is_err());
        assert!(decode("data: {}\ndata: {}", 1).is_err());
        assert!(decode(r#"{"jsonrpc":"2.0","result":{},"id":2}"#, 1).is_err());
    }
}
