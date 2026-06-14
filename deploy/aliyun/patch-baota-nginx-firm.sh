#!/usr/bin/env bash
set -euo pipefail

CONF="${CONF:-/www/server/panel/vhost/nginx/firm.tianfu-lider.top.conf}"

if [ ! -f "$CONF" ]; then
  echo "Baota nginx config not found: $CONF" >&2
  exit 0
fi

cp "$CONF" "${CONF}.firm-backup-$(date +%Y%m%d%H%M%S)"

python3 - "$CONF" <<'PY'
from pathlib import Path
import re
import sys

path = Path(sys.argv[1])
text = path.read_text()

block = """    #PROXY-CONF-START
    location ^~ /api/ {
        proxy_pass http://127.0.0.1:34567;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Real-Port $remote_port;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Forwarded-Host $host;
        proxy_set_header X-Forwarded-Port $server_port;
        proxy_set_header REMOTE-HOST $remote_addr;
        proxy_connect_timeout 60s;
        proxy_send_timeout 600s;
        proxy_read_timeout 600s;
    }

    location ^~ /assets/ {
        root /opt/firm/frontend/dist;
        try_files $uri =404;
        expires 30d;
        add_header Cache-Control "public, immutable";
    }

    location / {
        root /opt/firm/frontend/dist;
        try_files $uri $uri/ /index.html;
    }
    #PROXY-CONF-END
"""

text, count = re.subn(
    r"    #PROXY-CONF-START\n.*?    #PROXY-CONF-END\n",
    block,
    text,
    count=1,
    flags=re.S,
)
if count != 1:
    raise SystemExit("proxy block not found")
path.write_text(text)
PY

/www/server/nginx/sbin/nginx -t
/www/server/nginx/sbin/nginx -s reload

