#!/usr/bin/env bash
# Runs FileDeck's SFTP tests against two throwaway servers in Docker:
#   filedeck-shell  port 2222  shell, key and password login, forwarding (also the ProxyJump hop)
#   filedeck-sftp   port 2223  SFTP only, like a Storage Box; inside the test network as "sftponly"
#   filedeck-nosftp port 2224  shell but no SFTP subsystem (diagnosis)
# Keys, known_hosts and everything else live in a temporary folder; nothing in ~/.ssh is touched.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
cleanup() {
  docker rm -f filedeck-shell filedeck-sftp filedeck-nosftp >/dev/null 2>&1 || true
  docker network rm filedeck-test >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

ssh-keygen -q -t ed25519 -N "" -C filedeck-test -f "$work/id_plain"
ssh-keygen -q -t ed25519 -N "kai-deck" -C filedeck-test-locked -f "$work/id_locked"
keys="$(cat "$work/id_plain.pub")
$(cat "$work/id_locked.pub")"

docker build -q -t filedeck-sftp-test tools/sftp-test >/dev/null
docker network create filedeck-test >/dev/null
docker run -d --name filedeck-shell --network filedeck-test -p 127.0.0.1:2222:22 -e AUTHORIZED_KEYS="$keys" filedeck-sftp-test >/dev/null
docker run -d --name filedeck-sftp --network filedeck-test --network-alias sftponly -p 127.0.0.1:2223:22 \
  -e AUTHORIZED_KEYS="$keys" -e SFTP_ONLY=1 filedeck-sftp-test >/dev/null
docker run -d --name filedeck-nosftp -p 127.0.0.1:2224:22 -e AUTHORIZED_KEYS="$keys" -e NO_SFTP=1 filedeck-sftp-test >/dev/null

for port in 2222 2223 2224; do
  for _ in $(seq 50); do
    if (exec 3<>/dev/tcp/127.0.0.1/$port) 2>/dev/null && head -c 4 </dev/tcp/127.0.0.1/$port | grep -q SSH; then break; fi
    sleep 0.2
  done
done

FILEDECK_SFTP_TEST="$work" cargo test -p filedeck-core --test sftp -- --test-threads=1 "$@"
