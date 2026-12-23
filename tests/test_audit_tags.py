import unittest
from registry.audit_tags import assign_security_tier, classify_category, is_official_vendor, tag_audit_record


class AuditTagsTests(unittest.TestCase):
    def test_official_vendor_requires_organization_and_allowlist(self):
        self.assertTrue(is_official_vendor("google", "Organization"))
        self.assertTrue(is_official_vendor("NVIDIA", "Organization"))
        self.assertFalse(is_official_vendor("google", "User"))
        self.assertFalse(is_official_vendor("random-user", "Organization"))

    def test_security_tiers(self):
        self.assertEqual(assign_security_tier("skill_doc")[0], "S0-VERIFIED-CLEAN")
        self.assertEqual(assign_security_tier("skill_script", script_risk="low")[0], "S1-SCRIPT-LOW")
        self.assertEqual(assign_security_tier("skill_script", script_risk="sensitive")[0], "S2-SCRIPT-SENSITIVE")
        self.assertEqual(assign_security_tier("skill_doc", warn_count=1)[0], "S3-WARN-REVIEW")
        self.assertEqual(assign_security_tier("skill_doc", scan_status="BLOCK")[0], "S4-BLOCK-REJECT")

        self.assertEqual(assign_security_tier("mcp", verdict="PASS_REMOTE_HTTPS")[0], "M0-REMOTE-HTTPS")
        self.assertEqual(assign_security_tier("mcp", verdict="PASS_LOCAL_STDIO", unpinned_stdio=False)[0], "M1-STDIO-PINNED")
        self.assertEqual(assign_security_tier("mcp", verdict="PASS_LOCAL_STDIO", unpinned_stdio=True)[0], "M2-STDIO-UNPINNED")
        self.assertEqual(assign_security_tier("mcp", scan_status="WARN")[0], "M3-WARN-REVIEW")
        self.assertEqual(assign_security_tier("mcp", scan_status="BLOCK")[0], "M4-BLOCK-REJECT")

        self.assertEqual(assign_security_tier("plugin", runtime_level="docs")[0], "P0-MANIFEST-DOCS-ONLY")
        self.assertEqual(assign_security_tier("plugin", runtime_level="low")[0], "P1-PLUGIN-LOW-RUNTIME")
        self.assertEqual(assign_security_tier("plugin", runtime_level="sensitive")[0], "P2-PLUGIN-SENSITIVE-RUNTIME")
        self.assertEqual(assign_security_tier("plugin", scan_status="WARN")[0], "P3-WARN-REVIEW")
        self.assertEqual(assign_security_tier("plugin", scan_status="BLOCK")[0], "P4-BLOCK-REJECT")

    def test_official_vendor_is_orthogonal_to_security_tier(self):
        official_warn = tag_audit_record(
            {"full_name": "google/skills", "owner_type": "Organization", "warn_or_block": 1},
            "skill_doc",
        )
        self.assertTrue(official_warn["official_vendor"])
        self.assertIn("official-vendor", official_warn["tags"])
        self.assertEqual(official_warn["security_tier"], "S3-WARN-REVIEW")

        official_mcp = tag_audit_record(
            {"full_name": "upstash/context7", "owner_type": "Organization", "verdict": "PASS_REMOTE_HTTPS"},
            "mcp",
        )
        community_mcp = tag_audit_record(
            {"full_name": "indie/my-mcp", "owner_type": "User", "verdict": "PASS_REMOTE_HTTPS"},
            "mcp",
        )
        self.assertEqual(official_mcp["security_tier"], community_mcp["security_tier"])
        self.assertTrue(official_mcp["official_vendor"])
        self.assertFalse(community_mcp["official_vendor"])

    def test_tag_audit_record_end_to_end(self):
        rec = tag_audit_record(
            {"full_name": "cloudflare/skills", "owner_type": "Organization", "scan_status":"PASS", "warn_or_block": 0, "pass_sample": ["workers"]},
            "skill_doc",
        )
        self.assertEqual(rec["security_tier"], "S0-VERIFIED-CLEAN")
        self.assertTrue(rec["official_vendor"])
        self.assertIn("official-vendor", rec["tags"])
        self.assertEqual(rec["category"], "devops-cloud")
        self.assertEqual(classify_category("react tailwind figma"), "frontend-design")


if __name__ == "__main__":
    unittest.main()
