import json
import tempfile
import unittest
from pathlib import Path

from registry.audit_index import build_audit_index, render_summary_markdown


class AuditIndexTest(unittest.TestCase):
    def test_history_retains_duplicates_and_missing_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            rows = [{"full_name":"a/b", **r} for r in (
                {}, {"scan_status":"BLOCK"}, {"scan_status":"PASS","pass_skills":8})]
            (Path(tmp) / "wave.json").write_text(json.dumps({"recommended": rows}))
            ledger = []
            summary = build_audit_index(tmp, ledger=ledger)
            self.assertEqual([r["security_tier"][:2] for r in ledger], ["S3","S4","S0"])
            self.assertEqual(summary["by_security_tier"], {"S4-BLOCK-REJECT":1})

    def test_build_audit_index_deduplicates_and_preserves_orthogonality(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            # File 1: Skill records (official vendor with WARN must still be S3-WARN-REVIEW)
            (p / "wave-skills.json").write_text(json.dumps({
                "recommended": [
                    {"full_name": "google/clean-skill", "owner_type": "Organization", "scan_status": "PASS", "description": "SQL analytics"},
                    {"full_name": "google/warn-skill", "owner_type": "Organization", "scan_status": "WARN", "warn_or_block": 1},
                    {"full_name": "alice/clean-skill", "owner_type": "User", "scan_status": "PASS", "description": "React UI"},
                ]
            }), encoding="utf-8")
            # File 2: MCP + Plugin records + duplicate skill
            (p / "wave-mcp-plugin.json").write_text(json.dumps({
                "mcp": [
                    {"full_name": "cloudflare/mcp-remote", "owner_type": "Organization", "verdict": "PASS_REMOTE_HTTPS"},
                    {"full_name": "bob/mcp-block", "owner_type": "User", "scan_status": "BLOCK"},
                ],
                "plugins": [
                    {"full_name": "anthropics/clean-plugin", "owner_type": "Organization", "scan_status": "PASS"},
                ],
                "recommended": [
                    {"full_name": "alice/clean-skill", "owner_type": "User", "scan_status": "PASS", "pass_skills": 5},
                ],
            }), encoding="utf-8")

            summary = build_audit_index(p)
            self.assertEqual(summary["files_processed"], 2)
            self.assertEqual(summary["unique_audited_repos"], 6)
            self.assertEqual(summary["by_security_tier"]["S0-VERIFIED-CLEAN"], 2)
            self.assertEqual(summary["by_security_tier"]["S3-WARN-REVIEW"], 1)
            self.assertEqual(summary["official_vendor_by_security_tier"]["S3-WARN-REVIEW"], 1)
            self.assertEqual(summary["by_security_tier"]["M0-REMOTE-HTTPS"], 1)
            self.assertEqual(summary["by_security_tier"]["M4-BLOCK-REJECT"], 1)
            self.assertEqual(summary["by_security_tier"]["P3-WARN-REVIEW"], 1)

            md = render_summary_markdown(summary)
            self.assertIn("Orthogonality Guarantee", md)
            self.assertIn("S3-WARN-REVIEW", md)


if __name__ == "__main__":
    unittest.main()
