# 0018: Terminal-UI, WebGPU-Graph und Token-Login für lokale Web-Sessions

- Status: angenommen
- Datum: 2026-12-10

## Kontext

Ein Mitwirkender hat die Webapp im Terminal-Stil umgebaut (Seitenleiste, Befehlspalette, Themes, i18n de/en) und den 3D-Graph auf `WebGPURenderer` (WebGL2-Fallback) mit InstancedMesh, Layout im Worker und Profiler umgestellt. Für lokale Tests ohne Google-Login braucht die Webapp außerdem eine Anmeldung per API-Token.

## Entscheidung

- Standard-Theme bleibt Blossom-Rosa (`blossom_rose`, Akzent `#f28db2`); weitere Themes sind Presets. `ui.colors.*` aus `blossom.toml` überschreibt das Preset.
- Einstellungen zeigen weiterhin alle Sektionen samt Vorschau-Graph; die Graph-Konfiguration ist zusätzlich als Seitenleiste im Graph erreichbar, standardmäßig eingeklappt (Handy).
- Neuer Endpunkt `POST /api/v1/session/token` (Body `{ "token": "bls_…" }`) setzt das HttpOnly-Session-Cookie. Er akzeptiert nur Tokens vom Typ `web` (`blossomd token create --kind web`); Agent- und Android-Tokens werden abgelehnt (401), damit sich kein eingeschränktes Token zu voller Web-Session hochstuft. Jeder Login erzeugt einen Audit-Eintrag `session.create_token`.

## Konsequenzen

- Web-Tokens sind gleichwertig zu einer Google-Session; sie gehören nur auf vertrauenswürdige Geräte.
- Die Playwright-Tests gelten für die neue Navigation (`.rail-nav`, auf dem Handy hinter dem Menü-Knopf).
