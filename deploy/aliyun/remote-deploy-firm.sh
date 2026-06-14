#!/usr/bin/env bash
set -euo pipefail

BUILD_DIR="${BUILD_DIR:-/opt/firm-build}"
ENV_FILE="${ENV_FILE:-$BUILD_DIR/deploy/aliyun/firm-api.env}"

if [ ! -f "$ENV_FILE" ]; then
  cp "$BUILD_DIR/deploy/aliyun/firm-api.env.example" "$ENV_FILE"
  echo "Created $ENV_FILE. Edit secrets before running install." >&2
  exit 2
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo not found on server. Install Rust toolchain before deployment." >&2
  exit 3
fi

cd "$BUILD_DIR"
cargo build --release -p firm-api
if [ "${RUN_MIGRATIONS:-true}" = "true" ]; then
  bash "$BUILD_DIR/deploy/aliyun/migrate.sh"
fi
bash "$BUILD_DIR/deploy/aliyun/install.sh" \
  "$BUILD_DIR/target/release/firm-api" \
  "$ENV_FILE" \
  "$BUILD_DIR/frontend/dist" \
  "$BUILD_DIR/moderation"
