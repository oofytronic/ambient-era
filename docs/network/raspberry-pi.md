# A Raspberry Pi as the relay

Written 2026-12-01. **None of these commands has been run on a Pi.** They were written from the relay's own flags (`crates/ambient-relay/src/main.rs`), from [standing-up.md](standing-up.md), and from how Raspberry Pi OS and Let's Encrypt work. Expect to fix a command. If one is wrong, fix it here in the same commit as the fix and say so in [HISTORY.md](../../HISTORY.md). Do not follow this for the first time on a machine that holds anything you cannot lose.

This is v0.3 Phase 4 of [../v0.3-plan.md](../v0.3-plan.md). It makes the Pi the relay. It does not make it a second notes computer. See "The Pi as the second computer" at the end.

## What you need

- A Raspberry Pi 4 or 5 (3B+ works, slowly), with a power supply and an SD card or SSD of at least 16 GB. A relay stores sealed blobs, so it needs little disk.
- A wired network connection. Wi-Fi works and is worse for something meant to stay up.
- A way into your router.
- **A name.** A domain you own, with a record you can edit, such as `relay.example.com`. A certificate is for a name, not a number.
- A second computer that can reach the internet from *outside* your home network, to test (a phone on mobile data is enough).

## 0. Check the house can be reached

Look at the address your router was given by the provider (its "WAN" or "internet" address). If it starts with `10.`, `192.168.`, `172.16.` to `172.31.`, or `100.64.` to `100.127.`, your provider has put the house behind another network (CGNAT) and **no machine in it can be a relay**. Ask the provider for a public address (often free or a few dollars), or use a small VPS instead, with the same steps from step 3 on.

If the address is public, it may still change. Most home addresses do. Step 2 deals with it.

## 1. Put the operating system on it

1. Use Raspberry Pi Imager. Choose **Raspberry Pi OS Lite (64-bit)**. No desktop is needed.
2. In the imager's settings set a hostname (`relay`), turn on SSH, and set a user and a strong password, or add your SSH public key. Set the time zone.
3. Boot it on the network cable. From your own computer: `ssh youruser@relay.local`.
4. Update, and install what the build and the certificate need:

```
sudo apt update && sudo apt full-upgrade -y
sudo apt install -y build-essential pkg-config git curl certbot ufw
sudo reboot
```

5. Give it the same address every time. In the router, make a DHCP reservation for the Pi's network address, so port forwarding in step 3 keeps pointing at it.

## 2. The name, and an address that follows you

At the place the domain was bought, add an **A record** named `relay` that points at your home's public address.

If your public address changes, either use a dynamic DNS service your registrar or router supports (it updates the record when the address changes), or accept that you will edit the record when the relay stops answering. **When the globe turns gray, check this record first.**

## 3. Let the internet reach it

In the router, forward two ports to the Pi's reserved address:

| Port | Why |
|:--|:--|
| `80` | Let's Encrypt opens this once to check the name is yours, and again at each renewal. Nothing else listens on it |
| `8443` | The relay. It is a TLS port. Using `443` is possible and needs a capability on the program; `8443` avoids that |

Then on the Pi:

```
sudo ufw allow OpenSSH
sudo ufw allow 80/tcp
sudo ufw allow 8443/tcp
sudo ufw enable
```

## 4. Ask for the certificate

```
sudo certbot certonly --standalone -d relay.example.com
```

Replace the name with yours. It writes `fullchain.pem` and `privkey.pem` under `/etc/letsencrypt/live/relay.example.com/`. This program does not ask for a certificate, and it will not accept one you make yourself. It lasts ninety days.

## 5. Build the relay

The relay is not a package. It is built from this repository.

```
curl https://sh.rustup.rs -sSf | sh
. "$HOME/.cargo/env"
git clone https://github.com/oofytronic/ambient-era.git
cd ambient-era
git checkout trunk
cargo build -p ambient-relay --release --locked
```

`rustup` reads `rust-toolchain.toml` and installs the right compiler. On a Pi 4 expect something like ten to thirty minutes, more on a 3B+. If it runs out of memory, add swap (`sudo dphys-swapfile swapoff`, raise `CONF_SWAPSIZE` in `/etc/dphys-swapfile` to `2048`, then `swapon`) and run it again. If the repository is private, clone it with a token or an SSH deploy key. The program is `target/release/ambient-relay`.

Install it, and make the user that will run it and the places it writes:

```
sudo install -m 0755 target/release/ambient-relay /usr/local/bin/ambient-relay
sudo useradd --system --home /var/lib/ambient-relay --shell /usr/sbin/nologin ambient
sudo install -d -o ambient -g ambient -m 0700 /var/lib/ambient-relay
sudo install -d -o ambient -g ambient -m 0700 /etc/ambient-relay/tls
```

## 6. Give the relay the certificate, now and at every renewal

The program must be able to read the certificate and must not run as root. Put copies where it can, with a hook that copies again after each renewal and restarts the relay (it keeps the old certificate in memory until it is restarted):

