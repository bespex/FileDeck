#!/bin/sh
set -e
mkdir -p /home/fdtest/.ssh
printf '%s\n' "$AUTHORIZED_KEYS" > /home/fdtest/.ssh/authorized_keys
chown -R fdtest:fdtest /home/fdtest/.ssh
chmod 700 /home/fdtest/.ssh
chmod 600 /home/fdtest/.ssh/authorized_keys
cat > /etc/ssh/sshd_config <<CONF
HostKey /etc/ssh/ssh_host_ed25519_key
PasswordAuthentication yes
KbdInteractiveAuthentication no
PubkeyAuthentication yes
AllowTcpForwarding yes
CONF
if [ "$NO_SFTP" != "1" ]; then
  echo 'Subsystem sftp internal-sftp' >> /etc/ssh/sshd_config
fi
if [ "$SFTP_ONLY" = "1" ]; then
  printf 'ForceCommand internal-sftp\nAllowTcpForwarding no\n' >> /etc/ssh/sshd_config
fi
exec /usr/sbin/sshd -D -e
