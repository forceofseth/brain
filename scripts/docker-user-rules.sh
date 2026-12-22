#!/usr/bin/env bash
# Restrict Docker-published ports at the DOCKER-USER chain.
#
# Why: Docker manages iptables itself and IPv4 published ports bypass UFW
# (DNAT happens in PREROUTING, then packets are FORWARDed — UFW's INPUT
# rules never see them). This script makes sure that only the ports we
# actually publish (80/tcp, 443/tcp, and 443/udp for future HTTP/3) are
# reachable from the external interface — anything else Docker would
# forward is dropped here, before it reaches the DOCKER chain.
#
# IMPORTANT — match on the ORIGINAL destination port (--ctorigdstport),
# not --dport: Docker DNATs published ports in PREROUTING *before* the
# FORWARD chain runs, so --dport already shows the CONTAINER port
# (e.g. a published 8081->80 arrives here with dport 80 and would match
# an allow rule for port 80). --ctorigdstport still shows 8081.
#
# IPv6 note: this host has no DNAT66 rules — IPv6 published ports are
# handled by docker-proxy on the INPUT chain, where UFW's default-deny
# (only 22/80/443 allowed) already guards them. The ip6tables rules below
# are inert today but protect the FORWARD path if DNAT66 is ever enabled.
#
# Installed by ansible/provision.yml as docker-user-rules.service
# (After+PartOf=docker.service), so it re-applies on every docker restart.
# Idempotent: safe to run any number of times.
set -euo pipefail

EXT_IF=$(ip route show default | awk '{print $5}' | head -n1)
if [ -z "${EXT_IF}" ]; then
  echo "docker-user-rules: no default-route interface found" >&2
  exit 1
fi

# Wait for Docker to create the DOCKER-USER chains (daemon may have just started).
for _ in $(seq 1 30); do
  iptables -w -L DOCKER-USER -n >/dev/null 2>&1 && break
  sleep 1
done
if ! iptables -w -L DOCKER-USER -n >/dev/null 2>&1; then
  echo "docker-user-rules: DOCKER-USER chain not found (is docker running?)" >&2
  exit 1
fi

ensure() { # ensure <iptables|ip6tables> <rule args...>
  local cmd=$1; shift
  "$cmd" -w -C DOCKER-USER "$@" 2>/dev/null || "$cmd" -w -A DOCKER-USER "$@"
}

for IPTABLES in iptables ip6tables; do
  # Skip a family whose DOCKER-USER chain does not exist (e.g. no IPv6).
  if ! "$IPTABLES" -w -L DOCKER-USER -n >/dev/null 2>&1; then
    continue
  fi
  # Skip ip6tables if the host has no global IPv6 address.
  if [ "$IPTABLES" = ip6tables ] && ! ip -6 addr show scope global 2>/dev/null | grep -q inet6; then
    continue
  fi
  # Return traffic of outbound connections must keep working.
  ensure "$IPTABLES" -i "$EXT_IF" -m conntrack --ctstate RELATED,ESTABLISHED -j RETURN
  # The published ports that stay reachable from the internet. Match the
  # ORIGINAL destination port (pre-DNAT), see the header comment.
  ensure "$IPTABLES" -i "$EXT_IF" -p tcp -m conntrack --ctorigdstport 80 -j RETURN
  ensure "$IPTABLES" -i "$EXT_IF" -p tcp -m conntrack --ctorigdstport 443 -j RETURN
  ensure "$IPTABLES" -i "$EXT_IF" -p udp -m conntrack --ctorigdstport 443 -j RETURN
  # Everything else Docker would forward from outside is dropped.
  ensure "$IPTABLES" -i "$EXT_IF" -j DROP
done
