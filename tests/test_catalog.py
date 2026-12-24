import json
import unittest
from unittest.mock import patch

from registry import catalog



class CatalogTest(unittest.TestCase):
    def test_api_snapshot_replacement(self):
        from registry.api import load_catalog, resolve_cli_package
        from registry.db import init_db
        db = init_db(":memory:")
        tools = catalog.snapshot()
        load_catalog(db)
        self.assertEqual(db.execute("SELECT count(*) FROM plugins WHERE canonical_id IS NULL").fetchone()[0], len(tools))
        db.execute("UPDATE plugins SET canonical_id=id")
        self.assertIsNone(resolve_cli_package(db, tools[0]["repo_url"].split("/")[-1]))
        db.close()

    def test_batch_rollback_and_reuse(self):
        from registry.api import load_catalog
        from registry.db import init_db

        db = init_db(":memory:")
        self.addCleanup(db.close)
        url = "https://github.com/example/tools/tree/" + "a"*40 + "/demo"
        tool = dict(name="demo", repo_url=url, format_type="skill_md", description="demo",
                    category="example", manifest_content="Example", provenance={"id": 1})
        with patch("registry.catalog.snapshot", return_value=[tool]):
            load_catalog(db)
            with patch("registry.ingestion.compute_simhash", side_effect=AssertionError):
                load_catalog(db)
        self.assertFalse(db.in_transaction)
        db.execute("BEGIN")
        with patch("registry.catalog.snapshot", return_value=[
            dict(tool, repo_url=url+"2"), dict(tool, repo_url=url+"3", format_type="invalid")
        ]), self.assertRaises(ValueError):
            load_catalog(db)
        self.assertTrue(db.in_transaction)
        self.assertEqual([tuple(row) for row in db.execute("SELECT repo_url,canonical_id FROM plugins")],
                         [(url, None)])
        self.assertEqual(db.execute("SELECT count(*) FROM plugin_versions").fetchone()[0], 1)

    def test_large_catalog_download(self):
        from io import BytesIO
        data = b"[" + b" " * 12_000_000 + b"]"
        with patch("urllib.request.urlopen", return_value=BytesIO(data)):
            self.assertEqual(catalog.download("upstream.json").encode(), data)

    def test_bad_download_does_not_replace_cache(self):
        import tempfile
        from pathlib import Path
        with tempfile.TemporaryDirectory() as directory, patch.object(catalog, "CACHE", Path(directory)/"cache"), patch("urllib.request.urlopen") as download:
            catalog.CACHE.write_bytes(b"previous")
            download.return_value.__enter__.return_value.read.return_value = b"[]"
            self.assertRaises(ValueError, catalog.snapshot, force=True)
            self.assertEqual(catalog.CACHE.read_bytes(), b"previous")
