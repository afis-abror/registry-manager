# Runtime image for the web UI alone, so a UI change ships without restarting
# the server. Build the SPA first (`npm run build` writes `dist/`), then build
# from this directory:
#
#   docker build -t registry-manager-web web-ui
#
# The base image runs as uid 101 and keeps its pid and temp files in /tmp, so
# the root filesystem can be read-only with /tmp as an emptyDir.
FROM nginxinc/nginx-unprivileged:1.28-alpine

COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY dist /usr/share/nginx/html

EXPOSE 8080
