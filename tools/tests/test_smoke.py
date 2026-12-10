"""Smoke test: the contained uv environment runs pytest on the pinned interpreter."""

import sys


def test_python_is_pinned_version() -> None:
    assert sys.version_info[:2] == (3, 12)
