#!/usr/bin/env bash
set -euo pipefail

export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="Agentone"
BUNDLE_ID="dev.agentone.app"
VERSION="${APP_VERSION:-0.1.0}"
CARGO_TARGET="${CARGO_TARGET:-}"
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/${APP_NAME}.app"
CONTENTS_DIR="$APP_BUNDLE/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RES_DIR="$CONTENTS_DIR/Resources"

echo "[1/4] Compiling release binary..."
cd "$ROOT_DIR"
if [[ -n "$CARGO_TARGET" ]]; then
  cargo build --release -p agentone --target "$CARGO_TARGET"
  BIN_PATH="$ROOT_DIR/target/${CARGO_TARGET}/release/agentone"
else
  cargo build --release -p agentone
  BIN_PATH="$ROOT_DIR/target/release/agentone"
fi

echo "[2/4] Generating macOS AppIcon.icns..."
TMP_ICON_DIR="$(mktemp -d)"
python3 - "$TMP_ICON_DIR/icon_1024.png" <<'PYEOF'
import math, struct, sys, zlib

out_path = sys.argv[1]
W = H = 1024

def clamp(v, lo=0.0, hi=1.0):
    return max(lo, min(hi, v))

def sd_rounded_box(px, py, bx, by, r):
    qx = abs(px) - bx + r
    qy = abs(py) - by + r
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r

def dist_seg(px, py, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    t = clamp((wx * vx + wy * vy) / (vx * vx + vy * vy))
    return math.hypot(px - (ax + t * vx), py - (ay + t * vy))

rows = []
for y in range(H):
    row = bytearray(W * 4)
    ny = (y / (H - 1)) * 2.0 - 1.0
    for x in range(W):
        nx = (x / (W - 1)) * 2.0 - 1.0
        d = sd_rounded_box(nx, ny, 0.86, 0.86, 0.36)
        if d > 0.008:
            continue
        alpha = clamp((0.008 - d) / 0.016)
        t = clamp((ny + 0.86) / 1.72)
        r = 28 * (1 - t) + 16 * t
        g = 35 * (1 - t) + 19 * t
        b = 56 * (1 - t) + 29 * t
        glow = math.exp(-((nx * 1.4) ** 2 + ((ny + 0.55) * 1.5) ** 2) * 2.2)
        r += 26 * glow
        g += 46 * glow
        b += 84 * glow
        if -0.025 < d <= 0.0:
            edge = 1.0 - abs(d + 0.012) / 0.013
            r += 48 * clamp(edge)
            g += 68 * clamp(edge)
            b += 110 * clamp(edge)
        d1 = min(
            dist_seg(nx, ny, -0.40, -0.30, -0.06, 0.0),
            dist_seg(nx, ny, -0.40,  0.30, -0.06, 0.0),
        )
        d2 = min(
            dist_seg(nx, ny, -0.02, -0.30,  0.32, 0.0),
            dist_seg(nx, ny, -0.02,  0.30,  0.32, 0.0),
        )
        stroke = 0.088
        for idx, dc in enumerate((d1, d2)):
            if dc < stroke + 0.012:
                cov = clamp((stroke + 0.012 - dc) / 0.016)
                cr, cg, cb = (88.0, 166.0, 255.0) if idx == 0 else (230.0, 238.0, 252.0)
                r = r * (1 - cov) + cr * cov
                g = g * (1 - cov) + cg * cov
                b = b * (1 - cov) + cb * cov
        off = x * 4
        row[off] = int(clamp(r / 255.0) * 255)
        row[off + 1] = int(clamp(g / 255.0) * 255)
        row[off + 2] = int(clamp(b / 255.0) * 255)
        row[off + 3] = int(alpha * 255)
    rows.append(b"\x00" + bytes(row))

def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

ihdr = struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0)
idat = zlib.compress(b"".join(rows), 6)
with open(out_path, "wb") as f:
    f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b""))
PYEOF

sips -z 128 128 "$TMP_ICON_DIR/icon_1024.png" --out "$TMP_ICON_DIR/icon_128.png" >/dev/null
sips -z 256 256 "$TMP_ICON_DIR/icon_1024.png" --out "$TMP_ICON_DIR/icon_256.png" >/dev/null
sips -z 512 512 "$TMP_ICON_DIR/icon_1024.png" --out "$TMP_ICON_DIR/icon_512.png" >/dev/null

rm -rf "$APP_BUNDLE"
mkdir -p "$MACOS_DIR" "$RES_DIR"

python3 - "$TMP_ICON_DIR" "$RES_DIR/AppIcon.icns" <<'PYEOF'
import os, struct, sys

tmp_dir, out_icns = sys.argv[1], sys.argv[2]
entries = [
    (b"ic07", "icon_128.png"),
    (b"ic08", "icon_256.png"),
    (b"ic09", "icon_512.png"),
    (b"ic10", "icon_1024.png"),
]
body = bytearray()
for tag, fname in entries:
    data = open(os.path.join(tmp_dir, fname), "rb").read()
    body += tag + struct.pack(">I", len(data) + 8) + data
with open(out_icns, "wb") as f:
    f.write(b"icns" + struct.pack(">I", len(body) + 8) + body)
PYEOF
rm -rf "$TMP_ICON_DIR"

echo "[3/4] Assembling ${APP_BUNDLE}..."
cp "$BIN_PATH" "$MACOS_DIR/$APP_NAME"
chmod +x "$MACOS_DIR/$APP_NAME"

cat > "$CONTENTS_DIR/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleExecutable</key>
  <string>${APP_NAME}</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
  <key>NSAppleEventsUsageDescription</key>
  <string>Agentone 需要使用 macOS 窗口控制能力与原生 Gemini App 左右分屏。</string>
</dict>
</plist>
EOF

SIGN_IDENTITY="${CODESIGN_IDENTITY:-}"
if [[ -z "$SIGN_IDENTITY" ]]; then
  if security find-identity -v -p codesigning 2>/dev/null | grep -Fq '"Agentone Local Dev"'; then
    SIGN_IDENTITY="Agentone Local Dev"
  fi
fi

if [[ -n "$SIGN_IDENTITY" ]]; then
  echo "[4/4] Codesigning ${APP_BUNDLE} with identity '${SIGN_IDENTITY}'..."
  codesign --force --deep --sign "$SIGN_IDENTITY" "$APP_BUNDLE"
else
  echo "[4/4] Ad-hoc codesigning ${APP_BUNDLE}..."
  codesign --force --deep --sign - "$APP_BUNDLE"
fi

echo "DONE: ${APP_BUNDLE}"
ls -lh "$MACOS_DIR/$APP_NAME" "$RES_DIR/AppIcon.icns"
