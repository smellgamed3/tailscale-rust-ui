#!/usr/bin/env bash
set -euo pipefail

VERSION="v1.106.7"
TARGET="all"
SRC_DIR="_tailscale-src"
OUT_DIR="src-tauri/binaries"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      VERSION="$2"
      shift 2
      ;;
    --target)
      TARGET="$2"
      shift 2
      ;;
    --src-dir)
      SRC_DIR="$2"
      shift 2
      ;;
    --out-dir)
      OUT_DIR="$2"
      shift 2
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [[ "$VERSION" == "latest" ]]; then
  VERSION="$(curl -fsSL https://api.github.com/repos/tailscale/tailscale/releases/latest | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)"
  if [[ -z "$VERSION" ]]; then
    echo "Failed to resolve latest Tailscale release tag" >&2
    exit 1
  fi
fi

echo "==> Tailscale version: $VERSION"

if [[ -d "$SRC_DIR/.git" ]]; then
  CURRENT_TAG="$(git -C "$SRC_DIR" describe --tags --exact-match 2>/dev/null || true)"
  if [[ "$CURRENT_TAG" != "$VERSION" ]]; then
    echo "==> Updating $SRC_DIR from '$CURRENT_TAG' to '$VERSION'"
    git -C "$SRC_DIR" fetch --depth 1 origin tag "$VERSION"
    git -C "$SRC_DIR" checkout --force FETCH_HEAD
  fi
else
  rm -rf "$SRC_DIR"
  git clone --depth 1 --branch "$VERSION" https://github.com/tailscale/tailscale.git "$SRC_DIR"
fi

mkdir -p "$OUT_DIR"
OUT_DIR_ABS="$(cd "$OUT_DIR" && pwd)"

pushd "$SRC_DIR" >/dev/null
eval "$(CGO_ENABLED=0 GOOS="$(go env GOHOSTOS)" GOARCH="$(go env GOHOSTARCH)" go run ./cmd/mkversion)"
echo "==> mkversion: short=${VERSION_SHORT} long=${VERSION_LONG} hash=${VERSION_GIT_HASH}"
LDFLAGS="-w -s -X tailscale.com/version.longStamp=${VERSION_LONG} -X tailscale.com/version.shortStamp=${VERSION_SHORT} -X tailscale.com/version.gitCommitStamp=${VERSION_GIT_HASH}"

build_one() {
  local triple="$1"
  local out_file="${OUT_DIR_ABS}/tailscaled-${triple}"
  echo "==> Building ${out_file}"
  case "$triple" in
    aarch64-apple-darwin)
      CGO_ENABLED=1 GOOS=darwin GOARCH=arm64 \
        CC="clang -arch arm64" CXX="clang++ -arch arm64" \
        CGO_CFLAGS="-arch arm64" CGO_LDFLAGS="-arch arm64" \
        go build -tags=ts_include_cli -trimpath -ldflags "$LDFLAGS" -o "$out_file" ./cmd/tailscaled
      ;;
    x86_64-apple-darwin)
      CGO_ENABLED=1 GOOS=darwin GOARCH=amd64 \
        CC="clang -arch x86_64" CXX="clang++ -arch x86_64" \
        CGO_CFLAGS="-arch x86_64" CGO_LDFLAGS="-arch x86_64" \
        go build -tags=ts_include_cli -trimpath -ldflags "$LDFLAGS" -o "$out_file" ./cmd/tailscaled
      ;;
    x86_64-unknown-linux-gnu)
      CGO_ENABLED=0 GOOS=linux GOARCH=amd64 \
        go build -tags=ts_include_cli -trimpath -ldflags "$LDFLAGS" -o "$out_file" ./cmd/tailscaled
      ;;
    aarch64-unknown-linux-gnu)
      CGO_ENABLED=0 GOOS=linux GOARCH=arm64 \
        go build -tags=ts_include_cli -trimpath -ldflags "$LDFLAGS" -o "$out_file" ./cmd/tailscaled
      ;;
    *)
      echo "Unsupported target: $triple" >&2
      exit 1
      ;;
  esac
  chmod +x "$out_file"
  file "$out_file"
  ls -lh "$out_file"

  local host_arch
  host_arch="$(uname -m)"
  if [[ ( "$triple" == "aarch64-apple-darwin" && "$host_arch" == "arm64" ) || \
        ( "$triple" == "x86_64-apple-darwin" && "$host_arch" == "x86_64" ) ]]; then
    echo "==> Verifying native binary $triple"
    "$out_file" --version
    TS_BE_CLI=true "$out_file" version --help >/dev/null
  fi
}

case "$TARGET" in
  all)
    if [[ "$(uname -s)" == "Darwin" ]]; then
      build_one aarch64-apple-darwin
      build_one x86_64-apple-darwin
    else
      build_one x86_64-unknown-linux-gnu
    fi
    ;;
  *)
    build_one "$TARGET"
    ;;
esac

popd >/dev/null
echo "==> Done."
