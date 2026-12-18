#!/usr/bin/env bash
# The CARLOS (VM) side of the FAKE three-piece test set-up in the getting-started guide. Run it in the test VM
# where the carlos-emr package is installed, after three-piece-computer.sh copied its files to your home folder.
# FAKE data and a VM used for nothing else only: it adds the FAKE test root to the VM's trusted authorities.
#
#   bash ~/three-piece-vm.sh setup
#       Adds ~/carlos-portal.properties to /etc/carlos-emr/carlos.properties (replacing the same settings from an
#       earlier run), trusts ~/ca.pem, makes the clinic's document signing key, document ID secret and sealing
#       keyring (kept if they exist), registers the signing key as the clinic's public key, installs the mail
#       catcher and adds CARLOS's LOCAL email sender, then restarts CARLOS. Asks for your password (sudo).
#   bash ~/three-piece-vm.sh mail
#       Runs the mail catcher on 127.0.0.1:2525; every message lands in ~/fake-mail. Leave it running.
#   bash ~/three-piece-vm.sh check
#       Checks the portal answers through the tunnel and CARLOS's settings are in place.
#
# Still done by hand in CARLOS: the clinic email footer (Administration > Emails > Configure Email).
set -euo pipefail

# The two overrides are for testing this script outside a VM; leave them unset.
CONF_DIR="${CARLOS_THREE_CONF_DIR:-/etc/carlos-emr}"
CA_DIR="${CARLOS_THREE_CA_DIR:-/usr/local/share/ca-certificates}"
CONF=$CONF_DIR/carlos.properties
CLINIC_ID=fake-clinic-1
SENDER=fake.clinic@example.com
MAIL_PORT=2525

