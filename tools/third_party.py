"""Third-party notices for a scry release package (T8.1; DECISIONS.md D-42).

Reads `cargo metadata` and lists the crates compiled into the binary: the root's normal
dependencies, transitively (dev-dependencies and build-only crates are not shipped), with
each crate's declared license and repository.

    scripts/uv.sh run python tools/third_party.py OUT.md [--features cuda]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path


def shipped_packages(metadata: dict) -> list[dict]:
    """Packages reachable from the root through normal (non-dev, non-build) edges, by name."""
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    packages = {p["id"]: p for p in metadata["packages"]}
    root = metadata["resolve"]["root"]
    seen: set[str] = set()
    stack = [root]
    while stack:
        node = nodes[stack.pop()]
        for dep in node["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]) and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                stack.append(dep["pkg"])
    seen.discard(root)
    return sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"]))


def notices(metadata: dict) -> str:
    lines = [
        "# Third-party Rust crates",
        "",
        "Crates compiled into this scry binary, with the license each declares. The full",
        "texts are in each crate's source distribution (crates.io) or repository.",
        "",
        "| Crate | Version | License | Repository |",
        "|---|---|---|---|",
    ]
    for p in shipped_packages(metadata):
        license = p.get("license") or "(not declared)"
        lines.append(f"| {p['name']} | {p['version']} | {license} | {p.get('repository') or ''} |")
    return "\n".join(lines) + "\n"


def main(argv: list[str]) -> int:
    if not argv:
        print(__doc__, file=sys.stderr)
        return 2
    out, extra = Path(argv[0]), argv[1:]
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", *extra],
        check=True,
        capture_output=True,
        encoding="utf-8",
    )
    out.write_text(notices(json.loads(result.stdout)), encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
