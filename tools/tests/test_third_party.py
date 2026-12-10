"""T8.1: third-party notices for the release package, from `cargo metadata`."""

import importlib.util
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "third_party", Path(__file__).resolve().parents[1] / "third_party.py"
)
_module = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_module)
notices, shipped_packages = _module.notices, _module.shipped_packages


def pkg(name, license=None, repository=None, version="1.0.0"):
    return {
        "id": f"{name} {version}",
        "name": name,
        "version": version,
        "license": license,
        "repository": repository,
    }


def dep(name, *kinds, version="1.0.0"):
    return {"pkg": f"{name} {version}", "dep_kinds": [{"kind": k} for k in kinds]}


METADATA = {
    "packages": [
        pkg("scry"),
        pkg("serde", "MIT OR Apache-2.0", "https://github.com/serde-rs/serde"),
        pkg("serde_derive", "MIT OR Apache-2.0"),
        pkg("tempfile", "MIT"),
        pkg("sha2", "MIT OR Apache-2.0"),
        pkg("cc", "MIT"),
        pkg("weird"),
    ],
    "resolve": {
        "root": "scry 1.0.0",
        "nodes": [
            {"id": "scry 1.0.0", "deps": [
                dep("serde", None),
                dep("tempfile", "dev"),
                dep("sha2", None, "build"),
                dep("cc", "build"),
                dep("weird", None),
            ]},
            {"id": "serde 1.0.0", "deps": [dep("serde_derive", None)]},
            {"id": "serde_derive 1.0.0", "deps": []},
            {"id": "tempfile 1.0.0", "deps": []},
            {"id": "sha2 1.0.0", "deps": []},
            {"id": "cc 1.0.0", "deps": []},
            {"id": "weird 1.0.0", "deps": []},
        ],
    },
}


def test_only_normal_dependencies_are_shipped():
    names = [p["name"] for p in shipped_packages(METADATA)]
    # Dev-only and build-only crates are not in the binary; the root itself is not third party.
    assert names == ["serde", "serde_derive", "sha2", "weird"]


def test_notices_list_each_crate_with_its_license():
    text = notices(METADATA)
    assert "| serde | 1.0.0 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |" in text
    assert "| weird | 1.0.0 | (not declared) |  |" in text
    assert "tempfile" not in text and "| cc |" not in text
    assert text.endswith("\n")
