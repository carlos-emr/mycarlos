#!/usr/bin/env bash
# Issue a FAKE test portal server certificate from the FAKE test root, for a LAN address.
#
#   test-pki/issue-portal-test-cert.sh --out DIR HOST [HOST ...]
#
# HOST is an IPv4 address or a DNS name (for example 192.168.1.20 or my-pc.local). `localhost` and
# 127.0.0.1 are always added. Needs openssl 1.1.1 or newer.
#
# The root is the one a DEBUG build of myCarlos trusts (src-tauri/tests/fixtures/portal-test-pki/ca.der.b64,
# bundled by `npm run android:secure` into the debug source set only). Its key is test-pki/ca.pkcs8.b64
# (base64 of the PKCS#8 DER): FAKE, test-only, and public on purpose. See test-pki/README.md.
#
# Writes into DIR: server.key (mode 600), server.pem, chain.pem (server + root, what a server should send),
# ca.pem (the root, to install into a browser, an iOS profile or a desktop trust store). Keep DIR outside git.
#
# Options: --ca-key FILE (a PEM key instead of the bundled one), --days N (default 90).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DER_B64="$HERE/../src-tauri/tests/fixtures/portal-test-pki/ca.der.b64"
KEY_B64="$HERE/ca.pkcs8.b64"

usage() { sed -n '2,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 2; }

out=""; days=90; ca_key_pem=""; hosts=()
while [ $# -gt 0 ]; do
  case "$1" in
    --out) out="$2"; shift 2 ;;
    --days) days="$2"; shift 2 ;;
    --ca-key) ca_key_pem="$2"; shift 2 ;;
    -h|--help) usage ;;
    -*) echo "unknown option $1" >&2; usage ;;
    *) hosts+=("$1"); shift ;;
  esac
done
[ -n "$out" ] && [ ${#hosts[@]} -gt 0 ] || usage

umask 077
mkdir -p "$out"
work="$(mktemp -d "${TMPDIR:-/tmp}/portal-test-cert.XXXXXX")"
trap 'rm -rf "$work"' EXIT

# 1. The root certificate, from the repository's base64 DER, and a guard that it is the FAKE one.
tr -d ' \n' < "$ROOT_DER_B64" | base64 -d > "$work/ca.der"
openssl x509 -inform DER -in "$work/ca.der" -out "$work/ca.pem"
case "$(openssl x509 -in "$work/ca.pem" -noout -subject)" in
  *"FAKE myCarlos loopback test root"*) ;;
  *) echo "that is not the FAKE test root" >&2; exit 1 ;;
esac

# 2. The key, and proof it belongs to that root (same public key).
if [ -z "$ca_key_pem" ]; then
  tr -d ' \n' < "$KEY_B64" | base64 -d | openssl pkey -inform DER -out "$work/ca.key.pem"
  ca_key_pem="$work/ca.key.pem"
fi
want="$(openssl x509 -in "$work/ca.pem" -noout -pubkey | openssl pkey -pubin -outform DER | sha256sum | cut -d' ' -f1)"
have="$(openssl pkey -in "$ca_key_pem" -pubout -outform DER 2>/dev/null | sha256sum | cut -d' ' -f1)"
[ "$want" = "$have" ] || { echo "that key does not belong to the FAKE test root" >&2; exit 1; }
# Only now is anything written to DIR: a mismatch above leaves it untouched.
cp "$work/ca.pem" "$out/ca.pem"

# 3. Subject alternative names: an IP needs an IP entry, a name a DNS entry; localhost is always there.
san="DNS:localhost,IP:127.0.0.1"
for h in "${hosts[@]}"; do
  if [[ "$h" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then san="$san,IP:$h"; else san="$san,DNS:$h"; fi
done
cat > "$work/ext.cnf" <<EOF
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = serverAuth
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
subjectAltName = $san
EOF

# 4. A new ECDSA P-256 key and a short-lived leaf (90 days by default: every platform accepts it).
openssl ecparam -name prime256v1 -genkey -noout -out "$out/server.key"
chmod 600 "$out/server.key"
openssl req -new -key "$out/server.key" -subj "/CN=FAKE myCarlos test portal" -out "$work/server.csr"
openssl x509 -req -in "$work/server.csr" -CA "$out/ca.pem" -CAkey "$ca_key_pem" -CAcreateserial \
  -CAserial "$work/ca.srl" -days "$days" -sha256 -extfile "$work/ext.cnf" -out "$out/server.pem" > /dev/null 2>&1
cat "$out/server.pem" "$out/ca.pem" > "$out/chain.pem"

# 5. Check it the way a client would: the chain, and every host name or address. The root is name-constrained
#    (see test-pki/README.md): a host outside its permitted names is refused here, not by the phone later.
if ! openssl verify -CAfile "$out/ca.pem" "$out/server.pem" > /dev/null 2>&1; then
  echo "the certificate does not verify under the FAKE root. The root only vouches for localhost, *.local, *.test," >&2
  echo "127.0.0.0/8, 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16 and 169.254.0.0/16: check the host names and addresses." >&2
  exit 1
fi
for h in "${hosts[@]}" localhost; do
  if [[ "$h" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    openssl verify -CAfile "$out/ca.pem" -verify_ip "$h" "$out/server.pem" > /dev/null
  else
    openssl verify -CAfile "$out/ca.pem" -verify_hostname "$h" "$out/server.pem" > /dev/null
  fi
done
echo "issued (FAKE, $days days): $out/server.pem, key $out/server.key, root $out/ca.pem"
openssl x509 -in "$out/server.pem" -noout -subject -issuer -dates -ext subjectAltName,extendedKeyUsage
