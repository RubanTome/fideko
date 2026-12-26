"""Classify NUL-delimited git paths for the PR check jobs."""
import sys

# Read by both the interface and the server, or decide how both are checked.
SHARED = {
    ".github/workflows/pr-check.yml", "config/connect.defaults.json",
    "config/timeouts.json", "Dockerfile", ".dockerignore",
}
RUST_PREFIXES = ("apps/tauri/", "apps/server/", "crates/", ".cargo/")
RUST_FILES = {
    "Cargo.toml", "Cargo.lock", "clippy.toml", "rust-toolchain",
    "rust-toolchain.toml", "rustfmt.toml", ".rustfmt.toml",
}


def classify(paths):
    required = dict(frontend=False, rust=False)
    for path in paths:
        if path in SHARED:
            required.update(frontend=True, rust=True)
        elif path.startswith((".github/", "docs/", "deploy/")) or path.lower().endswith((".md", ".mdx")):
            continue
        elif path.startswith(RUST_PREFIXES) or path in RUST_FILES:
            required["rust"] = True
            # Frontend tests read the content security policy from these files.
            if path.startswith("apps/tauri/tauri.conf") or path == "apps/server/src/api.rs":
                required["frontend"] = True
        else:
            required["frontend"] = True
    return required


if __name__ == "__main__":
    paths = sys.stdin.buffer.read().decode("utf-8", errors="surrogateescape").split("\0")
    for name, value in classify(path for path in paths if path).items():
        print(f"{name}={str(value).lower()}")