usage() { awk 'NR > 1 && !/^#/ {exit} NR > 1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"; exit 2; }
die() { echo "three-piece: $*" >&2; exit 1; }
say() { printf '\n== %s\n' "$*"; }

setup() {
  [ -s "$HOME/carlos-portal.properties" ] || die "no ~/carlos-portal.properties: run three-piece-computer.sh setup --vm on your computer"
  [ -s "$HOME/ca.pem" ] || die "no ~/ca.pem: run three-piece-computer.sh setup --vm on your computer"
  [ -f "$CONF" ] || sudo test -f "$CONF" || die "no $CONF: install the carlos-emr package first"
  command -v carlos-ctl >/dev/null || die "carlos-ctl is missing: install the carlos-emr package first"
  [ "$(grep -E '^[[:space:]]*patient_portal\.mycarlos\.mode[[:space:]]*=' "$HOME/carlos-portal.properties")" = "patient_portal.mycarlos.mode=demo" ] \
    || die "~/carlos-portal.properties is not the FAKE test file (it must set patient_portal.mycarlos.mode=demo, once)"

  say "CARLOS settings"
  sudo cp -p "$CONF" "$CONF.before-three-piece"
  # Drop any setting the new file sets (an earlier run), then append the file.
  sudo python3 - "$CONF" "$HOME/carlos-portal.properties" <<'PY'
import sys
conf, new = sys.argv[1], sys.argv[2]
new_lines = open(new).read().splitlines()
keys = {l.split("=", 1)[0].strip() for l in new_lines if "=" in l and not l.lstrip().startswith("#")}
kept = [l for l in open(conf).read().splitlines()
        if not ("=" in l and l.split("=", 1)[0].strip() in keys) and l.strip() != new_lines[0].strip()]
while kept and not kept[-1].strip():
    kept.pop()
open(conf, "w").write("\n".join(kept + [""] + new_lines) + "\n")
print(f"{len(keys)} settings written; the previous file is {conf}.before-three-piece")
PY
  chmod 600 "$HOME/carlos-portal.properties"   # kept, so setup can run again; it holds test secrets

  say "Trust the FAKE test root"
  sudo cp "$HOME/ca.pem" "$CA_DIR/fake-mycarlos-test-root.crt"
  sudo update-ca-certificates | tail -1
  keytool -list -cacerts -storepass changeit -alias debian:fake-mycarlos-test-root.pem >/dev/null 2>&1 \
    && echo "Java trusts it" || echo "WARNING: Java does not list it yet; check that ca-certificates-java is installed"

  say "Clinic signing key, document ID secret and sealing keyring"
  # shellcheck disable=SC2016
  sudo bash -c 'set -e; umask 077; cd '"$CONF_DIR"'
if grep -q "^pdf.signing.keystore.password=" carlos.properties && [ -s pdf-signing.p12 ]; then
  echo "kept the existing signing key"
else
  PDFPASS=$(openssl rand -hex 24)
  rm -f pdf-signing.p12
  keytool -genkeypair -alias carlos-pdf-signing -keyalg EC -groupname secp256r1 -sigalg SHA256withECDSA -validity 365 -dname "CN=FAKE Test Clinic document signing, O=FAKE Test Clinic" -storetype PKCS12 -keystore pdf-signing.p12 -storepass "$PDFPASS"
  # Replace only the keystore settings; an existing document ID secret is kept (documents already sent use it).
  sed -i -E "/^pdf\.signing\.(enabled|keystore\.path|keystore\.type|keystore\.password|key\.alias)=/d" carlos.properties
  printf "%s\n" "pdf.signing.enabled=true" "pdf.signing.keystore.path='"$CONF_DIR"'/pdf-signing.p12" "pdf.signing.keystore.type=PKCS12" "pdf.signing.keystore.password=$PDFPASS" "pdf.signing.key.alias=carlos-pdf-signing" >> carlos.properties
  grep -q "^pdf.signing.document_id.secret=" carlos.properties || echo "pdf.signing.document_id.secret=$(openssl rand -base64 32)" >> carlos.properties
  echo "made the signing key"
fi
if [ -s mycarlos-delivery.keyring ]; then
  echo "kept the existing sealing keyring"
else
  printf "format=1\ncurrent=1\nkey.1=%s\n" "$(openssl rand 32 | openssl base64 -A | tr "+/" "-_" | tr -d "=")" > mycarlos-delivery.keyring
  echo "made the sealing keyring"
fi
grep -q "^patient_portal.mycarlos.delivery.keyring_file=" carlos.properties || echo "patient_portal.mycarlos.delivery.keyring_file='"$CONF_DIR"'/mycarlos-delivery.keyring" >> carlos.properties
chown carlos:carlos pdf-signing.p12 mycarlos-delivery.keyring; chmod 600 pdf-signing.p12 mycarlos-delivery.keyring'

  say "Register the clinic's public key"
  local spki sql
  spki=$(sudo bash -c 'cd '"$CONF_DIR"' && keytool -exportcert -rfc -alias carlos-pdf-signing -keystore pdf-signing.p12 -storetype PKCS12 -storepass "$(sed -n "s/^pdf\.signing\.keystore\.password=//p" carlos.properties)"' \
    | openssl x509 -pubkey -noout | openssl pkey -pubin -outform der | openssl base64 -A)
  [ -n "$spki" ] || die "could not read the signing key's public half"
  local kid marker="$CONF_DIR/three-piece-clinic-key.kid"
  kid=$(printf '%s' "$spki" | openssl base64 -d -A | openssl dgst -sha256 -binary | openssl base64 -A | tr '+/' '-_' | tr -d '=')
  if [ "$(sudo cat "$marker" 2>/dev/null)" = "$kid" ]; then
    echo "kept: this signing key is already the clinic's key"
  else
  sql=$(python3 - "$spki" "$CLINIC_ID" <<'PY'
import base64, hashlib, json, sys
spki = base64.b64decode(sys.argv[1])
b64 = lambda data: base64.urlsafe_b64encode(data).rstrip(b"=").decode()
value = json.dumps({"schema_version": 1, "publication": None, "catalogue": {
    "schema_version": 1, "clinic_id": sys.argv[2], "generation": 1, "keys": [{
        "kid": b64(hashlib.sha256(spki).digest()), "spki": b64(spki), "status": "active",
        "replaces_kid": None, "replacement_signature": None}]}}, separators=(",", ":"))
print("DELETE FROM property WHERE name = 'mycarlos.clinic_public_key_inventory'; "
      "INSERT INTO property (name, value) VALUES ('mycarlos.clinic_public_key_inventory', X'%s');" % value.encode().hex())
PY
)
  sudo carlos-ctl db -e "$sql"
  printf '%s\n' "$kid" | sudo tee "$marker" > /dev/null
  echo "registered for clinic $CLINIC_ID"
  echo "If this VM was rebuilt and the portal still has the old VM's key, the portal refuses this one (key_missing):"
  echo "stop the portal, delete ~/carlos-three/portal.db on your computer, start the portal, and link the device again."
  fi

  say "Mail catcher and CARLOS's LOCAL email sender"
  python3 -c 'import aiosmtpd' 2>/dev/null || sudo apt-get install -y python3-aiosmtpd
  # Never delete the row: sent mail (emailLog) refers to it. Add it once; on a re-run, switch it back on.
  local details="{\\\"host\\\": \\\"127.0.0.1\\\", \\\"port\\\": \\\"$MAIL_PORT\\\"}"
  sudo carlos-ctl db -e "UPDATE emailConfig SET active = 1, configDetails = '$details' WHERE emailProvider = 'LOCAL' AND senderEmail = '$SENDER'; INSERT INTO emailConfig (emailType, emailProvider, active, senderFirstName, senderLastName, senderEmail, configDetails) SELECT 'SMTP', 'LOCAL', 1, 'FAKE', 'Test Clinic', '$SENDER', '$details' FROM DUAL WHERE NOT EXISTS (SELECT 1 FROM emailConfig WHERE emailProvider = 'LOCAL' AND senderEmail = '$SENDER');"
  echo "sender $SENDER -> 127.0.0.1:$MAIL_PORT"

  say "Restart CARLOS"
  sudo carlos-ctl restart
  cat <<NEXT

Done. Next:
  1. In a second VM window: bash ~/three-piece-vm.sh mail   (leave it running)
  2. In CARLOS: Administration > Emails > Configure Email > Clinic email footer > Edit footer, type a FAKE footer, Save footer.
  3. On your computer: three-piece-computer.sh portal, then three-piece-computer.sh tunnel --vm ...
  4. Back here: bash ~/three-piece-vm.sh check
NEXT
}

mail() {
  python3 -c 'import aiosmtpd' 2>/dev/null || die "the mail catcher is not installed: run setup first"
  mkdir -p "$HOME/fake-mail/cur" "$HOME/fake-mail/new" "$HOME/fake-mail/tmp"   # a Maildir needs all three
  echo "Mail catcher on 127.0.0.1:$MAIL_PORT; messages land in ~/fake-mail. Stop it with Ctrl+C."
  exec python3 -m aiosmtpd -n -l "127.0.0.1:$MAIL_PORT" -c aiosmtpd.handlers.Mailbox "$HOME/fake-mail"
}

check() {
  local ok=1 code err errfile
  errfile=$(mktemp)
  code=$(curl -sS -o /dev/null -w '%{http_code}' https://localhost:8455/health 2>"$errfile") || code=""
  err=$(cat "$errfile"); rm -f "$errfile"
  case "$code" in
    200) echo "OK   the portal answers through the tunnel (https://localhost:8455/health 200)" ;;
    ""|000) ok=0
        case "$err" in
          *[Cc]ertificate*|*SSL*) echo "FAIL the portal's certificate is not trusted: run setup again (the FAKE test root)" ;;
          *) echo "FAIL cannot reach the portal: start the portal and the tunnel on your computer" ;;
        esac ;;
    *) ok=0; echo "FAIL the portal answered $code" ;;
  esac
  for k in patient_portal.enabled patient_portal.clinic_id patient_portal.certificate.pins pdf.signing.enabled \
           patient_portal.mycarlos.delivery.keyring_file patient_portal.job.key-publish.private_key; do
    if sudo grep -q "^$k=" "$CONF"; then echo "OK   $k is set"; else ok=0; echo "FAIL $k is missing from $CONF"; fi
  done
  if (exec 3<>"/dev/tcp/127.0.0.1/$MAIL_PORT") 2>/dev/null; then echo "OK   the mail catcher is listening"
  else ok=0; echo "FAIL the mail catcher is not running: bash ~/three-piece-vm.sh mail"; fi
  [ $ok = 1 ] && echo "All good. Remember the clinic email footer before inviting a patient." || exit 1
}

case "${1:-}" in
  setup) setup ;;
  mail) mail ;;
  check) check ;;
  *) usage ;;
esac
