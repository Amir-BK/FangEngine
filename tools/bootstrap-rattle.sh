#!/bin/bash
# Builds the Rattle compiler inside the "rattle" WSL distro (run as root).
# Usage (from Windows): wsl -d rattle -u root -- bash /mnt/d/Rattlesnake/tools/bootstrap-rattle.sh
# Log: /root/bootstrap.log   Result: /root/rattle/rattle/build/rattle
set -euo pipefail
COMMIT=3237c1496bb7566637d2bacf51c67d8c984d4e56
export DEBIAN_FRONTEND=noninteractive

apt-get update -qq
apt-get install -y -qq build-essential git curl ca-certificates python3 pkg-config unzip zip xz-utils musl-tools >/dev/null

if ! command -v bazel >/dev/null; then
  curl -fsSL -o /usr/local/bin/bazel https://github.com/bazelbuild/bazelisk/releases/latest/download/bazelisk-linux-amd64
  chmod +x /usr/local/bin/bazel
fi
if [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --default-toolchain none --profile minimal
fi
source "$HOME/.cargo/env"

cd /root
if [ ! -d rattle/.git ]; then
  git clone -q https://github.com/anthropics/rattle.git rattle
fi
cd rattle
git checkout -q "$COMMIT"
(cd antt && rustup target add x86_64-unknown-linux-musl)
cd rattle
echo "=== bootstrap start $(date -Is) ==="
./bootstrap.sh
echo "=== bootstrap done $(date -Is) ==="
