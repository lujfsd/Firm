#!/usr/bin/env bash
set -euo pipefail

APP_BIN="${1:-/opt/firm-build/target/release/firm-api}"
ENV_FILE="${2:-/opt/firm-build/deploy/aliyun/firm-api.env}"
DIST_DIR="${3:-/opt/firm-build/frontend/dist}"
MODERATION_DIR="${4:-/opt/firm-build/moderation}"

install -d /opt/firm /opt/firm/frontend /opt/firm/moderation /etc/firm /var/log/firm
install -m 0755 "$APP_BIN" /opt/firm/firm-api
if [ "$(readlink -f "$ENV_FILE")" != "/etc/firm/firm-api.env" ]; then
  install -m 0600 "$ENV_FILE" /etc/firm/firm-api.env
else
  chmod 0600 /etc/firm/firm-api.env
fi
rm -rf /opt/firm/frontend/dist
mkdir -p /opt/firm/frontend
cp -a "$DIST_DIR" /opt/firm/frontend/dist
rm -rf /opt/firm/moderation
cp -a "$MODERATION_DIR" /opt/firm/moderation
if [ -f /opt/firm/moderation/package.json ]; then
  (cd /opt/firm/moderation && npm install --omit=dev)
fi
install -m 0644 /opt/firm-build/deploy/aliyun/firm-api.service /etc/systemd/system/firm-api.service

systemctl daemon-reload
systemctl enable --now firm-api
systemctl restart firm-api
if [ -f /www/server/panel/vhost/nginx/firm.tianfu-lider.top.conf ]; then
  bash /opt/firm-build/deploy/aliyun/patch-baota-nginx-firm.sh
elif [ -d /etc/nginx/conf.d ]; then
  install -m 0644 /opt/firm-build/deploy/aliyun/nginx-firm.conf /etc/nginx/conf.d/firm.conf
  nginx -t
  systemctl reload nginx
else
  echo "No known nginx config directory found; skipped nginx install." >&2
fi
systemctl status firm-api --no-pager
