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
LIBRARY = "satkeep-mobile"
# Has code ported from Satochip's pysatochip. Satochip gave permission by email
# on 24 December 2026 to use, change and distribute that port under the MIT
# licence: its README, "Where the code comes from". Still held here until a pull
# request of its own takes this out and makes the published file's notices match.
LICENCE_NOT_SETTLED = "satkeep-satochip"


def git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], check=True, capture_output=True, text=True).stdout.strip()


def check_tag(repo, tag):
    """The tag is this crate's version, on one of main's own commits."""
    with open(f"{repo}/crates/satkeep-mobile/Cargo.toml", "rb") as file:
        version = tomllib.load(file)["package"]["version"]
    if tag != f"satkeep-mobile-v{version}":
        return [f"the tag is {tag!r}, but the crate's version asks for 'satkeep-mobile-v{version}'"]
    head = git(repo, "rev-parse", "HEAD")
    if git(repo, "rev-parse", f"refs/tags/{tag}^{{commit}}") != head:
        return [f"what's checked out isn't {tag}"]
    # First parents only: the line main itself moved along. A commit inside a
    # pull request's branch isn't on it, even after the branch was merged.
    if head not in git(repo, "rev-list", "--first-parent", "refs/remotes/origin/main").split():
        return [f"{head} isn't one of main's own commits"]
    return []


def check_licence(repo):
    """Nothing in the library has a licence that isn't settled."""
    with open(f"{repo}/Cargo.lock", "rb") as file:
        packages = tomllib.load(file)["package"]
    needs = {}
    for package in packages:
        # "name", or "name version" where the build has more than one.
        needs.setdefault(package["name"], set()).update(d.split()[0] for d in package.get("dependencies", []))
    if LIBRARY not in needs:
        return [f"Cargo.lock doesn't list {LIBRARY}, so what's in it can't be checked"]
    # Cargo.lock lists what tests use as well, so this can only refuse too much.
    inside, left = set(), [LIBRARY]
    while left:
        name = left.pop()
        if name not in inside:
            inside.add(name)
            left += needs.get(name, ())
    if LICENCE_NOT_SETTLED in inside:
        return [f"the library includes {LICENCE_NOT_SETTLED}, and the licence of its ported code isn't settled"]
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
    problems = check_tag(".", sys.argv[1]) + check_licence(".") + check_approval(json.load(sys.stdin))
    for problem in problems:
        print(f"::error::Not publishing: {problem}")
    if not problems:
        print(f"{sys.argv[1]} is a commit main had, and {APPROVER} has to approve it")
    sys.exit(bool(problems))


if __name__ == "__main__":
    main()
