import json
from pathlib import Path
import unittest
from unittest.mock import patch

from registry.tiers import classify


class TierTests(unittest.TestCase):
    def test_shared_cases(self):
        cases = json.loads(Path(__file__).with_name("security_tiers.json").read_bytes())
        self.assertEqual(len({x["security_tier"] for x in cases}), 15)
        url = "https://github.com/demo/project/tree/" + "a"*40 + "/demo"
        digest = "b"*64
        for x in cases:
            reviews = [dict(repo_url=url, version_digest=digest, reviewer="test",
                            permissions="read data", risk=x["risk"], scripts=["check.py"])] if x["risk"] else []
            with self.subTest(x=x), patch("registry.script_review.REVIEWS", reviews):
                self.assertEqual(classify(x["format_type"], url, digest, x["raw"], x["extras"],
                                          x["security_status"], x["needs_reverify"]), x["security_tier"])
