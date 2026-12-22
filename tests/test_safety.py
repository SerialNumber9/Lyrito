import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from registry.agents import audit_package


class SafetyTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        env = patch.dict(os.environ, {"LYRITO_DATA_DIR": tmp.name})
        env.start()
        self.addCleanup(env.stop)
        self.path = Path(tmp.name) / "config/security.json"
        self.path.parent.mkdir()
        self.digest = hashlib.sha256(b"hello").hexdigest()
        self.pkg = dict(slug="example", repo_url="https://example.org/project",
                        format_type="skill_md", security_status="PASS", needs_reverify=False,
                        version_digest=self.digest, files={"SKILL.md": "hello"})

    def test_policy(self):
        audit_package(self.pkg)
        for rule in [{"require_signed": True}, {"revoked": [self.digest]}, {"invalid": True}]:
            with self.subTest(rule=rule), self.assertRaises(PermissionError):
                self.path.write_text(json.dumps(rule))
                audit_package(self.pkg)

    def test_signature(self):
        try:
            from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
            from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat
        except ImportError:
            self.skipTest("cryptography unavailable")
        key = Ed25519PrivateKey.generate()
        pub = key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
        url = self.pkg["repo_url"]
        msg = chr(10).join(["lyrito-v1", url, "example", "skill_md", self.digest])
        self.path.write_text(json.dumps({"publishers": {url: pub.hex()},
                                         "signatures": {self.digest: key.sign(msg.encode()).hex()}}))
        audit_package(self.pkg)
        with self.assertRaises(PermissionError):
            audit_package(dict(self.pkg, slug="other"))
