# web/: Hinweise für Claude

Webapp für Blossom (Spec §14). React + TypeScript + Vite, statisch gebaut und per `rust-embed` in `blossomd` eingebettet. Node nur zur Build-Zeit.

- Daten nur über die REST-API `/api/v1` (Spec §10) und SSE `/api/v1/events`. Keine eigene Logik, die in die Service-Schicht gehört.
- Auth über Session-Cookie (HttpOnly) plus CSRF-Token; keine Tokens in `localStorage`.
- Editor: CodeMirror 6. 3D-Graph: `3d-force-graph` (three.js), Layout im Web Worker, Ziel 5.000 Nodes flüssig.
- Bundle klein halten: Graph und Editor per `import()` nachladen.
- Strikte CSP: kein Inline-Script, keine externen CDNs.
- Farben aus dem Logo: `#F28DB2`, `#FBD3E0`, Hintergrund `#232634` → `#0D0F15`.

```bash
npm ci
npm run dev     # Proxy auf blossomd unter 127.0.0.1:8080
npm run build
npm run lint
```
