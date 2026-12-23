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
