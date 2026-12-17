# Running 0.4.0 on one Linux host

Use the restricted profile for a trusted local application making reviewed, read-only requests. The operator owns the machine. Keep the client separate from the service account. Anyone who can change the profile, executable, service environment or its parent paths is an administrator. A bearer token grants the entire reader scope. Use separate accounts, directories, ports and tokens for separate trust domains. Do not proxy this listener to a shared network.

## Stage and review

The tested environment was Linux x86-64 with glibc 2.41. Use a host with unprivileged bubblewrap, enabled namespaces and setpriv supporting --seccomp-filter. The service manager must permit those operations. The package includes unsigned binaries. Verify the distribution digest through a trusted channel, run these commands in the extracted Linux directory and review the unit. The first block assumes a new installation on a Debian-style host. Keep old versions and profiles separately.

```sh
sha256sum -c SHA256SUMS.txt
sudo useradd --system --home-dir /var/lib/mcp2api --shell /usr/sbin/nologin mcp2api
sudo install -d -m 0700 -o mcp2api -g mcp2api /var/lib/mcp2api
sudo install -d -m 0700 /etc/mcp2api
sudo install -m 0755 mcp2api /usr/local/bin/mcp2api
sudo install -m 0755 deploy/scope.py /usr/local/bin/mcp2api-scope
sudo install -m 0644 deploy/mcp2api.service /etc/systemd/system/mcp2api.service
sudo systemd-analyze verify /etc/systemd/system/mcp2api.service
sudo sh -ec 'umask 077; set -C; key=$(openssl rand -hex 32); printf "MCP2API_TOKEN=%s\n" "$key" > /etc/mcp2api/service.env'
```

Distribute that token to the authorized client using a protected secret store. Never use it as an upstream credential. The packaged example is an offline 10,000-row canary. Run the next block from a secure shell. For a real upstream, substitute the absolute path to a reviewed, administrator-owned executable and its arguments before connecting. The command runs during discovery. Ensure untrusted users cannot change it or any parent path. Pinning hashes the executable at grant and checks on launch. It cannot protect against concurrent filesystem replacement or changes in libraries, scripts or data. Review those separately.

```sh
profile=/var/lib/mcp2api/service.json
gateway() { sudo -u mcp2api /usr/local/bin/mcp2api --config "$profile" "$@"; }
gateway init
gateway connect local -- /usr/local/bin/mcp2api sample-server
gateway list
```

Review the exact definition and read-only permissions. Copy the displayed revision into the next command. Each deployment needs its own grants. The scope helper replaces the complete reader list with its supplied IDs under the policy lock. Run it with the service stopped.

```sh
gateway grant local.scores REVIEWED_REVISION
sudo -u mcp2api python3 /usr/local/bin/mcp2api-scope "$profile" local.scores
sudo systemctl daemon-reload
sudo systemctl start mcp2api
```

Run the following from the extracted directory as the authorized client with MCP2API_TOKEN supplied privately. Verify the canary response before enabling the unit at boot.

```sh
python3 deploy/smoke.py
PYTHONPATH=sdk python3 - <<'PY'
import os
from mcp2api import MCP2API
client=MCP2API(os.environ['MCP2API_TOKEN'])
v=client.call('local.scores',{},view=dict(sort='score',descending=True,limit=5,expect=10000))
assert [x['id'] for x in v['result']['rows']]==[99,199,299,399,499]
assert client.receipt(v['receipt']['id'])['state']=='complete'
PY
```

Use a fresh dedicated profile for real reads. Keep the canary out of real grants. For a replacement server, independently compare a known answer to the direct server, verify missing grants are rejected, and test a stop and restart under the target host's resource limits. HTTPS is accepted for upstream connections with no inline credentials, fragments or queries. Remote TLS, token rotation and egress restrictions need site validation. A server name and a read-only annotation alone do not guarantee harmless behavior.

## Operate

* Require an exact numeric loopback Host header and bearer authentication for all routes. GET /health/live confirms the handler can respond. GET /health/ready checks the current scope, grants, and cached registry. It can trigger discovery. It does not probe every tool or confirm journal writability.
* GET /metrics reports process age and cumulative admitted, overloaded and error counts plus occupied slots including the probe. Unauthorized requests are excluded. Watch readiness failures, 503 responses, response tails, pending-only journal records, free disk, RSS and restarts. Throttle producers on overload. A 503 with Retry-After means no handler slot was available. Never replay unknown outcomes automatically.
* The process caps admitted handlers at 32. Slow clients and sockets still consume resources. The handler timeout is 90 seconds and the synchronous plan budget is 30 seconds. The service template caps memory at 1 GiB for the whole unit. Test the largest permitted workload before increasing concurrency. A message size limit does not bound total memory. The service template has been syntax checked only.
* Keep standard journal mode. Preserve both receipt files and review pending entries after interruption. Strict receipts retain identifiers, metrics, plan and event hashes while dropping detailed evidence. Protect backups and logs. Low-entropy inputs may be guessable from hashes. Journal rotation is local and limited. Ship audit evidence separately if retention is required.
* For immediate containment, stop admitting client work and revoke the operation using the CLI. The policy lock lets admitted reads finish. A missing grant in the reader list takes the strict service out of readiness. Stop, update the scope, review current revisions, then restart. Rotate the token by replacing the protected environment file and restarting. A failed service or interrupted read may leave upstream work running.
* For upgrades, drain requests, stop the unit, save the previous binary and private directory together, and build a fresh profile. Recheck every upstream digest and grant. For rollback, restore a known-good matched binary and profile in isolation, reapply intervening revocations, rotate secrets and rerun checks. Never assume a previous build enforces the new production flag. The 0.3.0 profile lacks the strict mode. Keep the service stopped if rollback would weaken required controls.
