#!/usr/bin/env bash
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

# End-to-end TLS smoke test for Atalanta's `http` API step.
#
# Starts a local Python HTTPS server on 127.0.0.1 with a real CA + leaf cert
# for 127.0.0.1, runs tests/api/local-tls.yaml twice:
#   1. with SSL_CERT_FILE pointing at the CA -> must PASS
#   2. without SSL_CERT_FILE             -> must FAIL (leaf not in Mozilla roots)
#
# Exits 0 on PASS, non-zero on FAIL. Prints a final "PASS" / "FAIL" line.
set -euo pipefail

cd "$(dirname "$0")/.."

ATALANTA="${ATALANTA:-target/debug/atalanta}"
SUITE="tests/api/local-tls.yaml"
FIXTURE="tests/api/fixture_server.py"

if ! command -v openssl >/dev/null 2>&1; then
    echo "FAIL: openssl not found on PATH" >&2
    exit 2
fi
if [[ ! -x "$ATALANTA" && ! -x "$(command -v atalanta 2>/dev/null)" ]]; then
    echo "FAIL: atalanta binary not found ($ATALANTA or on PATH)" >&2
    echo "  build it first: cargo build --bin atalanta-cli" >&2
    exit 2
fi

WORK="$(mktemp -d)"
# shellcheck disable=SC2154  # rc is assigned inside the trap
trap 'rc=$?; [[ -n "${SERVER_PID:-}" ]] && kill "$SERVER_PID" 2>/dev/null || true; rm -rf "$WORK"; exit $rc' EXIT

mkdir -p "$WORK/ca"

# --- CA + leaf cert for 127.0.0.1 ---
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$WORK/ca/ca.key" \
    -out "$WORK/ca/ca.crt" -days 1 -subj "/CN=atalanta-tls-ca" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign" >/dev/null 2>&1

openssl req -newkey rsa:2048 -nodes -keyout "$WORK/leaf.key" \
    -out "$WORK/leaf.csr" -subj "/CN=localhost" >/dev/null 2>&1

cat > "$WORK/leaf.ext" <<EOF
authorityKeyIdentifier=keyid,issuer
basicConstraints=CA:FALSE
keyUsage=digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
subjectAltName=IP:127.0.0.1,DNS:localhost
EOF

openssl x509 -req -in "$WORK/leaf.csr" -CA "$WORK/ca/ca.crt" -CAkey "$WORK/ca/ca.key" \
    -CAcreateserial -out "$WORK/leaf.crt" -days 1 -sha256 \
    -extfile "$WORK/leaf.ext" >/dev/null 2>&1

# --- pick a free port ---
PORT="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')"
API_BASE="https://127.0.0.1:$PORT"

# --- start the fixture server ---
python3 "$FIXTURE" "$PORT" "$WORK/leaf.crt" "$WORK/leaf.key" >"$WORK/server.log" 2>&1 &
SERVER_PID=$!

# wait until it accepts a connection
for _ in $(seq 1 50); do
    if python3 - "$PORT" "$WORK/ca/ca.crt" <<'PY' >/dev/null 2>&1
import socket, ssl, sys
port = int(sys.argv[1])
ctx = ssl.create_default_context(cafile=sys.argv[2])
s = ctx.wrap_socket(socket.create_connection(("127.0.0.1", port), timeout=1))
s.close()
sys.exit(0)
PY
    then
        break
    fi
    sleep 0.1
done

if ! kill -0 "$SERVER_PID" 2>/dev/null; then
    echo "FAIL: fixture server exited early:" >&2
    cat "$WORK/server.log" >&2
    exit 2
fi

fail=0

run_once() {
    local label="$1"; shift
    local ssl_file="$1"; shift
    if [[ -n "$ssl_file" ]]; then
        SSL_CERT_FILE="$ssl_file" API_BASE="$API_BASE" "$ATALANTA" run "$SUITE" >"$WORK/out-$label.txt" 2>&1
    else
        env -u SSL_CERT_FILE API_BASE="$API_BASE" "$ATALANTA" run "$SUITE" >"$WORK/out-$label.txt" 2>&1
    fi
}

