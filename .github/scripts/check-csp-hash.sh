#!/usr/bin/env bash
# Fail when an inline script in the built index.html is not allowed by the
# CSP in web-ui/nginx.conf. The CSP lists each by its sha256, so editing the
# theme script in index.html needs the new hash there too.
#
#   check-csp-hash.sh <dist/index.html> <nginx.conf>
set -euo pipefail

html="$1"
conf="$2"

mapfile -t hashes < <(
  python3 - "$html" <<'PY'
import base64, hashlib, re, sys
html = open(sys.argv[1], encoding="utf-8").read()
for attrs, body in re.findall(r"<script([^>]*)>(.*?)</script>", html, re.S):
    if "src=" in attrs:
        continue
    print("sha256-" + base64.b64encode(hashlib.sha256(body.encode()).digest()).decode())
PY
)

missing=0
for hash in "${hashes[@]}"; do
  if ! grep -qF "'$hash'" "$conf"; then
    echo "::error file=web-ui/nginx.conf::CSP lacks '$hash' for an inline script in index.html"
    missing=1
  fi
done
echo "inline scripts: ${#hashes[@]}, all allowed: $([[ $missing == 0 ]] && echo yes || echo no)"
exit "$missing"
