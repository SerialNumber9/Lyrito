import hashlib
import http.client
import json
import tempfile
import threading
import unittest
from pathlib import Path

from registry.agents import audit_package
from registry.api import create_server


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


class InstallationSecurity(unittest.TestCase):
    def setUp(self):
        self.pkg = dict(slug="example", format_type="skill_md", security_status="PASS",
                        needs_reverify=False, version_digest=digest("hello"), files={"SKILL.md": "hello"})

    def test_check_identity_and_status(self):
        audit_package(self.pkg)
        for change in [dict(security_status=s) for s in ("WARN", "BLOCK", None)] + [
            dict(needs_reverify=True), dict(files={"SKILL.md": "changed"})]:
            with self.assertRaises(PermissionError):
                audit_package({**self.pkg, **change})
        with self.assertRaises(PermissionError):
            audit_package(self.pkg, expected_slug="other")
        with self.assertRaises(PermissionError):
            audit_package(self.pkg, expected_digest=digest("other"))

    def test_rescan_even_with_matching_hash(self):
        for name, content in [("../foo", "ok"), ("skill.md", "ok"), ("aux.txt", "ok"),
                              ("lib/helper.mjs", "plain"), ("package.json", "{}"),
                              ("notes.md", "runInThisContext("), ("notes.md", "inflateRawSync("),
                              ("guide.md", "Before first use:\nnode setup"), ("guide.txt", "hi\u200bthere"),
                              ("docs.txt", "matrix-cache.bin"), ("docs.txt", "A" * 550)]:
            with self.subTest(name=name), self.assertRaises((PermissionError, ValueError)):
                audit_package({**self.pkg, "files": {"SKILL.md": "hello", name: content},
                               "version_digest": digest(f"hello\n\n--- FILE: {name} ---\n{content}")})

    def test_install_boundary(self):
        with tempfile.TemporaryDirectory() as d, create_server(Path(d)/"db", port=0) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                for headers, override in [({"Origin": "https://example.org"}, False),
                                          ({"Host": "example.org"}, False),
                                          ({"Content-Type": "text/plain"}, False), ({}, True), ({}, False)]:
                    client = http.client.HTTPConnection(*server.server_address, timeout=5)
                    try:
                        client.request("POST", "/v1/agents/install",
                                       json.dumps(dict(slug="missing", agent_id="claude_code", allow_blocked=override)),
                                       {"Content-Type": "application/json", **headers})
                        response = client.getresponse()
                        self.assertIsNone(response.getheader("Access-Control-Allow-Origin"))
                        self.assertEqual(response.status, 403 if headers or override else 404, response.read())
                    finally:
                        client.close()
            finally:
                server.shutdown()
                thread.join()
