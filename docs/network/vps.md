# A VPS as the relay

Written 2026-12-01. **None of these commands has been run on a VPS.** They come from the relay's own flags (`crates/ambient-relay/src/main.rs`), from [standing-up.md](standing-up.md) and [raspberry-pi.md](raspberry-pi.md), and from how Debian, Ubuntu, and Let's Encrypt work. Expect to fix a command. If one is wrong, fix it here in the same commit and say so in [HISTORY.md](../../HISTORY.md).

This is v0.3 Phase 4 of [../v0.3-plan.md](../v0.3-plan.md). A VPS is the straightforward machine: it has a public address that does not change, it is on all the time, and there is no router to configure. It makes the VPS the relay. It does not make it a second notes computer, which the window cannot do yet (see the end).

## What the provider can and cannot see

The relay stores sealed blobs and cannot read them. The provider can see the machine: its disk, its traffic, and the addresses that connect to it, which is also what the relay can see. Nothing on it is plaintext. Pick a provider you would be content to have as a relay operator, and do not put anything else on the machine that you would mind them seeing. This is not anonymous: do not describe it as such.

## What you need

- A VPS: **1 vCPU, 1 GB RAM, 10 GB disk** is enough to run the relay. A few dollars a month at most of the small-VPS providers. Building the relay on 1 GB needs swap (step 4) or build it somewhere else (also step 4).
- **Debian 12 or Ubuntu 24.04 LTS**, 64-bit. The commands assume `apt`.
- A **domain** you own, with an editable record, such as `relay.example.com`. A certificate is for a name, not a number.
- Your SSH public key, to give to the provider when you create the machine.
- A second computer, or a phone on mobile data, to test from outside.

## 1. Make the machine

At the provider, create the VPS with Debian 12 or Ubuntu 24.04, put your SSH public key on it, and note its **public IPv4 address**. Choose a region near the people who will use it, since the relay is polled for new mail.

If the provider has a cloud firewall, allow `22/tcp`, `80/tcp`, and `8443/tcp` in. Nothing else.

## 2. Point the name at it

At the place the domain was bought, add an **A record** named `relay` with the VPS's IPv4 address. Wait until it answers:

```
dig +short relay.example.com
```

If the VPS also has an IPv6 address, you may add an AAAA record for it, and then allow the ports on IPv6 too. It is simpler to skip it.

## 3. First login, and the basics

```
ssh root@relay.example.com
adduser you
usermod -aG sudo you
```

Copy your SSH key to the new user (`ssh-copy-id you@relay.example.com` from your computer), log in as that user, and turn off password and root login over SSH:

```
sudo sed -i 's/^#\?PasswordAuthentication .*/PasswordAuthentication no/; s/^#\?PermitRootLogin .*/PermitRootLogin no/' /etc/ssh/sshd_config
sudo systemctl restart ssh
```

Keep your current session open and test a new one before you close it. Then:

```
sudo apt update && sudo apt full-upgrade -y
sudo apt install -y build-essential pkg-config git curl certbot ufw unattended-upgrades
sudo ufw allow OpenSSH
sudo ufw allow 80/tcp
sudo ufw allow 8443/tcp
sudo ufw enable
```

`unattended-upgrades` installs security updates by itself.

## 4. Get the relay program onto it

The relay is not a package. Either build it on the VPS or build it on your own computer and copy it. **Build it where it will run** if you can: a binary built on a newer operating system may not run on an older one.

**On the VPS:**

```
curl https://sh.rustup.rs -sSf | sh
. "$HOME/.cargo/env"
git clone https://github.com/oofytronic/ambient-era.git
cd ambient-era
git checkout trunk
cargo build -p ambient-relay --release --locked
```

`rustup` reads `rust-toolchain.toml` and installs the right compiler. On 1 GB of memory the build can run out. Add swap first and then build again:

```
sudo fallocate -l 2G /swapfile && sudo chmod 600 /swapfile
sudo mkswap /swapfile && sudo swapon /swapfile
```

If the repository is private, clone it with a token or an SSH deploy key.

**Or on your own Linux computer**, if it is the same architecture and a similar or older distribution: build the same way and copy `target/release/ambient-relay` up with `scp`. If it will not start on the VPS (a `GLIBC` error), build on the VPS instead.

Install it, and make the user that will run it and the places it writes:

```
sudo install -m 0755 target/release/ambient-relay /usr/local/bin/ambient-relay
sudo useradd --system --home /var/lib/ambient-relay --shell /usr/sbin/nologin ambient
sudo install -d -o ambient -g ambient -m 0700 /var/lib/ambient-relay
sudo install -d -o ambient -g ambient -m 0700 /etc/ambient-relay/tls
```

## 5. The certificate

```
sudo certbot certonly --standalone -d relay.example.com
```

