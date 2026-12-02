#!/usr/bin/env bash
set -euo pipefail

REPO="${AGENTONE_REPO:-pangpangpang0205/agentone}"
INSTALL_DIR="${AGENTONE_INSTALL_DIR:-/Applications}"
APP_NAME="Agentone.app"
TARGET_APP="${INSTALL_DIR}/${APP_NAME}"
REQUESTED_TAG="${1:-${AGENTONE_VERSION:-}}"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "Error: Agentone only supports macOS." >&2
  exit 1
fi

RAW_ARCH="$(uname -m)"
case "$RAW_ARCH" in
arm64) ARCH="arm64" ;;
x86_64) ARCH="x86_64" ;;
*)
  echo "Error: Unsupported macOS architecture: ${RAW_ARCH}" >&2
  exit 1
  ;;
esac

if [[ -n "$REQUESTED_TAG" ]]; then
  TAG="${REQUESTED_TAG#v}"
  TAG="v${TAG}"
else
  echo "[1/4] Resolving latest Agentone release..."
  LATEST_URL="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest")"
  TAG="${LATEST_URL##*/}"
  if [[ -z "$TAG" || "$TAG" == "releases" || "$TAG" == "latest" ]]; then
    echo "Error: Could not resolve latest release tag from ${REPO}." >&2
    exit 1
  fi
fi

VERSION="${TAG#v}"
ZIP_NAME="Agentone-${VERSION}-macos-${ARCH}.zip"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
ZIP_URL="${BASE_URL}/${ZIP_NAME}"
SUMS_URL="${BASE_URL}/SHA256SUMS.txt"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "[2/4] Downloading ${ZIP_NAME} (${TAG})..."
curl -fL --progress-bar "$ZIP_URL" -o "${TMP_DIR}/${ZIP_NAME}"

if curl -fsSL "$SUMS_URL" -o "${TMP_DIR}/SHA256SUMS.txt" 2>/dev/null; then
  EXPECTED_SHA="$(awk -v f="$ZIP_NAME" '$2 == f || $2 == "*"f { print $1; exit }' "${TMP_DIR}/SHA256SUMS.txt")"
  if [[ -n "$EXPECTED_SHA" ]]; then
    ACTUAL_SHA="$(shasum -a 256 "${TMP_DIR}/${ZIP_NAME}" | awk '{ print $1 }')"
    if [[ "$EXPECTED_SHA" != "$ACTUAL_SHA" ]]; then
      echo "Error: SHA256 mismatch for ${ZIP_NAME}!" >&2
      echo "  Expected: ${EXPECTED_SHA}" >&2
      echo "  Actual:   ${ACTUAL_SHA}" >&2
      exit 1
    fi
    echo "      SHA256 verified (${ACTUAL_SHA:0:12}...)"
  fi
fi

echo "[3/4] Extracting ${APP_NAME}..."
ditto -x -k "${TMP_DIR}/${ZIP_NAME}" "${TMP_DIR}/extract"
if [[ ! -d "${TMP_DIR}/extract/${APP_NAME}" ]]; then
  echo "Error: ${APP_NAME} not found inside ${ZIP_NAME}." >&2
  exit 1
fi

if pgrep -x "Agentone" >/dev/null 2>&1; then
  echo "      Closing running Agentone instance..."
  osascript -e 'tell application "Agentone" to quit' >/dev/null 2>&1 || true
  for _ in 1 2 3 4 5 6; do
    pgrep -x "Agentone" >/dev/null 2>&1 || break
    sleep 0.5
  done
  if pgrep -x "Agentone" >/dev/null 2>&1; then
    killall Agentone >/dev/null 2>&1 || true
  fi
fi

echo "[4/4] Installing to ${TARGET_APP}..."
if [[ -w "$INSTALL_DIR" ]]; then
  rm -rf "$TARGET_APP"
  mv "${TMP_DIR}/extract/${APP_NAME}" "$TARGET_APP"
  xattr -cr "$TARGET_APP" 2>/dev/null || true
else
  echo "      Administrator privileges required to write to ${INSTALL_DIR}..."
  sudo rm -rf "$TARGET_APP"
  sudo mv "${TMP_DIR}/extract/${APP_NAME}" "$TARGET_APP"
  sudo xattr -cr "$TARGET_APP" 2>/dev/null || true
fi

echo ""
echo "Installed Agentone ${TAG} (${ARCH}) -> ${TARGET_APP}"
echo "Launch with: open -a Agentone"
