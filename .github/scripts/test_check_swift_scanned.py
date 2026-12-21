#!/usr/bin/env python3
"""check_swift_scanned.py's tests, with a made-up database."""

import os
import pathlib
import tempfile
import unittest
import zipfile

from check_swift_scanned import main

FILES = ["Sources/SatkeepMobile/Reference.swift", "Sources/SatkeepMobile/Generated/satkeep_mobile.swift"]


class SwiftScanned(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.top = pathlib.Path(folder.name)
        for name in FILES + ["Sources/SatkeepMobile/Resources/savings-addresses.json"]:
            (self.top / name).parent.mkdir(parents=True, exist_ok=True)
            (self.top / name).write_text("")
        self.database = self.top / "database"
        self.database.mkdir()
        here = os.getcwd()
        os.chdir(self.top)
        self.addCleanup(os.chdir, here)

    def archive(self, names):
        with zipfile.ZipFile(self.database / "src.zip", "w") as archive:
            for name in names:
                archive.writestr(name, "")

    def run_check(self):
        return main(str(self.database), "Sources")

    def test_every_file_read_passes(self):
        # CodeQL keeps each file under its full path, without the first "/".
        self.archive([f"Users/runner/work/satkeep/satkeep/{name}" for name in FILES])
        self.assertEqual(self.run_check(), 0)

    def test_a_file_not_read_fails(self):
        self.archive([f"Users/runner/work/satkeep/satkeep/{FILES[0]}"])
        self.assertEqual(self.run_check(), 1)

    def test_nothing_read_fails(self):
        self.archive([])
        self.assertEqual(self.run_check(), 1)

    def test_a_file_with_the_same_ending_doesnt_count(self):
        # "xReference.swift" isn't Reference.swift.
        self.archive([f"Users/runner/x{name}" for name in FILES])
        self.assertEqual(self.run_check(), 1)

    def test_no_source_archive_fails(self):
        self.assertEqual(self.run_check(), 1)

    def test_no_swift_files_fails(self):
        self.archive([])
        self.assertEqual(main(str(self.database), "database"), 1)


if __name__ == "__main__":
    unittest.main()
