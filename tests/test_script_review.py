import hashlib
import unittest
from unittest.mock import patch

from registry.agents import audit_contents
from registry.api import query_plugins, resolve_cli_package
from registry.db import init_db
from registry.ingestion import RawPluginPayload, ingest_payload
from registry.script_review import check_skill


class HumanReviewTest(unittest.TestCase):
    def setUp(self):
        self.db = init_db(":memory:")
        self.addCleanup(self.db.close)
        self.url = "https://github.com/acme/tools/tree/" + "a"*40 + "/skills/demo"
        self.body = "---\nname: demo\ndescription: Local photo rename helper\n---\nRename selected photos locally."
        self.extras = {"scripts/photo.py": "print(1)"}
        self.payload = RawPluginPayload(self.url, "demo", "Local only", "write", "skill_md",
                                        self.body, extra_files=self.extras)
        self.entry = dict(repo_url=self.url, scripts=list(self.extras), reviewer="test",
                          permissions="Rename selected photos locally.", risk="low",
                          version_digest=hashlib.sha256((self.body + "\n--- FILE: scripts/photo.py ---\nprint(1)").encode()).hexdigest())

    def test_review_through_install(self):
        with self.assertRaises(PermissionError):
            ingest_payload(self.db, self.payload)
        with patch("registry.script_review.REVIEWS", [self.entry]):
            ingest_payload(self.db, self.payload)
            card, = query_plugins(self.db)
            self.assertEqual(card["script_review"], self.entry)
            package = resolve_cli_package(self.db, card["slug"])
            audit_contents(package)
            legacy = hashlib.sha256((self.body + "\n\n--- FILE: scripts/photo.py ---\nprint(1)").encode()).hexdigest()
            with patch("registry.script_review.REVIEWS", [dict(self.entry, version_digest=legacy)]), self.assertRaises(PermissionError):
                audit_contents(dict(package, version_digest=legacy))
            self.extras["scripts/photo.py"] = "print(2)"
            with self.assertRaises(PermissionError):
                ingest_payload(self.db, self.payload)
            with self.assertRaises(PermissionError):
                audit_contents(dict(package, files={**package["files"], **self.extras}))
            with self.assertRaises(PermissionError):
                audit_contents(dict(package, repo_url=self.url.replace("/acme/", "/other/")))
        with self.assertRaises(PermissionError):
            audit_contents(dict(package, script_review=self.entry))

    def test_sensitive_disclosure_and_ambiguity(self):
        self.entry["risk"] = "sensitive"
        with patch("registry.script_review.REVIEWS", [self.entry]):
            self.entry["permissions"] = "Upload selected photos for tagging."
            with self.assertRaises(PermissionError):
                ingest_payload(self.db, self.payload)
            self.entry["permissions"] = "Rename selected photos locally."
            ingest_payload(self.db, self.payload)
            card, = query_plugins(self.db)
            self.assertEqual(card["script_review"]["risk"], "sensitive")
            audit_contents(resolve_cli_package(self.db, card["slug"]))
        with patch("registry.script_review.REVIEWS", [self.entry, self.entry]):
            with self.assertRaises(PermissionError):
                ingest_payload(self.db, self.payload)

    def test_unsupported_attachments(self):
        for name in ("a.zip", ".hidden/read.py", "../a.txt", "a\\b.md", "x.py:extra.txt", "SKILL.md"):
            with self.subTest(name=name), self.assertRaises(PermissionError):
                check_skill(self.url, self.entry["version_digest"], self.body, {name: "data"})
