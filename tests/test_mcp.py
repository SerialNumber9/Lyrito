import json
import tempfile
import unittest
from pathlib import Path

from registry.agents import _merge_mcp_servers
from registry.mcp import RULES, validate


class RemoteTests(unittest.TestCase):
    def test_pins(self):
        for rule in RULES.values():
            source = rule["source"]
            files = rule["files"]
            pkg = dict(format_type=rule["format"], provenance=source, repo_url=source["url"],
                       version_digest=source["sha256"], files=files)
            validate(pkg)
            for change in [dict(provenance=dict(source, owner_id=0)), dict(version_digest="0"*64),
                           dict(repo_url=source["url"]+"/extra"), dict(format_type="skill_md"),
                           dict(files=dict(files, extra="")), dict(files={**files,"mcp.json":'{"url":"","url":""}'}),
                           dict(files={**files,"mcp.json":files["mcp.json"].replace("https:", "http:")})]:
                with self.assertRaises(PermissionError):
                    validate({**pkg, **change})

    def test_conflict(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root)/"config.json"
            before = json.dumps({"mcpServers":{"github":{"command":"custom"}}})
            path.write_text(before)
            with self.assertRaises(PermissionError):
                _merge_mcp_servers(path, RULES["github"]["files"]["mcp.json"])
            self.assertEqual(path.read_text(), before)
            self.assertEqual(list(path.parent.iterdir()), [path])
