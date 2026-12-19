#!/usr/bin/env bash
# Generate the lab CA and a *.localhost server certificate (v0.3.1).
#
# The lab CA is trusted ONLY inside the isolated Wine prefix (and any
# lab tooling that explicitly opts in). No system trust store is
# modified. Certificate verification is never disabled: clients
# validate this CA like any properly-issued certificate.
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CERTS="$LAB_DIR/work/certs"
mkdir -p "$CERTS"
cd "$CERTS"

if [[ ! -f lab-ca.key ]]; then
  openssl genrsa -out lab-ca.key 4096 2>/dev/null
  openssl req -x509 -new -nodes -key lab-ca.key -sha256 -days 3650 \
    -subj "/CN=Nagoya Lab CA/O=Nagoya Client Lab" \
    -out lab-ca.crt
  echo "lab CA created"
fi

if [[ ! -f lab-server.crt ]]; then
  openssl genrsa -out lab-server.key 2048 2>/dev/null
  openssl req -new -key lab-server.key -out lab-server.csr \
    -subj "/CN=c.localhost/O=Nagoya Client Lab"
  cat > lab-server.ext << 'EOF'
subjectAltName=DNS:localhost,DNS:*.localhost,DNS:c.localhost,DNS:osu.localhost,DNS:a.localhost,DNS:s.localhost,DNS:b.localhost,DNS:assets.localhost
basicConstraints=CA:FALSE
keyUsage=digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
EOF
  openssl x509 -req -in lab-server.csr -CA lab-ca.crt -CAkey lab-ca.key \
    -CAcreateserial -out lab-server.crt -days 825 -sha256 \
    -extfile lab-server.ext
  echo "lab server certificate created"
fi

openssl x509 -in lab-server.crt -noout -subject -ext subjectAltName | head -4
