# A throwaway SSH server for FileDeck's SFTP tests (tools/sftp-test.sh). User "fdtest", password
# "fdpass"; keys come in through AUTHORIZED_KEYS. SFTP_ONLY=1 makes it behave like a Hetzner Storage
# Box: SFTP only, no shell, no forwarding. NO_SFTP=1: a server without SFTP (for the diagnosis).
FROM alpine:3.20
RUN apk add --no-cache openssh-server openssh-sftp-server coreutils bash \
 && ssh-keygen -A \
 && adduser -D -s /bin/bash fdtest \
 && echo "fdtest:fdpass" | chpasswd
COPY entrypoint.sh /entrypoint.sh
RUN chmod +x /entrypoint.sh
EXPOSE 22
ENTRYPOINT ["/entrypoint.sh"]
