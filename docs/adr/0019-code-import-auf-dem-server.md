# 0019: Code-Graphen baut der Server selbst

- Status: angenommen
- Datum: 2026-12-10
- Ändert: [0010](0010-code-graphen.md) (Punkt 3)

## Kontext

ADR 0010 ließ Graphify nur auf dem Entwicklerrechner laufen und verlangte einen Upload per Token. Das ist für den Projektinhaber zu umständlich: Token erzeugen, Rechner mit Repo, Skript. Er will eine Repo-URL angeben (Webapp, MCP) und fertig.

## Entscheidung

1. `blossomd` baut Code-Graphen aus GitHub-Repos selbst: `git clone --depth 1`, dann `GRAPHIFY_BACKEND=none graphify .`, dann derselbe Import wie beim Upload (`import_code_graph`). Neu: Service `import_code_repo`, MCP-Tool `import_code_repo`, REST `POST /code-graphs/import-repo`.
2. **Graphify bleibt ein externes Programm**, kein tree-sitter im Binary. `blossomd` startet es nur auf Anfrage (kein Hintergrundjob, kein Polling). Installation per `deploy/code/install-graphify.sh` in ein eigenes venv, vom Deploy-Skript angestoßen. Ein Rust-Nachbau würde das Binary um viele MB vergrößern (Gründe wie in 0010).
3. Nur `https://github.com/<owner>/<repo>` bzw. `owner/repo` mit sicheren Zeichen, damit der Server nicht als Proxy für beliebige URLs oder Git-Optionen taugt.
4. Private Repos: `github_token` in `secrets.toml` (0600), per `GIT_CONFIG_*`-Umgebung an `git`, nie als Argument.
5. Höchstens ein Import gleichzeitig, Timeout je Programm (`[code].timeout_secs`), temporäres Verzeichnis wird immer gelöscht. Grenzen aus 0010 (Knoten, Kanten) gelten unverändert.

## Konsequenzen

- Kein Token-Upload mehr nötig; `push-graph.sh` bleibt für Rechner ohne Server-Zugriff aufs Repo.
- Zweites Programm (Python) auf dem Server, aber nur kurzzeitig laufend. Es teilt sich das Speicherlimit des Dienstes.
- Der Graph zeigt den Stand des Klons (`built_at_commit`).
