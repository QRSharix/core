qrshare_dir := env_var_or_default("QRSHARE_DIR", env_var("HOME") + "/git/github/s-celles/QRShare")

test:
    cargo test

lint:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    reuse lint

# COMPAT-001: QRShare's TypeScript decoder rebuilds this crate's frames.
compat:
    QRSHARE_DIR={{qrshare_dir}} cargo test --test compat

# COMPAT-002: the recorded vectors, from QRShare's TypeScript.
vectors:
    mkdir -p {{qrshare_dir}}/.qrshare-core-compat
    cp tests/compat/qrshare.ts {{qrshare_dir}}/.qrshare-core-compat/
    cd {{qrshare_dir}} && bun run .qrshare-core-compat/qrshare.ts vectors > {{justfile_directory()}}/tests/vectors/qrshare.json
    rm -r {{qrshare_dir}}/.qrshare-core-compat
