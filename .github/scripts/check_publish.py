#!/usr/bin/env python3
"""Refuses to publish satkeep-mobile unless the note's conditions hold.

    check_publish.py TAG < ENVIRONMENT_JSON

TAG is the tag that started the workflow, and it must be checked out, with
main's whole history. ENVIRONMENT_JSON is what GitHub says about the
`publish-mobile` environment. GitHub makes a missing environment by itself,
without protection, so a workflow that only names one could publish unasked.
"""

import json
import subprocess
import sys
import tomllib

APPROVER = "brent472"


def git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], check=True, capture_output=True, text=True).stdout.strip()


def check_tag(repo, tag):
    """The tag is this crate's version, on a commit that was main's newest."""
    with open(f"{repo}/crates/satkeep-mobile/Cargo.toml", "rb") as file:
        version = tomllib.load(file)["package"]["version"]
    if tag != f"satkeep-mobile-v{version}":
        return [f"the tag is {tag!r}, but the crate's version asks for 'satkeep-mobile-v{version}'"]
    head = git(repo, "rev-parse", "HEAD")
    if git(repo, "rev-parse", f"refs/tags/{tag}^{{commit}}") != head:
        return [f"what's checked out isn't {tag}"]
    # First parents only: each was main's newest commit, as merged. A commit
    # from inside a pull request's branch was never main, even after merging.
    if head not in git(repo, "rev-list", "--first-parent", "refs/remotes/origin/main").split():
        return [f"{head} was never main's newest commit"]
    return []


def check_approval(environment):
    """Publishing has to wait for Brent, and only for Brent."""
    reviewers = [
        reviewer["reviewer"].get("login", "a team")
        for rule in environment.get("protection_rules", [])
        if rule["type"] == "required_reviewers"
        for reviewer in rule["reviewers"]
    ]
    if reviewers != [APPROVER]:
        return [f"the publish-mobile environment must wait for {APPROVER} alone; it waits for {reviewers or 'nobody'}"]
    return []


def main():
    problems = check_tag(".", sys.argv[1]) + check_approval(json.load(sys.stdin))
    for problem in problems:
        print(f"::error::Not publishing: {problem}")
    if not problems:
        print(f"{sys.argv[1]} is a commit main had, and {APPROVER} has to approve it")
    sys.exit(bool(problems))


if __name__ == "__main__":
    main()