```
sudo tee /etc/letsencrypt/renewal-hooks/deploy/ambient-relay.sh >/dev/null <<'HOOK'
#!/bin/sh
set -e
live=/etc/letsencrypt/live/relay.example.com
install -o ambient -g ambient -m 0600 "$live/fullchain.pem" /etc/ambient-relay/tls/fullchain.pem
install -o ambient -g ambient -m 0600 "$live/privkey.pem"   /etc/ambient-relay/tls/privkey.pem
systemctl restart ambient-relay
HOOK
sudo chmod +x /etc/letsencrypt/renewal-hooks/deploy/ambient-relay.sh
sudo RENEWED_LINEAGE=/etc/letsencrypt/live/relay.example.com \
  /etc/letsencrypt/renewal-hooks/deploy/ambient-relay.sh || true
```

(The last line runs the hook once now. It may complain that the service does not exist yet. That is fine; step 7 creates it.)

Put your real name in place of `relay.example.com` in the hook.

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
```

Then run the hook once more so it restarts onto the real files:

```
sudo RENEWED_LINEAGE=/etc/letsencrypt/live/relay.example.com \
  /etc/letsencrypt/renewal-hooks/deploy/ambient-relay.sh
```

Check it is listening and the renewal will work:

```
sudo ss -ltnp | grep 8443
sudo certbot renew --dry-run
```

The relay does not log notes, messages, keys, or mailbox ids. The system journal will show it starting and stopping. Do not add logging of what it receives.

## 8. Test it from outside the house

From a computer that is **not on your home network**, or a phone on mobile data with a hotspot, because some routers cannot reach their own public address from inside:

```
openssl s_client -connect relay.example.com:8443 -servername relay.example.com </dev/null 2>/dev/null \
  | openssl x509 -noout -subject -dates
```

That should print your name and dates 90 days apart. If it does not connect, work down this list in order: the DNS record (does `dig +short relay.example.com` show your public address?), the router forward for `8443`, `ufw status`, `systemctl status ambient-relay`, then the certificate files.

## 9. Point the notes at it

On the computer that holds your notebook, open Aerodash, press the globe at the bottom of the left panel, then **Advanced**. Choose **Pinned relay** and type `wss://relay.example.com:8443`. Save. The globe goes green when the Pi answers and everything is sent. Do the same on the second computer.

A relay another computer reaches is the point of v0.3. Until a second computer is paired, a green globe only tells you that this computer reached the relay.

## 10. Keep it alive

- **Certificate:** certbot renews on its own (a `systemd` timer). The hook copies the new files and restarts the relay. Look once a month: `sudo certbot certificates`.
- **Updates:** `sudo apt update && sudo apt upgrade`. To update the relay itself: `git pull` in the clone, rebuild with `cargo build -p ambient-relay --release --locked`, `sudo install` it again, `sudo systemctl restart ambient-relay`.
- **The store:** the relay keeps sealed blobs in `/var/lib/ambient-relay/mailboxes`. It is a copy of ciphertext, not the notebook. Losing it loses nothing the computers do not have: each one sends again from its own log. Do not edit it by hand.
- **Power cuts:** the store is written whole and renamed, and the relay refuses a file it cannot read. If it will not start, read `journalctl -u ambient-relay -n 50` before deleting anything.
- **Security of the Pi itself:** the relay cannot read notes, but the Pi is still a computer on the internet. Use key-only SSH, keep it updated, and do not put anything else of value on it.

## The Pi as the second computer

**Not yet, and not with the window as it stands.** Two reasons.

1. The window can only pair a second *folder* on the same computer. The command-line `ambient device` and `ambient pair` pair across machines, and there is no window flow for it yet. That is [v0.3-plan.md](../v0.3-plan.md) Phase 3.
2. Nobody has run the Aerodash window on a Pi. It needs a desktop, a graphics driver, and a long build. A Pi 5 on Raspberry Pi OS with a desktop is the likeliest to work. A laptop is a safer second computer.

If you want to try the command line on the Pi anyway, it can hold a second device without a window:

```
cd ~/ambient-era
cargo build -p ambient-cli --release --locked
./target/release/ambient device ~/pi-notebook pi        # prints an offer. Copy it
```

On the computer that holds the root, with that offer:

```
ambient pair ~/notebook "<the offer>" pi
ambient sync ~/notebook wss://relay.example.com:8443
```

Then on the Pi, `./target/release/ambient sync ~/pi-notebook wss://relay.example.com:8443` and `./target/release/ambient list ~/pi-notebook`. The offer is a short piece of text, so the two computers never have to talk to each other directly. Check the command names with `ambient` run on its own, since the usage line is the truth. Restoring from a backup and the phrase is `ambient restore <dir> <phrase> <backup folder>` ([ADR-0007](../adr/0007-recovery-is-a-file.md)).

## When it is done

Write what happened in [HISTORY.md](../../HISTORY.md): the date, the Pi model, how long the build took, the commit, what you had to fix in this page, and the output of the test in step 8. Tick Phase 4 in [../v0.3-plan.md](../v0.3-plan.md).
