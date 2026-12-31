# 0023: Lizenz FSL-1.1-MIT

- Status: angenommen
- Datum: 2026-12-11

## Kontext

Das Repo soll öffentlich werden. Andere sollen Blossom lesen und selbst hosten dürfen, aber kein konkurrierendes Produkt oder keinen Hosting-Dienst daraus machen (Blossom Business bleibt exklusiv, siehe business-spec F9). Bisher galt „keine Lizenz, später vielleicht MIT“.

## Entscheidung

Das Repo steht unter der Functional Source License, Version 1.1, MIT Future License (FSL-1.1-MIT), Copyright siehe `LICENSE.md`. Der Text liegt unverändert nach der offiziellen Vorlage von fsl.software in `LICENSE.md`. Jede Version wird zwei Jahre nach Veröffentlichung automatisch MIT.

Verworfen: BSL 1.1 (Nutzungsgrenze und Frist frei wählbar, mehr Aufwand ohne Mehrwert), AGPL-3.0 (erlaubt kommerzielle Konkurrenz-Hosts).

## Folgen

- FSL gilt formal als „source available“, nicht als Open Source (OSI). Das README sagt das offen.
- `license = "FSL-1.1-MIT"` im Cargo-Workspace und in `web/package.json`.
- Externe Beiträge brauchen künftig eine klare Regelung (CLA oder DCO), bevor Pull Requests von Dritten angenommen werden.