echo "== run 1: with SSL_CERT_FILE (should PASS) =="
set +e
run_once tls-SSL "$WORK/ca/ca.crt"
rc1=$?
set -e
if [[ $rc1 -eq 0 ]]; then
    echo "run 1 PASS"
else
    echo "run 1 FAIL:"
    cat "$WORK/out-tls-SSL.txt" >&2
    fail=1
fi

echo "== run 2: without SSL_CERT_FILE (should FAIL) =="
set +e
run_once tls-none ""
rc2=$?
set -e
if [[ $rc2 -eq 1 ]] && grep -qiE "certificate|UnknownIssuer|tls" "$WORK/out-tls-none.txt"; then
    echo "run 2 FAIL (expected: certificate rejected)"
else
    echo "run 2 should have failed on the certificate (exit $rc2):"
    cat "$WORK/out-tls-none.txt" >&2
    fail=1
fi

# --- through an intercepting proxy (mitmproxy), when one is available ---
# MITMDUMP names the command (e.g. "uvx --from mitmproxy mitmdump").
MITMDUMP="${MITMDUMP:-$(command -v mitmdump || true)}"
if [[ -n "$MITMDUMP" ]]; then
    PPORT="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')"
    mkdir -p "$WORK/mitm"
    # shellcheck disable=SC2086
    $MITMDUMP --listen-host 127.0.0.1 -p "$PPORT" --set confdir="$WORK/mitm" \
        --set ssl_verify_upstream_trusted_ca="$WORK/ca/ca.crt" --set flow_detail=1 \
        >"$WORK/proxy.log" 2>&1 &
    PROXY_PID=$!
    trap 'rc=$?; kill "${SERVER_PID:-}" "${PROXY_PID:-}" 2>/dev/null || true; rm -rf "$WORK"; exit $rc' EXIT
    for _ in $(seq 1 300); do
        [[ -f "$WORK/mitm/mitmproxy-ca-cert.pem" ]] && nc -z 127.0.0.1 "$PPORT" 2>/dev/null && break
        sleep 0.1
    done
    via_proxy() {
        HTTPS_PROXY="http://127.0.0.1:$PPORT" NO_PROXY="" no_proxy="" SSL_CERT_FILE="$1" \
            API_BASE="$API_BASE" "$ATALANTA" run "$SUITE" >"$WORK/out-$2.txt" 2>&1
    }
    echo "== run 3: through mitmproxy, trusting its CA (should PASS) =="
    set +e; via_proxy "$WORK/mitm/mitmproxy-ca-cert.pem" proxy-ok; rc3=$?; set -e
    if [[ $rc3 -eq 0 ]] && grep -q "/json" "$WORK/proxy.log"; then
        echo "run 3 PASS (requests seen by the proxy)"
    else
        echo "run 3 FAIL (exit $rc3):"; cat "$WORK/out-proxy-ok.txt" "$WORK/proxy.log" >&2; fail=1
    fi
    echo "== run 4: through mitmproxy, trusting only the server's CA (should FAIL) =="
    set +e; via_proxy "$WORK/ca/ca.crt" proxy-bad; rc4=$?; set -e
    if [[ $rc4 -eq 1 ]] && grep -qiE "certificate|UnknownIssuer|tls" "$WORK/out-proxy-bad.txt"; then
        echo "run 4 FAIL (expected: the proxy's certificate rejected)"
    else
        echo "run 4 should have failed on the proxy's certificate (exit $rc4):"; cat "$WORK/out-proxy-bad.txt" >&2; fail=1
    fi
else
    echo "(no mitmdump: proxy runs skipped; set MITMDUMP to run them)"
fi

if [[ $fail -eq 0 ]]; then
    echo "PASS"
else
    echo "FAIL"
fi
exit $fail
