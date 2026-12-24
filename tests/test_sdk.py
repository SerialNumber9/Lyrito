"""SDK identity, policy and failure behavior without network access."""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from registry import sdk
from registry.sdk import policy

URL = "https://github.com/example/project/tree/" + "a" * 40 + "/demo"
KEY = dict(repo_url=URL, version_digest="b" * 64, format_type="skill_md")
TOOL = dict(repo_url=URL, name="Demo", description="Example", format_type="skill_md",
            provenance={"sha256": KEY["version_digest"]}, manifest_content="text", extra_files={})


class SDKTest(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.state = Path(tmp.name) / "private" / "state.json"

    def test_verified_search_and_identity(self):
        with patch.object(sdk, "verified_tools", return_value=[TOOL]), patch.object(sdk, "download") as fetch:
            row, = sdk.search("EXAMPLE", state=self.state)
            fetch.assert_called_once()
            self.assertEqual(row["security_tier"], "S0-VERIFIED-CLEAN")
            self.assertNotIn("manifest_content", row)
            self.assertFalse(sdk.search("demo", kind="mcp_json", state=self.state, snapshot=Path(".")))
            requests = [dict(KEY, name="other"), dict(KEY, repo_url=URL+"2"),
                        dict(KEY, version_digest="f"*64), dict(KEY, format_type="mcp_json"), KEY]
            self.assertEqual(sdk.lookup(requests, state=self.state, snapshot=Path(".")),
                             [row, None, None, None, row])
            fetch.assert_called_once()

    def test_invalid_requests_before_network(self):
        with patch.object(sdk, "download") as fetch:
            for item in [None, KEY, [dict(KEY, repo_url=URL+"/../x")], [dict(KEY, version_digest="wrong")]]:
                with self.assertRaises(ValueError):
                    sdk.lookup(item, state=self.state)
            self.assertEqual(sdk.lookup([], state=self.state), [])
            with self.assertRaises(ValueError):
                sdk.search(kind="bad", state=self.state)
            fetch.assert_not_called()

    def test_lookup_cli(self):
        run = subprocess.run([sys.executable, "-m", "registry.sdk", "--state", str(self.state),
                              "--snapshot", str(self.state.parent)], input=b"[]", capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(json.loads(run.stdout), [])
        self.assertFalse(self.state.exists())

    def test_policy_persistence(self):
        digest = KEY["version_digest"]
        def update(version, revoked, quarantined):
            with policy._state_lock(self.state):
                return policy._commit(self.state, json.dumps(dict(version=version)),
                                      json.dumps(dict(version=version, revoked=revoked)),
                                      json.dumps(dict(version=version, quarantine=quarantined)))
        other = "e"*64
        self.assertEqual(update(1, [digest], {other: "hold"}), {digest, other})
        self.assertEqual(update(2, [], {other: "hold"}), {digest, other})
        previous = self.state.read_bytes()
        for v in [1, 2, 3]:
            with self.assertRaises(ValueError):
                update(v, [], {})
            self.assertEqual(previous, self.state.read_bytes())
        self.state.write_text("null")
        with self.assertRaises(ValueError):
            update(4, [], {})

    def test_signed_feeds_checked_before_state(self):
        root = self.state.parent.parent
        (root / "sources.json").write_text("{}")
        (root / "upstream.json").write_text("[]")
        with patch("registry.catalog.verify", return_value=[TOOL]), \
                patch.object(policy, "read_feed", side_effect=ValueError("invalid signature")):
            with self.assertRaisesRegex(ValueError, "signature"):
                sdk.search(state=self.state, snapshot=root)
            self.assertFalse(self.state.exists())
