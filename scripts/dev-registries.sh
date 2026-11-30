#!/usr/bin/env bash
# Start the local dev registries (docker compose --profile dev) and fill them
# with a few public images, so the OCI and zot providers have something to
# list: multi-arch indexes, a single-platform image, and two tags on one
# digest. Copies from Docker Hub (read only) into the local registries only.
set -euo pipefail
cd "$(dirname "$0")/.."

# zot's login file is made here, not committed: it holds a password hash.
if [[ ! -s dev/zot/htpasswd ]]; then
  docker run --rm httpd:2.4-alpine htpasswd -nbB dev dev-pass > dev/zot/htpasswd
fi
docker compose --profile dev up -d zot distribution
until curl -sf -o /dev/null http://localhost:5050/v2/ && curl -sf -o /dev/null http://localhost:5051/v2/; do
  sleep 1
done

skopeo() {
  docker run --rm --network registry-manager_default quay.io/skopeo/stable:v1.16.1 "$@"
}

for dest in "zot:5000" "distribution:5000"; do
  creds=()
  [[ $dest == zot:* ]] && creds=(--dest-creds dev:dev-pass)
  echo "== $dest"
  skopeo copy --all --dest-tls-verify=false "${creds[@]}" \
    docker://docker.io/library/busybox:1.36 "docker://$dest/library/busybox:1.36"
  skopeo copy --all --dest-tls-verify=false "${creds[@]}" \
    docker://docker.io/library/busybox:1.36 "docker://$dest/library/busybox:latest"
  skopeo copy --all --dest-tls-verify=false "${creds[@]}" \
    docker://docker.io/library/alpine:3.20 "docker://$dest/team/alpine:3.20"
  skopeo copy --override-arch arm64 --dest-tls-verify=false "${creds[@]}" \
    docker://docker.io/library/alpine:3.20 "docker://$dest/team/alpine-arm64:3.20"
done
