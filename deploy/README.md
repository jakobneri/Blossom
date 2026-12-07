# Deployment (self-hosted)

Spec §16. Kein Docker: ein Binary, systemd, davor Cloudflare Tunnel oder ein eigener Reverse-Proxy mit TLS. Läuft auf jedem Linux mit systemd (x86_64 oder aarch64); Referenz ist ein Raspberry Pi 5.

| Datei | Ziel auf dem Server |
|---|---|
| `blossomd.service` | `/etc/systemd/system/blossomd.service` |
| `config.example.toml` | `/etc/blossom/config.toml` |
| `secrets.example.toml` | `/etc/blossom/secrets.toml` (Rechte `0600`, Besitzer `blossom`) |
| `cloudflared.example.yml` | Ingress-Eintrag im Cloudflare Tunnel |
| `Caddyfile.example` | Alternative: Reverse-Proxy mit automatischem TLS |
| `backup/blossom-backup.sh` | nächtlicher Snapshot + restic (M1/M6) |

Ersteinrichtung:

```bash
sudo useradd --system --home /var/lib/blossom --shell /usr/sbin/nologin blossom
sudo install -d -o blossom -g blossom -m 0750 /var/lib/blossom
sudo install -d -m 0755 /etc/blossom
sudo install -m 0755 blossomd /usr/local/bin/blossomd
sudo install -m 0644 deploy/config.example.toml /etc/blossom/config.toml
sudo install -o blossom -g blossom -m 0600 deploy/secrets.example.toml /etc/blossom/secrets.toml
sudo install -m 0644 deploy/blossomd.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now blossomd
```

Update: Binary tauschen, `sudo systemctl restart blossomd`. Migrationen laufen beim Start.
