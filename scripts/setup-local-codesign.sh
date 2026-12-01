#!/usr/bin/env bash
set -euo pipefail

CERT_NAME="${1:-Agentone Local Dev}"
KEYCHAIN="${HOME}/Library/Keychains/login.keychain-db"

if security find-identity -v -p codesigning 2>/dev/null | grep -Fq "\"${CERT_NAME}\""; then
  echo "已存在代码签名证书：${CERT_NAME}"
  security find-identity -v -p codesigning | grep -F "\"${CERT_NAME}\""
  exit 0
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

cat > "${TMP_DIR}/cert.cfg" <<EOF
[ req ]
default_bits       = 2048
distinguished_name = req_distinguished_name
prompt             = no
x509_extensions    = v3_code_sign

[ req_distinguished_name ]
CN = ${CERT_NAME}

[ v3_code_sign ]
basicConstraints = critical, CA:false
keyUsage         = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
EOF

echo "[1/3] 生成 10 年期本地自签名代码签名证书 (${CERT_NAME})..."
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
  -config "${TMP_DIR}/cert.cfg" \
  -keyout "${TMP_DIR}/key.pem" \
  -out "${TMP_DIR}/cert.pem" 2>/dev/null

openssl pkcs12 -export -legacy \
  -inkey "${TMP_DIR}/key.pem" \
  -in "${TMP_DIR}/cert.pem" \
  -passout pass:agentone-local-tmp \
  -out "${TMP_DIR}/cert.p12"

echo "[2/3] 导入证书到登录钥匙串（可能需要输入开机密码或触控 ID）..."
security import "${TMP_DIR}/cert.p12" -k "${KEYCHAIN}" -P "agentone-local-tmp" \
  -T /usr/bin/codesign -T /usr/bin/security

echo "[3/3] 设置该证书对代码签名受信任..."
security add-trusted-cert -d -r trustRoot -p codeSign -k "${KEYCHAIN}" "${TMP_DIR}/cert.pem"

echo ""
echo "完成！当前可用代码签名证书："
security find-identity -v -p codesigning | grep -F "\"${CERT_NAME}\"" || true
echo "接下来直接运行 ./scripts/bundle-macos.sh 即可自动使用该证书签名。"
