# Operations

## Production

Registry Manager runs on Kubernetes in the `registry-manager` namespace,
served at https://registry.afis.me and https://registry.ngstech.co.id. Both
hosts reach the same instance: the UI calls `/api`, `/auth` and `/health` on
its own origin.

| Part | Deployment | Image | Released by |
|---|---|---|---|
| server | `server` | `afisme/registry-manager:vX.Y.Z` | a `v*` tag, `.github/workflows/server.yml` |
| web | `web` | `afisme/registry-manager-web:sha-<commit>` | a push to `main` touching `web-ui/`, `.github/workflows/web.yml` |

The gateway (Envoy Gateway, HTTPRoute `registry-manager`) sends `/api`, `/auth`
and `/health` to `server` and everything else to `web`, and sets `X-Real-IP`
to the client address. `server` believes it because
`REGISTRY_SERVER__TRUSTED_PROXIES=192.168.0.0/16` (the pod CIDR) is set on the
Deployment; without it the audit log shows the gateway pod's IP. The web image is nginx serving `web-ui/dist` with a fallback to
`index.html` for client routes, `/assets/` cached as immutable, and the
security headers and CSP the server does not set (`web-ui/nginx.conf`). The CSP
allows the inline theme script in `index.html` by its hash; `web.yml` fails
when the two disagree (`.github/scripts/check-csp-hash.sh`).

Each workflow tests, builds, pushes to Docker Hub, prunes all but the newest
four release tags, then rolls out the new image by digest. The server
Deployment uses `Recreate`, so migrations never run from two versions at once.

To release the server, bump the root `Cargo.toml` version on `main`, then tag
that commit `v<version>`. The workflow refuses a tag that does not match. Pushing the commit and its tag together
(`git push origin main v<version>`) runs the server checks once, as the tag:
the tag run cancels the `main` run of the same commit, and a `main` run that
starts after the tag sees it and skips.

### OAuth2 with Vultr

`REGISTRY_VULTR__OAUTH_REDIRECT_URI` lists one callback per host, separated
by commas:

```
https://registry.afis.me/oauth/callback,https://registry.ngstech.co.id/oauth/callback
```

The Vultr OAuth application needs the same two callback URLs. A login uses
the callback on the host the browser is on (from the request's `Origin`), so
**Connect** works from either host. A host missing from the list gets a
warning in the add provider dialog instead of a failed round trip. For API keys, allow the cluster's egress
address in the Vultr portal (*Account → API*).

### Secrets

The repository is public, and so are its Actions logs.

| GitHub secret | Holds |
|---|---|
| `DOCKER_USERNAME`, `DOCKER_TOKEN` | Docker Hub push; the token needs Read, Write and Delete |
| `KUBE_SERVER` | Kubernetes API server URL |
| `KUBE_CA_DATA` | base64 CA bundle of that server |
| `KUBE_TOKEN` | token of the `ci-deployer` service account |

`.github/scripts/kubeconfig.sh` builds the kubeconfig from the three `KUBE_*`
secrets and masks the API host in the logs. `ci-deployer` may only update and
watch Deployments in `registry-manager`; it cannot read Secrets or reach other
namespaces. Do not print pod logs or `kubectl describe` output from CI.

The instance secrets (`REGISTRY_DATABASE__URL`, `REGISTRY_JWT__SECRET`,
`REGISTRY_SECRET_KEY`, and the `VULTR_*` OAuth application) live in the
cluster Secret `registry-manager-secrets`. The pod writes nothing to disk and
runs with a read-only filesystem. Losing `REGISTRY_SECRET_KEY` makes every
stored provider credential unreadable.

### What agents may touch

Agents may read the workflow runs and the Deployments' status. Changing the
cluster, the Secrets or the DNS records is the operator's job, done from the
cluster configuration repository, not from here. The rule that live
registries are read-only applies to the production instance too.
