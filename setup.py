"""Include the same SQL schema used by the Rust desktop client in Python wheels."""
from pathlib import Path

from setuptools import setup
from setuptools.command.build_py import build_py


class BuildWithSchema(build_py):
    def run(self):
        super().run()
        self.copy_file("schema.sql", str(Path(self.build_lib) / "registry" / "schema.sql"))


setup(cmdclass={"build_py": BuildWithSchema})
