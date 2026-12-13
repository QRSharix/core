app_dir := env_var_or_default("QRSHARIX_APP_DIR", env_var("HOME") + "/git/github/s-celles/QRShare")

test:
    cargo test

lint:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    reuse lint

# COMPAT-001: QRSharix's TypeScript decoder rebuilds this crate's frames.
compat:
    QRSHARIX_APP_DIR={{app_dir}} cargo test --test compat

# COMPAT-002: the recorded vectors, from QRSharix's TypeScript.
vectors:
    mkdir -p {{app_dir}}/.qrsharix-core-compat
    cp tests/compat/qrsharix.ts {{app_dir}}/.qrsharix-core-compat/
    cd {{app_dir}} && bun run .qrsharix-core-compat/qrsharix.ts vectors > {{justfile_directory()}}/tests/vectors/qrsharix.json
    rm -r {{app_dir}}/.qrsharix-core-compat
