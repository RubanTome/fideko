#!/usr/bin/env python3
"""Compute Fideko's next release version from the git history.

Every image built from `main` is a release. Its version follows Semantic
Versioning, derived from the Conventional Commits since the previous `vX.Y.Z`
tag:

- a breaking change (`feat!:`, `fix(scope)!:`, or a `BREAKING CHANGE:` footer)
  bumps the major number;
- otherwise any `feat` bumps the minor number;
- anything else (fixes, chores, refactors...) bumps the patch number.

With no tag yet, the first release is INITIAL_VERSION.

Usage:
  next_version.py release [--notes-file PATH]  # next version for main
  next_version.py preview --pr NUMBER          # label of a pull request build
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

INITIAL_VERSION = (1, 0, 0)

TAG_PATTERN = re.compile(r"^v(\d+)\.(\d+)\.(\d+)$")
BREAKING_SUBJECT = re.compile(r"^[a-z]+(\([^)]*\))?!:", re.IGNORECASE)
BREAKING_FOOTER = re.compile(r"^BREAKING[ -]CHANGE:", re.MULTILINE)
FEATURE_SUBJECT = re.compile(r"^feat(\([^)]*\))?:", re.IGNORECASE)
MERGE_SUBJECT = re.compile(r"^Merge pull request #(\d+) from ")

Version = tuple[int, int, int]


def parse_tag(tag: str) -> Version | None:
    match = TAG_PATTERN.match(tag.strip())
    if not match:
        return None
    major, minor, patch = (int(part) for part in match.groups())
    return major, minor, patch


def latest_version(tags: list[str]) -> Version | None:
    versions = [version for version in map(parse_tag, tags) if version]
    return max(versions) if versions else None


def format_version(version: Version) -> str:
    return ".".join(str(part) for part in version)


def bump_kind(messages: list[str]) -> str:
    """Return "major", "minor" or "patch" for a list of commit messages."""
    kind = "patch"
    for message in messages:
        lines = [line.strip() for line in message.splitlines()]
        if BREAKING_FOOTER.search(message) or any(BREAKING_SUBJECT.match(line) for line in lines):
            return "major"
        if any(FEATURE_SUBJECT.match(line) for line in lines):
            kind = "minor"
    return kind


def bump(version: Version, kind: str) -> Version:
    major, minor, patch = version
    if kind == "major":
        return major + 1, 0, 0
    if kind == "minor":
        return major, minor + 1, 0
    return major, minor, patch + 1


def next_version(tags: list[str], messages: list[str]) -> Version:
    previous = latest_version(tags)
    if previous is None:
        return INITIAL_VERSION
    return bump(previous, bump_kind(messages))


def release_notes(first_parent_messages: list[str]) -> str:
    """One line per change merged into main: pull request titles, or the
    subject of a commit pushed directly."""
    lines = []
    for message in first_parent_messages:
        parts = [line.strip() for line in message.strip().splitlines()]
        if not parts or not parts[0]:
            continue
        merge = MERGE_SUBJECT.match(parts[0])
        if merge:
            title = next((line for line in parts[1:] if line), parts[0])
            lines.append(f"- {title} (#{merge.group(1)})")
        else:
            lines.append(f"- {parts[0]}")
    # Oldest first, as the changes landed.
    return "\n".join(reversed(lines))


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def commit_messages(revision_range: str, *extra: str) -> list[str]:
    output = git("log", "--format=%B%x00", *extra, revision_range)
    return [message for message in output.split("\0") if message.strip()]


def release_tags() -> list[str]:
    return git("tag", "--list", "v*", "--merged", "HEAD").split()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    release = sub.add_parser("release")
    release.add_argument("--notes-file", type=Path)
    preview = sub.add_parser("preview")
    preview.add_argument("--pr", required=True)
    args = parser.parse_args()

    tags = release_tags()
    previous = latest_version(tags)

    if args.command == "preview":
        # Pull request builds are not releases: name them after the release
        # they build on, e.g. 1.2.0+pr.7.
        base = format_version(previous) if previous else "0.0.0"
        print(f"{base}+pr.{args.pr}")
        return 0

    if previous is None:
        version = INITIAL_VERSION
        notes = "First Fideko release."
    else:
        revision_range = f"v{format_version(previous)}..HEAD"
        version = bump(previous, bump_kind(commit_messages(revision_range)))
        notes = release_notes(commit_messages(revision_range, "--first-parent"))
    if args.notes_file:
        args.notes_file.write_text(notes + "\n", encoding="utf-8")
    print(format_version(version))
    return 0


if __name__ == "__main__":
    sys.exit(main())
