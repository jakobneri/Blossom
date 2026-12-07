# 0002: Self-hosted statt Pi-only

- Status: angenommen
- Datum: 2026-12-07

## Kontext

Spec v1.0 legte als Hosting einen Raspberry Pi 5 fest (D4). Blossom soll aber auf jeder eigenen Hardware laufen können.

## Entscheidung

Blossom ist self-hosted und hardware-neutral: jeder Linux-Rechner mit systemd, `x86_64` oder `aarch64`. Der Raspberry Pi 5 bleibt Referenz-Hardware und Maßstab für das Effizienz-Budget. Öffentlich erreichbar über Cloudflare Tunnel (Referenz) oder einen eigenen Reverse-Proxy mit TLS.

## Konsequenzen

- CI baut Release-Binaries für beide Architekturen.
- Code enthält keine Pi-, Cloudflare- oder Synology-spezifischen Annahmen; Umgebungsspezifisches liegt in Config und `deploy/`.
- Spec D4, D14, §1, §6, §16, §17 angepasst (v1.1).
