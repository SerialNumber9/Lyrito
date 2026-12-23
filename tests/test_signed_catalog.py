import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from registry import catalog


class SignedCatalog(unittest.TestCase):
    def setUp(self):
        catalog.snapshot()
        self.bundle = json.loads(catalog.CACHE.read_bytes())

    def test_modified_snapshot(self):
        self.bundle["catalog"] += " "
        with self.assertRaisesRegex(ValueError, "mismatch"):
            catalog.verify(self.bundle)

    def test_modified_policy(self):
        self.bundle["sources"]["payload"] += " "
        with self.assertRaisesRegex(ValueError, "signature"):
            catalog.verify(self.bundle)

    def test_expiry_and_rollback(self):
        policy = json.loads(self.bundle["sources"]["payload"])
        with patch("time.time", return_value=policy["expires"]):
            with self.assertRaisesRegex(ValueError, "Expired"):
                catalog.verify(self.bundle)
        for version in (policy["version"], policy["version"] + 1):
            with self.assertRaisesRegex(ValueError, "rollback"):
                catalog.verify(self.bundle, json.dumps({"version": version}))

    def test_withdrawn_script_approval_requires_clean_refresh(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(
            catalog, "CACHE", Path(tmp) / "cache"
        ), patch.object(catalog, "verify", side_effect=[PermissionError(), PermissionError(), ["clean"]]):
            catalog.CACHE.write_text(json.dumps(self.bundle))
            with patch.object(catalog, "download", side_effect=OSError):
                with self.assertRaises(OSError):
                    catalog.snapshot()
            with patch.object(catalog, "download", side_effect=[json.dumps(self.bundle["sources"]), self.bundle["catalog"]]):
                self.assertEqual(catalog.snapshot(), ["clean"])

    def test_offline_fallback(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(
            catalog, "CACHE", Path(tmp) / "cache"
        ), patch.object(catalog, "download", side_effect=OSError):
            catalog.CACHE.write_text(json.dumps(self.bundle))
            os.utime(catalog.CACHE, (1, 1))
            self.assertTrue(catalog.snapshot())
            with self.assertRaises(OSError):
                catalog.snapshot(force=True)
