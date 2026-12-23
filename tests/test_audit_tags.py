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
        self.assertEqual(assign_security_tier("mcp", verdict="PASS_REMOTE_HTTPS")[0], "S2-REMOTE-MCP")
        self.assertEqual(assign_security_tier("mcp", verdict="PASS_LOCAL_STDIO")[0], "S2-LOCAL-STDIO")
        self.assertEqual(assign_security_tier("plugin")[0], "S2-PLUGIN-PASS")
        self.assertEqual(assign_security_tier("skill_doc", warn_count=1)[0], "S3-WARN-REVIEW")
        self.assertEqual(assign_security_tier("skill_doc", scan_status="BLOCK")[0], "S4-BLOCK-REJECT")

    def test_tag_audit_record_end_to_end(self):
        rec = tag_audit_record(
            {"full_name": "cloudflare/skills", "owner_type": "Organization", "warn_or_block": 0, "pass_sample": ["workers"]},
            "skill_doc",
        )
        self.assertEqual(rec["security_tier"], "S0-VERIFIED-CLEAN")
        self.assertTrue(rec["official_vendor"])
        self.assertIn("official-vendor", rec["tags"])
        self.assertEqual(rec["category"], "devops-cloud")
        self.assertEqual(classify_category("react tailwind figma"), "frontend-design")


if __name__ == "__main__":
    unittest.main()
