import tempfile
import unittest
from unittest.mock import patch
from decision import load, record, verify
from review import check, save, sha, Path


class ReviewTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.row = dict(repo="example/demo", sha="a"*40)
        url = "https://github.com/example/demo/tree/"+"a"*40+"/skills/demo"
        self.tool = dict(repo_url=url, name="demo", format_type="skill_md",
                         manifest_content="Read ../../workflow.md", extra_files={"LICENSE-upstream.txt":"MIT"})
        text = self.tool["manifest_content"]+"\n--- FILE: LICENSE-upstream.txt ---\nMIT"
        self.entry = dict(url=url, body=text, digest=sha(text), files=["LICENSE-upstream.txt"])

    def scan(self, revoked=(), seen=(), hashes=()):
        with patch("catalog.safe", return_value=True):
            return check(self.row, self.entry, self.tool, set(revoked), set(seen), list(hashes), self.root)

    def test_guards(self):
        self.assertEqual(self.scan([self.entry["digest"]])[1], "blocked")
        self.assertEqual(self.scan(seen=["demo"])[1], "collision")
        self.tool["extra_files"]["LICENSE-upstream.txt"] += "!"
        self.assertEqual(self.scan()[1], "mismatch")
        self.row["sha"] = "b"*40
        self.assertEqual(self.scan()[1], "missing")

    def test_evidence(self):
        item, status = self.scan()
        self.assertEqual(status, "extended")
        self.assertIn("dependency", item["flags"])
        key = item["task"]
        save(self.root/"queue.json", [item])
        args = self.root, key, "hold", "tester", "Requires file outside package"
        record(*args)
        record(*args)
        with self.assertRaises(ValueError):
            record(self.root, key, "recommend", *args[3:])
        original = verify(self.root, key)
        for change in (dict(publish=True), dict(task={}), dict(extra=True), dict(verdict="approve")):
            save(self.root/"reviews"/(key+".json"), original | change)
            with self.assertRaises(ValueError):
                verify(self.root, key)
        self.tool["manifest_content"] = "different"
        save(self.root/"tasks"/(key+".json"), self.tool)
        with self.assertRaises(ValueError):
            load(self.root, key)


if __name__ == "__main__":
    unittest.main()
