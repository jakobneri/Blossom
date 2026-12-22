# Mitmachen

Projektregeln und Befehle stehen in [CLAUDE.md](CLAUDE.md), Architektur und Verhalten in [docs/spec.md](docs/spec.md) und den [ADRs](docs/adr/README.md).

## Lizenz und Sign-off

Beiträge stehen unter derselben Lizenz wie das Projekt, [FSL-1.1-MIT](LICENSE.md). Mit dem Sign-off bestätigst Du das [Developer Certificate of Origin](https://developercertificate.org/): Du darfst den Beitrag unter dieser Lizenz einreichen.

```bash
git commit -s
```

Name und E-Mail aus dem Sign-off sind öffentlich. Ein GitHub-Name und die Noreply-Adresse von GitHub genügen.

## Pull Requests

- Branch vom aktuellen `main`: mit Schreibrecht direkt im Repo, sonst im eigenen Fork. Für die neue Oberfläche heißen Branches `neu/<thema>`.
- Ein Thema pro PR, möglichst unter 600 Zeilen Diff, einzeln prüfbar und lauffähig.
- Commit-Messages auf Englisch im Imperativ, Doku und Spec auf Deutsch.
- Die betroffenen Checks laufen vor dem PR lokal, das Ergebnis steht im PR.
- PRs zur neuen Oberfläche mergt nur der Projektinhaber.

Ein Merge auf `main` kann sofort live gehen. Unfertiges ist deshalb abgeschaltet, und Schemaänderungen sind nur hinzufügend, siehe [ADR 0026](docs/adr/0026-felder-und-themen.md).

## Das Repo ist öffentlich

In PR-Texten, Commits, Beispielen und Screenshots stehen keine

- Namen von Personen (außer Autor und Sign-off des Commits),
- Links auf private Projekte oder Chats,
- Zugangsdaten, echten Einträge, Hostnamen oder Adressen.

Beispieldaten sind frei erfunden.

## Neue Oberfläche

Vor dem Start eines Pakets: [docs/neu/STATUS.md](docs/neu/STATUS.md) zeigt, was startklar ist, [docs/neu/besitz.md](docs/neu/besitz.md), wer in welchem Verzeichnis schreibt.
