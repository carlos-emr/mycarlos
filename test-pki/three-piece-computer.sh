#!/usr/bin/env bash
# The computer side of the FAKE three-piece test set-up (CARLOS in a VM, the portal and myCarlos on your
# computer), as in the getting-started guide. FAKE data and test machines only.
#
#   test-pki/three-piece-computer.sh setup [--vm USER@HOST] [--force]
#       Make ~/carlos-three: the portal's test certificate and pin, the shared secrets and keys, portal.env
#       for the portal and carlos-portal.properties for CARLOS. With --vm, also copy carlos-portal.properties,
#       the FAKE root (ca.pem) and three-piece-vm.sh to that VM user's home folder (scp asks for its password).
#       Run again, it keeps what exists; --force makes everything new (then run the VM side again too).
#   test-pki/three-piece-computer.sh portal
#       Start the portal over HTTPS on https://localhost:8455 with those settings (needs ~/carlos-portal,
#       installed as in "Run the portal demo"). Leave it running.
#   test-pki/three-piece-computer.sh tunnel --vm USER@HOST
#       Open the SSH tunnel that lets CARLOS in the VM reach the portal. Leave it running.
#
# Environment: CARLOS_THREE_DIR (default ~/carlos-three), CARLOS_PORTAL_DIR (default ~/carlos-portal).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIR="${CARLOS_THREE_DIR:-$HOME/carlos-three}"
PORTAL="${CARLOS_PORTAL_DIR:-$HOME/carlos-portal}"
CLINIC_ID=fake-clinic-1
SENDER=fake.clinic@example.com

usage() { awk 'NR > 1 && !/^#/ {exit} NR > 1 {sub(/^# ?/, ""); print}' "${BASH_SOURCE[0]}"; exit 2; }
die() { echo "three-piece: $*" >&2; exit 1; }

cmd="${1:-}"; [ $# -gt 0 ] && shift
vm=""; force=0
while [ $# -gt 0 ]; do
  case "$1" in
    --vm) [ $# -ge 2 ] || usage; vm="$2"; shift 2 ;;
    --force) force=1; shift ;;
    -h|--help) usage ;;
    *) echo "unknown option $1" >&2; usage ;;
  esac
done

b64url() { openssl base64 -A | tr '+/' '-_' | tr -d '='; }
secret() { python3 -c 'import secrets; print(secrets.token_urlsafe(32))'; }
priv() { openssl pkey -in "$1.pem" -outform DER | b64url; }
pub() { openssl pkey -in "$1.pem" -pubout -outform DER | tail -c 32 | b64url; }
pin() { printf 'sha256/%s' "$(openssl pkey -in "$DIR/tls/server.key" -pubout -outform der | openssl dgst -sha256 -binary | base64)"; }

