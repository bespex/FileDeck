#!/usr/bin/env bash
# Runs QuaiDeck's SFTP tests against two throwaway servers in Docker:
#   quai-shell  port 2222  shell, key and password login, forwarding (also the ProxyJump hop)
#   quai-sftp   port 2223  SFTP only, like a Storage Box; inside the test network as "sftponly"
#   quai-nosftp port 2224  shell but no SFTP subsystem (diagnosis)
# Keys, known_hosts and everything else live in a temporary folder; nothing in ~/.ssh is touched.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
cleanup() {
  docker rm -f quai-shell quai-sftp quai-nosftp >/dev/null 2>&1 || true
  docker network rm quaideck-test >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

ssh-keygen -q -t ed25519 -N "" -C quaideck-test -f "$work/id_plain"
ssh-keygen -q -t ed25519 -N "kai-deck" -C quaideck-test-locked -f "$work/id_locked"
keys="$(cat "$work/id_plain.pub")
$(cat "$work/id_locked.pub")"

docker build -q -t quaideck-sftp-test tools/sftp-test >/dev/null
docker network create quaideck-test >/dev/null
docker run -d --name quai-shell --network quaideck-test -p 127.0.0.1:2222:22 -e AUTHORIZED_KEYS="$keys" quaideck-sftp-test >/dev/null
docker run -d --name quai-sftp --network quaideck-test --network-alias sftponly -p 127.0.0.1:2223:22 \
  -e AUTHORIZED_KEYS="$keys" -e SFTP_ONLY=1 quaideck-sftp-test >/dev/null
docker run -d --name quai-nosftp -p 127.0.0.1:2224:22 -e AUTHORIZED_KEYS="$keys" -e NO_SFTP=1 quaideck-sftp-test >/dev/null

for port in 2222 2223 2224; do
  for _ in $(seq 50); do
    if (exec 3<>/dev/tcp/127.0.0.1/$port) 2>/dev/null && head -c 4 </dev/tcp/127.0.0.1/$port | grep -q SSH; then break; fi
    sleep 0.2
  done
done

QUAIDECK_SFTP_TEST="$work" cargo test -p quaideck-core --test sftp -- --test-threads=1 "$@"
