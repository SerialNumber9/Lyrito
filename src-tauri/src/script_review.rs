use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Review {
    repo_url: String,
    version_digest: String,
    scripts: Vec<String>,
    permissions: String,
    pub(crate) risk: String,
    reviewer: String,
}

pub(crate) fn reviews() -> &'static [Review] {
    static REVIEWS: OnceLock<Vec<Review>> = OnceLock::new();
    REVIEWS.get_or_init(|| {
        serde_json::from_str(include_str!("../../registry/script_reviews.json"))
            .expect("Invalid bundled script review file")
    })
}

pub(crate) fn find<'a>(entries: &'a [Review], url: &str, digest: &str) -> Option<&'a Review> {
    let mut hits = entries
        .iter()
        .filter(|r| r.repo_url == url && r.version_digest == digest);
    let r = hits.next()?;
    if hits.next().is_some()
        || r.scripts.is_empty()
        || r.permissions.trim().is_empty()
        || r.reviewer.trim().is_empty()
        || !matches!(r.risk.as_str(), "low" | "sensitive")
        || url.contains("..")
        || !regex::Regex::new(r"^https://github\.com/[\w.-]+/[\w.-]+/tree/[a-f0-9]{40}/[\w./-]+$")
            .unwrap()
            .is_match(url)
        || !regex::Regex::new("^[a-f0-9]{64}$")
            .unwrap()
            .is_match(digest)
    {
        return None;
    }
    Some(r)
}

pub fn notice(url: &str, digest: &str) -> Option<Review> {
    find(reviews(), url, digest).cloned()
}

pub fn check(
    url: &str,
    digest: &str,
    manifest: &str,
    extras: &BTreeMap<String, String>,
) -> Result<(), String> {
    validate(reviews(), url, digest, manifest, extras)
}

pub(crate) fn validate(
    entries: &[Review],
    url: &str,
    digest: &str,
    manifest: &str,
    extras: &BTreeMap<String, String>,
) -> Result<(), String> {
    let mut scripts = vec![];
    let mut seen = std::collections::HashSet::from(["skill.md".to_string()]);
    for (name, body) in extras {
        if !seen.insert(name.to_lowercase())
            || name.contains(['\\', ':'])
            || name.chars().any(|c| c.is_ascii_control())
            || name
                .split('/')
                .any(|p| p.is_empty() || p.ends_with([' ', '.']) || p.starts_with('.'))
            || body.contains("\n--- FILE: ")
        {
            return Err("Unsafe Skill attachment".into());
        }
        if matches!(name.as_str(), "LICENSE" | "agents/openai.yaml")
            || name.ends_with(".md")
            || name.ends_with(".txt")
        {
            continue;
        }
        static SCRIPT: OnceLock<regex::Regex> = OnceLock::new();
        if body.trim().is_empty()
            || !SCRIPT
                .get_or_init(|| {
                    regex::Regex::new(
                        r"^(?:[a-zA-Z0-9_-]+/)*[a-zA-Z0-9_-]+\.(?:py|js|ts|mjs|cjs|sh|ps1)$",
                    )
                    .unwrap()
                })
                .is_match(name)
        {
            return Err("Unsupported Skill attachment".into());
        }
        scripts.push(name.clone());
    }
    if !scripts.is_empty()
        && !find(entries, url, digest).is_some_and(|r| {
            r.scripts == scripts
                && !manifest.contains("\n--- FILE: ")
                && (r.risk == "low" || manifest.contains(&r.permissions))
        })
    {
        return Err("Skill scripts require version-specific agent review and disclosure".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_approved_scripts_with_matching_disclosure() {
        let url = format!("https://github.com/a/b/tree/{}/demo", "a".repeat(40));
        let digest = "b".repeat(64);
        let files = BTreeMap::from([("tools/sort.py".into(), "print(1)".into())]);
        let mut entry = Review {
            repo_url: url.clone(),
            version_digest: digest.clone(),
            scripts: vec!["tools/sort.py".into()],
            risk: "low".into(),
            permissions: "Upload selected photos to example.org for tagging".into(),
            reviewer: "test".into(),
        };
        assert!(validate(&[], &url, &digest, "demo", &files).is_err());
        assert!(validate(&[entry.clone()], &url, &digest, "demo", &files).is_ok());
        assert!(validate(&[entry.clone()], &url, &"c".repeat(64), "demo", &files).is_err());
        assert!(validate(
            &[entry.clone()],
            &url.replace("/a/", "/x/"),
            &digest,
            "demo",
            &files
        )
        .is_err());
        entry.risk = "sensitive".into();
        assert!(validate(&[entry.clone()], &url, &digest, "demo", &files).is_err());
        assert!(validate(&[entry.clone()], &url, &digest, &entry.permissions, &files).is_ok());
        entry.scripts.clear();
        assert!(validate(&[entry.clone()], &url, &digest, &entry.permissions, &files).is_err());
        assert!(validate(
            &[],
            &url,
            &digest,
            "demo",
            &BTreeMap::from([("bad.zip".into(), "x".into())])
        )
        .is_err());
    }
}