setup() {
  command -v openssl >/dev/null || die "openssl is missing"
  command -v python3 >/dev/null || die "python3 is missing"
  # macOS's built-in openssl (LibreSSL) cannot make Ed25519 keys; say so before writing anything.
  openssl genpkey -algorithm ED25519 >/dev/null 2>&1 \
    || die "this openssl cannot make Ed25519 keys; on a Mac: brew install openssl@3 and put it first in PATH"
  mkdir -p "$DIR" && chmod 700 "$DIR"
  cd "$DIR"
  umask 077
  local new_cert=0
  if [ $force = 1 ] || [ ! -s tls/server.key ]; then
    "$HERE/issue-portal-test-cert.sh" --out "$DIR/tls" localhost
    new_cert=1
  else
    echo "kept the existing test certificate in $DIR/tls"
  fi
  if [ $force = 0 ] && [ -s portal.env ] && [ -s carlos-portal.properties ]; then
    echo "kept the existing portal.env and carlos-portal.properties (use --force for new secrets)"
    if [ $new_cert = 1 ]; then
      # A new certificate has a new key, so CARLOS's pin must follow it; every other secret stays.
      sed -i.bak "s|^patient_portal\.certificate\.pins=.*|patient_portal.certificate.pins=$(pin)|" carlos-portal.properties && rm -f carlos-portal.properties.bak
      echo "new test certificate: updated the pin in carlos-portal.properties (run the VM setup again)"
    fi
  else
    [ $force = 1 ] && rm -f staff.pem key-publish.pem device-approval-sync.pem delivery-sync.pem
    for k in staff key-publish device-approval-sync delivery-sync; do
      [ -e "$k.pem" ] || openssl genpkey -algorithm ED25519 -out "$k.pem"
    done
    local token; token="$(secret)"
    cat > portal.env <<ENV
export PATIENT_PORTAL_ENVIRONMENT=development
export PATIENT_PORTAL_DATABASE_URL="sqlite+pysqlite:///$DIR/portal.db"
export PATIENT_PORTAL_SESSION_SECRET=$(secret)
export PATIENT_PORTAL_IDENTITY_PROOF_SECRET=$(secret)
export PATIENT_PORTAL_AUDIT_HASH_SECRET=$(secret)
export PATIENT_PORTAL_UNLOCK_SECRET_ENCRYPTION_SECRET=$(secret)
export PATIENT_PORTAL_CLINIC_ID=$CLINIC_ID
export PATIENT_PORTAL_PUBLIC_BASE_URL=https://localhost:8455
export PATIENT_PORTAL_INTERNAL_API_TOKEN=$token
export PATIENT_PORTAL_INTERNAL_STAFF_ASSERTION_PUBLIC_KEYRING='{"fake-staff-1":"$(pub staff)"}'
export PATIENT_PORTAL_INTERNAL_JOB_ASSERTION_PUBLIC_KEYRING='{"key-publish":{"fake-kp-1":"$(pub key-publish)"},"device-approval-sync":{"fake-das-1":"$(pub device-approval-sync)"},"delivery-sync":{"fake-ds-1":"$(pub delivery-sync)"}}'
export PATIENT_PORTAL_MYCARLOS_DELIVERY_ENABLED=true
export PATIENT_PORTAL_MYCARLOS_MAILBOX_ENABLED=true
export PATIENT_PORTAL_MYCARLOS_APPROVAL_ENABLED=true
ENV
    cat > carlos-portal.properties <<PROPS
# FAKE three-piece test set-up (portal on https://localhost:8455 through an SSH tunnel)
patient_portal.enabled=true
patient_portal.base_url=https://localhost:8455
patient_portal.public_base_url=https://localhost:8455
patient_portal.clinic_id=$CLINIC_ID
patient_portal.service_token=$token
patient_portal.staff_assertion.key_id=fake-staff-1
patient_portal.staff_assertion.private_key=$(priv staff)
patient_portal.certificate.pins=$(pin)
patient_portal.invite.sender_email=$SENDER
patient_portal.mycarlos.mode=demo
patient_portal.mycarlos_delivery.enabled=true
patient_portal.mycarlos_approval.enabled=true
patient_portal.mycarlos.sender.enabled=true
mycarlos.approval.policy=staff_only
patient_portal.job.key-publish.key_id=fake-kp-1
patient_portal.job.key-publish.private_key=$(priv key-publish)
patient_portal.job.device-approval-sync.key_id=fake-das-1
patient_portal.job.device-approval-sync.private_key=$(priv device-approval-sync)
patient_portal.job.delivery-sync.key_id=fake-ds-1
patient_portal.job.delivery-sync.private_key=$(priv delivery-sync)
PROPS
    echo "wrote $DIR/portal.env and $DIR/carlos-portal.properties"
  fi
  echo "certificate pin: $(pin)"
  if [ -n "$vm" ]; then
    scp "$DIR/carlos-portal.properties" "$DIR/tls/ca.pem" "$HERE/three-piece-vm.sh" "$vm":
    echo "copied to $vm. Next, in the VM: bash ~/three-piece-vm.sh setup"
  else
    echo "Next: $0 setup --vm USER@VM-ADDRESS (copies the files to the VM), or copy them yourself:"
    echo "  $DIR/carlos-portal.properties, $DIR/tls/ca.pem and $HERE/three-piece-vm.sh"
  fi
}

portal() {
  [ -s "$DIR/portal.env" ] || die "run '$0 setup' first"
  [ -x "$PORTAL/.venv/bin/python" ] || die "no portal at $PORTAL: do 'Run the portal demo' once first"
  cd "$PORTAL"
  # shellcheck disable=SC1091
  . .venv/bin/activate
  # shellcheck disable=SC1091
  . "$DIR/portal.env"
  python -m alembic upgrade head
  exec python -m uvicorn carlos_patient_portal.main:create_app --factory --host 127.0.0.1 --port 8455 \
    --ssl-keyfile "$DIR/tls/server.key" --ssl-certfile "$DIR/tls/chain.pem"
}

tunnel() {
  [ -n "$vm" ] || die "give the VM: $0 tunnel --vm USER@VM-ADDRESS"
  echo "Tunnel open while this runs: the VM's localhost:8455 reaches the portal. Stop it with Ctrl+C."
  exec ssh -N -o ExitOnForwardFailure=yes -o ServerAliveInterval=30 -R 8455:127.0.0.1:8455 "$vm"
}

case "$cmd" in
  setup) setup ;;
  portal) portal ;;
  tunnel) tunnel ;;
  *) usage ;;
esac
