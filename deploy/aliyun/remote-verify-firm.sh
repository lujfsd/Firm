#!/usr/bin/env bash
set -euo pipefail

DOMAIN="${DOMAIN:-https://firm.tianfu-lider.top}"
BASE="${BASE:-$DOMAIN}"
COOKIE_JAR="$(mktemp)"
trap 'rm -f "$COOKIE_JAR"' EXIT

echo "HEALTH_LOCAL=$(curl -sS "http://127.0.0.1:34567/api/healthz")"
echo "HEALTH_DOMAIN=$(curl -sS "$DOMAIN/api/healthz")"

CREATE_RESPONSE="$(
  curl -sS -c "$COOKIE_JAR" -b "$COOKIE_JAR" -X POST "$BASE/api/ideas" \
    -H 'Content-Type: application/json' \
    -d '{"content":"我想把长期目标拆成今天能完成的一步。"}'
)"
echo "CREATE_RESPONSE=$CREATE_RESPONSE"

IDEA_ID="$(printf '%s' "$CREATE_RESPONSE" | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')"

LIKE_ONE="$(
  curl -sS -c "$COOKIE_JAR" -b "$COOKIE_JAR" -X POST "$BASE/api/ideas/$IDEA_ID/like"
)"
LIKE_TWO="$(
  curl -sS -c "$COOKIE_JAR" -b "$COOKIE_JAR" -X POST "$BASE/api/ideas/$IDEA_ID/like"
)"
echo "LIKE_ONE=$LIKE_ONE"
echo "LIKE_TWO=$LIKE_TWO"

TOP="$(curl -sS -b "$COOKIE_JAR" "$BASE/api/ideas/top?limit=20")"
LATEST="$(curl -sS -b "$COOKIE_JAR" "$BASE/api/ideas?limit=20")"
echo "TOP_HAS_ID=$(printf '%s' "$TOP" | python3 -c "import json,sys; data=json.load(sys.stdin); print(any(i['id']==$IDEA_ID for i in data['items']))")"
echo "LATEST_HAS_ID=$(printf '%s' "$LATEST" | python3 -c "import json,sys; data=json.load(sys.stdin); print(any(i['id']==$IDEA_ID for i in data['items']))")"

if curl -fsS "$DOMAIN/api/healthz" >/dev/null; then
  echo "DOMAIN_HEALTH=ok"
else
  echo "DOMAIN_HEALTH=failed"
fi
