#!/usr/bin/env python3
"""Lists every crate in Cargo.lock as a Flatpak source, for an offline build.

    scripts/flatpak-cargo-sources.py Cargo.lock > packaging/flatpak/cargo-sources.json

flatpak-builder downloads each crate from crates.io and checks it against
the checksum in Cargo.lock, then unpacks it into cargo/vendor/. A
cargo/config.toml points Cargo there instead of the network (the manifest
sets CARGO_HOME to that cargo/ folder). Only crates.io crates are handled;
Cargo.lock has no others.
"""

import json
import sys
import tomllib

CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"


def sources(lock):
    out = []
    for package in lock["package"]:
        source = package.get("source")
        if source is None:
            continue  # DB Napkin itself
        if source != CRATES_IO:
            sys.exit(f"{package['name']} comes from {source}; only crates.io crates are supported")
        name, version, checksum = package["name"], package["version"], package["checksum"]
        dest = f"cargo/vendor/{name}-{version}"
        out.append({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
            "sha256": checksum,
            "dest": dest,
        })
        out.append({
            "type": "inline",
            "contents": json.dumps({"package": checksum, "files": {}}),
            "dest": dest,
            "dest-filename": ".cargo-checksum.json",
        })
    out.append({
        "type": "inline",
        "contents": '[source.vendored-sources]\ndirectory = "cargo/vendor"\n\n'
                    '[source.crates-io]\nreplace-with = "vendored-sources"\n',
        "dest": "cargo",
        "dest-filename": "config.toml",
    })
    return out


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(f"usage: {sys.argv[0]} Cargo.lock > cargo-sources.json")
    with open(sys.argv[1], "rb") as f:
        lock = tomllib.load(f)
    json.dump(sources(lock), sys.stdout, indent=2)
    sys.stdout.write("\n")