Replace the name with yours. It needs port `80` free and open, which it is. It writes `fullchain.pem` and `privkey.pem` under `/etc/letsencrypt/live/relay.example.com/`. This program does not ask for a certificate and will not accept one you make yourself. It lasts ninety days, and certbot renews it on its own.

## 6. Give the relay the certificate, now and at every renewal

The program must be able to read the certificate and must not run as root. Copy the files where it can, with a hook that copies again after each renewal and restarts the relay, because it keeps the old certificate in memory until restarted. Put your real name in place of `relay.example.com`:

```
sudo tee /etc/letsencrypt/renewal-hooks/deploy/ambient-relay.sh >/dev/null <<'HOOK'
#!/bin/sh
set -e
live=/etc/letsencrypt/live/relay.example.com
install -o ambient -g ambient -m 0600 "$live/fullchain.pem" /etc/ambient-relay/tls/fullchain.pem
install -o ambient -g ambient -m 0600 "$live/privkey.pem"   /etc/ambient-relay/tls/privkey.pem
systemctl restart ambient-relay || true
HOOK
sudo chmod +x /etc/letsencrypt/renewal-hooks/deploy/ambient-relay.sh
sudo /etc/letsencrypt/renewal-hooks/deploy/ambient-relay.sh
```

## 7. Run it as a service

```
sudo tee /etc/systemd/system/ambient-relay.service >/dev/null <<'UNIT'
[Unit]
Description=Ambient relay
After=network-online.target
Wants=network-online.target

[Service]
User=ambient
Group=ambient
ExecStart=/usr/local/bin/ambient-relay --tls /etc/ambient-relay/tls/fullchain.pem /etc/ambient-relay/tls/privkey.pem --store /var/lib/ambient-relay --bind 0.0.0.0:8443
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true
ReadWritePaths=/var/lib/ambient-relay

[Install]
WantedBy=multi-user.target
UNIT
sudo systemctl daemon-reload
sudo systemctl enable --now ambient-relay
sudo systemctl status ambient-relay --no-pager
sudo ss -ltnp | grep 8443
sudo certbot renew --dry-run
```

The relay does not log notes, messages, keys, or mailbox ids. The journal will show it starting and stopping. Do not add logging of what it receives.

## 8. Test it from outside

From your own computer (a VPS has no router in the way, so this works from anywhere):

```
openssl s_client -connect relay.example.com:8443 -servername relay.example.com </dev/null 2>/dev/null \
  | openssl x509 -noout -subject -dates
```

It should print your name and two dates ninety days apart. If it does not connect, work down this list in order: the DNS record (`dig +short relay.example.com` shows the VPS's address?), the provider's firewall for `8443`, `sudo ufw status`, `sudo systemctl status ambient-relay`, then the files in `/etc/ambient-relay/tls`.

## 9. Point the notes at it

On the computer that holds your notebook, open Aerodash, press the globe at the bottom of the left panel, then **Advanced**. Choose **Pinned relay**, type `wss://relay.example.com:8443`, and save. The globe goes green when the relay answers and everything is sent. Do the same on the second computer.

Until a second computer is paired, a green globe only tells you that this computer reached the relay.

## 10. Keep it alive

- **Certificate:** certbot renews on a timer. The hook copies the new files and restarts the relay. Look once a month: `sudo certbot certificates`.
- **Updates:** security updates install by themselves. To update the relay: `git pull` in the clone, `cargo build -p ambient-relay --release --locked`, `sudo install -m 0755 target/release/ambient-relay /usr/local/bin/`, `sudo systemctl restart ambient-relay`.
- **The store:** the relay keeps sealed blobs in `/var/lib/ambient-relay/mailboxes`. It is a copy of ciphertext, not the notebook. Losing it loses nothing the computers do not have, because each sends again from its own log. Do not edit it by hand. The provider's snapshot backups are optional.
- **If it will not start:** `journalctl -u ambient-relay -n 50` before deleting anything. The relay refuses a file it cannot read, so a bad read is not saved over the real mail.
- **A second relay later:** the replacement test in [../v0.3-plan.md](../v0.3-plan.md) Phase 5 needs another one. A second small VPS at a different provider, with its own name, is the honest test.

## The VPS as the second computer

Not with the window as it stands. The window can only pair a second folder on the same machine, and a VPS has no desktop. The command line pairs across machines (`ambient device`, `ambient pair`), and it can hold a second device without a window. See "The Pi as the second computer" in [raspberry-pi.md](raspberry-pi.md), which applies here unchanged. Use a laptop as the second computer until Phase 3 builds the window flow.

## When it is done

Write what happened in [HISTORY.md](../../HISTORY.md): the date, the provider and size, how long the build took, the commit, what you had to fix in this page, and the output of the test in step 8. Tick Phase 4 in [../v0.3-plan.md](../v0.3-plan.md).
