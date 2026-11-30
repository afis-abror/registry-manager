# Runtime image only: a prebuilt static binary and, in the default target, the
# built SPA. Build both on the host first with `make static`.
#
#   server  the binary alone
#   bundle  binary + SPA on one port (default, used by docker compose)

# CA bundle so outbound TLS to api.vultr.com works from a scratch image.
FROM alpine:3.20 AS certs
RUN apk add --no-cache ca-certificates

FROM scratch AS server
COPY --from=certs /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY target/registry-manager /registry-manager
ENV REGISTRY_SERVER__HOST=0.0.0.0 \
    REGISTRY_SERVER__PORT=8080
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/registry-manager"]

FROM server AS bundle
# Readable by the non-root user even if the host built dist under a strict umask.
COPY --chmod=0755 web-ui/dist /web
ENV REGISTRY_WEB_DIR=/web
