use lyrito_lib::agents::{audit_package, ResolvedPackage};
use lyrito_lib::db::sha256_hex;
use std::collections::BTreeMap;

#[test]
fn verify_before_writing() {
    let mut pkg = ResolvedPackage {
        slug: "sample".into(),
        name: "Sample".into(),
        repo_url: String::new(),
        format_type: "skill_md".into(),
        version_digest: sha256_hex("hello"),
        security_status: "PASS".into(),
        needs_reverify: false,
        provenance: serde_json::Value::Null,
        files: BTreeMap::from([("SKILL.md".into(), "hello".into())]),
    };
    audit_package(&pkg).unwrap();
    pkg.needs_reverify = true;
    assert!(audit_package(&pkg).is_err());
    pkg.needs_reverify = false;
    for status in ["WARN", "BLOCK", ""] {
        pkg.security_status = status.into();
        assert!(audit_package(&pkg).is_err());
    }
    pkg.security_status = "PASS".into();
    pkg.files.insert("SKILL.md".into(), "changed".into());
    assert!(audit_package(&pkg).is_err());
    pkg.files.insert("SKILL.md".into(), "hello".into());
    for (path, body) in [
        ("../other", "ok"),
        ("NUL.txt", "ok"),
        ("sub/file:stream", "ok"),
        ("skill.md", "ok"),
        ("docs.txt", "matrix-cache.bin"),
        ("docs.txt", "ok"),
    ] {
        pkg.files.insert(path.into(), body.into());
        pkg.version_digest = sha256_hex(&format!("hello\n--- FILE: {path} ---\n{body}"));
        assert_eq!(
            audit_package(&pkg).is_ok(),
            path == "docs.txt" && body == "ok"
        );
        pkg.files.remove(path);
    }
}
