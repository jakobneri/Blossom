# web/: Hinweise für Claude

Webapp für Blossom (Spec §14). React + TypeScript + Vite, statisch gebaut und per `rust-embed` in `blossomd` eingebettet. Node nur zur Build-Zeit.

- Daten nur über die REST-API `/api/v1` (Spec §10) und SSE `/api/v1/events`. Keine eigene Logik, die in die Service-Schicht gehört.
- Auth über Session-Cookie (HttpOnly) plus CSRF-Token; keine Tokens in `localStorage`.
- Oberfläche: `src/neu/` (zwei Seiten: `index.html` = Anmeldung und Einrichtung, `neu.html` = Oberfläche unter `/neu`, ADR 0026). Seiten per `import()` nachladen.
- Strikte CSP: kein Inline-Script, keine externen CDNs.
- Farben aus dem Logo: `#F28DB2`, `#FBD3E0`, Hintergrund `#232634` → `#0D0F15`.

```bash
npm ci
npm run dev     # Proxy auf blossomd unter 127.0.0.1:8081
npm run build
npm run lint
```
