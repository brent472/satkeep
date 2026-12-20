#!/usr/bin/env python3
"""check_publish.py's tests, in a throwaway git repository."""

import pathlib
import tempfile
import unittest

from check_publish import check_approval, check_tag, git

TAG = "satkeep-mobile-v1.2.3"


class Tag(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.repo = folder.name
        git(self.repo, "init", "-q", "-b", "main")
        for name, value in [("user.name", "test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false"), ("tag.gpgsign", "false")]:
            git(self.repo, "config", name, value)
        crate = pathlib.Path(self.repo, "crates/satkeep-mobile")
        crate.mkdir(parents=True)
        (crate / "Cargo.toml").write_text('[package]\nname = "satkeep-mobile"\nversion = "1.2.3"\n')
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "first")
        # A pull request with one commit, merged, then another merge after it.
        git(self.repo, "switch", "-q", "-c", "change")
        git(self.repo, "commit", "-q", "--allow-empty", "-m", "inside the pull request")
        git(self.repo, "switch", "-q", "main")
        git(self.repo, "merge", "-q", "--no-ff", "-m", "merge", "change")
        git(self.repo, "tag", "merged")
        git(self.repo, "commit", "-q", "--allow-empty", "-m", "later")
        git(self.repo, "update-ref", "refs/remotes/origin/main", "main")

    def check(self, commit, tag=TAG):
        git(self.repo, "tag", tag, commit)
        git(self.repo, "checkout", "-q", "--detach", commit)
        return check_tag(self.repo, tag)

    def test_mains_newest_commit(self):
        self.assertEqual(self.check("main"), [])

    def test_an_earlier_merge(self):
        self.assertEqual(self.check("merged"), [])

    def test_an_annotated_tag(self):
        git(self.repo, "tag", "-a", "-m", "words", TAG, "main")
        self.assertEqual(check_tag(self.repo, TAG), [])

    def test_a_branch_that_was_never_merged(self):
        git(self.repo, "switch", "-q", "-c", "other")
        git(self.repo, "commit", "-q", "--allow-empty", "-m", "not merged")
        self.assertIn("isn't one of main's own", self.check("other")[0])

    def test_a_commit_from_inside_a_merged_pull_request(self):
        self.assertIn("isn't one of main's own", self.check("change")[0])

    def test_a_commit_only_a_local_main_has(self):
        git(self.repo, "commit", "-q", "--allow-empty", "-m", "not on GitHub")
        self.assertIn("isn't one of main's own", self.check("main")[0])

    def test_another_version(self):
        for tag in ["satkeep-mobile-v1.2.4", "satkeep-mobile-v1.2.3-rc1", "satkeep-mobile-v"]:
            self.assertIn("the crate's version asks for", self.check("main", tag)[0])

    def test_a_tag_that_is_not_what_was_checked_out(self):
        git(self.repo, "tag", TAG, "merged")
        self.assertIn("isn't satkeep-mobile", check_tag(self.repo, TAG)[0])


class Approval(unittest.TestCase):
    def environment(self, *reviewers):
        rule = {"type": "required_reviewers", "reviewers": [{"type": "User", "reviewer": r} for r in reviewers]}
        return {"protection_rules": [{"type": "branch_policy"}, rule]}

    def test_brent_alone(self):
        self.assertEqual(check_approval(self.environment({"login": "brent472"})), [])

    def test_anything_else(self):
        brent, other, team = {"login": "brent472"}, {"login": "someone"}, {"slug": "team"}
        timer = {"protection_rules": [{"type": "wait_timer", "wait_timer": 30}]}
        not_found = {"message": "Not Found", "status": "404"}
        for environment in [
            self.environment(),
            self.environment(other),
            self.environment(brent, other),
            self.environment(team),
            self.environment(brent, team),
            {"protection_rules": []},
            timer,
            not_found,
        ]:
            self.assertTrue(check_approval(environment), environment)


if __name__ == "__main__":
    unittest.main()
