#!/usr/bin/env bash
# Server setup (Oracle Linux 9 / RHEL-like), from a copy of this repository on the server:
#   sudo bash deploy/setup.sh
# Installs the service user, folders, the systemd units and the reminote-install helper.
# Safe to run again after an update to any of those files.
set -euo pipefail
id reminote >/dev/null 2>&1 || useradd --system --home-dir /var/lib/reminote --shell /sbin/nologin reminote
install -d -o reminote -g reminote -m 0700 /var/lib/reminote
install -d -o root -g root -m 0755 /var/www/reminote-downloads
install -d -o root -g reminote -m 0750 /etc/reminote

# The installer that deploys call through sudo (see deploy/README.md for a restricted deploy account).
here=$(cd "$(dirname "$0")" && pwd)
install -o root -g root -m 0755 "$here/reminote-install" /usr/local/sbin/reminote-install
install -o root -g root -m 0644 "$here/reminote-api.service" "$here/reminote-backup.service" \
  "$here/reminote-backup.timer" /etc/systemd/system/
restorecon -R /usr/local/sbin/reminote-install /etc/systemd/system/reminote-* 2>/dev/null || true
systemctl daemon-reload
systemctl enable --now reminote-backup.timer >/dev/null
systemctl enable reminote-api >/dev/null 2>&1
[ -f /etc/reminote/api.env ] || echo "Now create /etc/reminote/api.env from deploy/api.env.example."
