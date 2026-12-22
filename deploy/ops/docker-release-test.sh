#!/usr/bin/env bash
# Docker-Release-Test: prüft ein Blossom-Image vor dem Veröffentlichen.
#
#   deploy/ops/docker-release-test.sh --new <Image> [--old <Image>] [--asset <Muster>]...
#   Beispiel: --new ghcr.io/jakobneri/blossom:v0.6.0 --old ghcr.io/jakobneri/blossom:v0.5.0 \
#             --asset heros --asset atkinson
#
# A) Frischer Start: leeres Volume, Einrichtung im Browser. Prüft Health, Setup-Token im Log,
#    /setup und die Weboberfläche samt aller in index.html verlinkten Dateien. Jedes --asset
#    muss in diesen Dateien vorkommen (Dateiname enthält Muster, z. B. gebündelte Schriften).
# B) Update (nur mit --old): altes Image auf leerem Volume starten, erfundene Einträge
#    anlegen, stoppen, neues Image auf demselben Volume starten. Prüft Health, Lesen, Suchen,
#    Schreiben, Snapshot-Befehl und dass die Daten wie vorher da sind.
# Exit 0 = bestanden. Läuft nur lokal, braucht Docker, curl, jq. Ports und Volumes tragen
# eine zufällige Kennung und werden am Ende entfernt. Es werden keine echten Daten benutzt.
set -uo pipefail

NEW="" OLD="" ASSETS=() PORT="${TEST_PORT:-18181}" KEEP=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --new) NEW="$2"; shift 2 ;;
    --old) OLD="$2"; shift 2 ;;
    --asset) ASSETS+=("$2"); shift 2 ;;
    --port) PORT="$2"; shift 2 ;;
    --keep) KEEP=1; shift ;;
    -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
    *) echo "Unbekannte Option: $1" >&2; exit 2 ;;
  esac
done
[[ -n "$NEW" ]] || { echo "--new <Image> fehlt" >&2; exit 2; }
for t in docker curl jq; do command -v "$t" >/dev/null || { echo "$t fehlt" >&2; exit 2; }; done
docker info >/dev/null 2>&1 || { echo "Docker-Daemon nicht erreichbar" >&2; exit 2; }

ID="blossomtest$RANDOM$RANDOM"
BASE="http://127.0.0.1:$PORT"
API="$BASE/api/v1"
FAILS=()
UNIQ="probe$RANDOM$RANDOM"
CONTAINER=""

ok() { echo "  ok   $1"; }
bad() { echo "  FAIL $1"; FAILS+=("$1"); }

cleanup() {
  [[ -n "$CONTAINER" ]] && docker rm -f "$CONTAINER" >/dev/null 2>&1
  if [[ $KEEP -eq 0 ]]; then docker volume rm -f "$ID-a" "$ID-b" >/dev/null 2>&1; else echo "Volumes behalten: $ID-a $ID-b"; fi
}
trap cleanup EXIT

run() { # run <Image> <Volume> [-e ...]
  local image="$1" vol="$2"; shift 2
  CONTAINER="$ID-c"
  docker rm -f "$CONTAINER" >/dev/null 2>&1
  docker run -d --name "$CONTAINER" -p "127.0.0.1:$PORT:8081" -v "$vol:/data" \
    -e BLOSSOM_FETCH_MODEL=0 "$@" "$image" >/dev/null
}
wait_health() {
  for _ in $(seq 150); do
    curl -fsS "$BASE/health" >/dev/null 2>&1 && return 0
    [[ "$(docker inspect -f '{{.State.Running}}' "$CONTAINER" 2>/dev/null)" == true ]] || break
    sleep 0.2
  done
  echo "  Container startet nicht, Log:" >&2
  docker logs --tail 15 "$CONTAINER" >&2
  return 1
}
stop() { docker stop -t 15 "$CONTAINER" >/dev/null 2>&1; docker rm "$CONTAINER" >/dev/null 2>&1; CONTAINER=""; }
call() { # call <Methode> <Pfad> [JSON]; setzt CODE und BODY
  CODE="$(curl -sS -o "$ID.body" -w '%{http_code}' -X "$1" "$API$2" \
    -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' ${3:+--data "$3"} 2>/dev/null)" || CODE=000
  BODY="$(cat "$ID.body" 2>/dev/null)"; rm -f "$ID.body"
  [[ "$CODE" == 2* ]]
}
count() { jq 'if type=="array" then length else (.items // .results // [] | length) end' <<<"$BODY" 2>/dev/null; }

echo "Image neu: $NEW${OLD:+, alt: $OLD}"
docker image inspect "$NEW" >/dev/null 2>&1 || docker pull -q "$NEW" >/dev/null 2>&1 || { echo "Image $NEW nicht verfügbar" >&2; exit 2; }
[[ -z "$OLD" ]] || docker image inspect "$OLD" >/dev/null 2>&1 || docker pull -q "$OLD" >/dev/null 2>&1 || { echo "Image $OLD nicht verfügbar" >&2; exit 2; }

# ---------- A) Frischer Start ----------
echo "== A. Frischer Start mit leerer Datenbank (neues Image)"
run "$NEW" "$ID-a"
if wait_health; then
  ok "Health nach dem Start"
  echo "  Version laut Health: $(curl -fsS "$BASE/health" | jq -r '.version // "?"')"
  docker logs "$CONTAINER" 2>&1 | grep -q "setup required" && ok "Setup-Token im Log (Einrichtung im Browser)" || bad "A: Kein Setup-Token im Log"
  [[ "$(curl -s -o /dev/null -w '%{http_code}' "$BASE/setup")" == 200 ]] && ok "/setup erreichbar" || bad "A: /setup nicht erreichbar"
  INDEX="$(curl -fsS "$BASE/")" && ok "Weboberfläche liefert index.html" || { INDEX=""; bad "A: Weboberfläche fehlt"; }
  # Alle in index.html verlinkten Dateien müssen ladbar sein; --asset-Muster müssen vorkommen.
  mapfile -t LINKS < <(grep -oE '(src|href)="/[^"]+"' <<<"$INDEX" | sed -E 's/^[a-z]+="//; s/"$//' | sort -u)
  MISSING=0; ALL="${LINKS[*]}"
  for l in "${LINKS[@]}"; do
    [[ "$(curl -s -o /dev/null -w '%{http_code}' "$BASE$l")" == 200 ]] || { bad "A: $l nicht ladbar"; MISSING=1; }
    # Schriften und Bilder stehen in den CSS-Dateien: deren Verweise mitprüfen.
    if [[ "$l" == *.css ]]; then
      for u in $(curl -fsS "$BASE$l" | grep -oE 'url\(["'"'"']?/[^)"'"'"']+' | sed -E 's/^url\(["'"'"']?//' | sort -u); do
        ALL="$ALL $u"
        [[ "$(curl -s -o /dev/null -w '%{http_code}' "$BASE$u")" == 200 ]] || { bad "A: $u nicht ladbar"; MISSING=1; }
      done
    fi
  done
  [[ $MISSING -eq 0 && ${#LINKS[@]} -gt 0 ]] && ok "${#LINKS[@]} verlinkte Dateien ladbar"
  for a in "${ASSETS[@]}"; do
    grep -qi -- "$a" <<<"$ALL" && ok "Asset '$a' wird ausgeliefert" || bad "A: Asset '$a' fehlt in den ausgelieferten Dateien"
  done
  [[ "$(curl -s -o /dev/null -w '%{http_code}' "$API/notes")" == 401 ]] && ok "API ohne Token abgewiesen (401)" || bad "A: API ohne Token nicht 401"
  # PID 1 ist nach entrypoint und gosu der Server selbst.
  PUID="$(docker exec "$CONTAINER" cat /proc/1/status 2>/dev/null | sed -n 's/^Uid:[[:space:]]*\([0-9]*\).*/\1/p')"
  [[ -n "$PUID" && "$PUID" != 0 ]] && ok "Server läuft ohne Root (uid $PUID)" || bad "A: Server läuft als root oder Benutzer unklar"
else bad "A: Container startet nicht"; fi
stop

# ---------- B) Update ----------
if [[ -z "$OLD" ]]; then
  echo "== B. Update übersprungen (kein --old)"
else
  echo "== B. Update von altem auf neues Image, gleiche Datenbank"
  run "$OLD" "$ID-b" -e BLOSSOM_ADMIN_EMAIL=probe@example.invalid
  if ! wait_health; then bad "B: Altes Image startet nicht"; else
    ok "Altes Image startet ($(curl -fsS "$BASE/health" | jq -r '.version // "?"'))"
    TOKEN="$(docker exec -u blossom "$CONTAINER" blossomd --config /data/config.toml token create --name probe 2>/dev/null | tail -n1)"
    if [[ -z "$TOKEN" ]]; then bad "B: Token anlegen scheitert"; else
      IDS=()
      for i in 1 2 3; do
        call POST /notes "{\"title\":\"Alt $i\",\"path\":\"Probe/\",\"body_md\":\"Alter Inhalt $i $UNIQ\"}" && IDS+=("$(jq -r .id <<<"$BODY")") || bad "B: Notiz $i anlegen (HTTP $CODE)"
      done
      call POST /knowledge "{\"content\":\"Erfundenes Wissen $UNIQ\",\"kind\":\"fact\"}" && ok "3 Notizen und Wissen angelegt" || bad "B: Wissen anlegen (HTTP $CODE)"
      stop
      run "$NEW" "$ID-b"
      if ! wait_health; then bad "B: Neues Image startet nicht auf der Datenbank des alten"; else
        ok "Neues Image startet und migriert ($(curl -fsS "$BASE/health" | jq -r '.version // "?"'))"
        call GET "/notes/${IDS[0]}" && [[ "$(jq -r .title <<<"$BODY")" == "Alt 1" ]] && ok "Alte Notiz lesbar" || bad "B: Alte Notiz lesbar (HTTP $CODE)"
        call GET "/search?q=$UNIQ" && [[ "$(count)" -ge 1 ]] && ok "Suche findet Altes" || bad "B: Suche findet Altes (HTTP $CODE)"
        call GET "/notes?limit=100" && [[ "$(count)" -ge 3 ]] && ok "Liste zeigt 3 Notizen" || bad "B: Liste zeigt 3 Notizen (HTTP $CODE)"
        call GET "/knowledge?limit=100" && [[ "$(count)" -ge 1 ]] && ok "Wissen lesbar" || bad "B: Wissen lesbar (HTTP $CODE)"
        call POST /notes "{\"title\":\"Neu 1\",\"path\":\"Probe/\",\"body_md\":\"Vom neuen Image $UNIQ-neu\"}" && ok "Schreiben" || bad "B: Schreiben (HTTP $CODE)"
        call GET "/search?q=$UNIQ-neu" && [[ "$(count)" -ge 1 ]] && ok "Suche findet Neues" || bad "B: Suche findet Neues (HTTP $CODE)"
        docker exec -u blossom "$CONTAINER" blossomd --config /data/config.toml snapshot /data/snapshots/probe.db >/dev/null 2>&1 \
          && ok "Snapshot-Befehl im Image" || bad "B: Snapshot-Befehl wie in setup.sh scheitert (fehlt /data/snapshots?)"
        docker logs "$CONTAINER" 2>&1 | grep -qi "panic" && bad "B: Panic im Log" || ok "Keine Panics im Log"
        # Neustart auf demselben Volume: config.toml und secrets.toml bleiben, Daten bleiben.
        docker restart "$CONTAINER" >/dev/null && wait_health && call GET "/notes/${IDS[1]}" && ok "Neustart: Daten bleiben" || bad "B: Neustart verliert Daten"
      fi
    fi
  fi
  stop
fi

echo
if [[ ${#FAILS[@]} -eq 0 ]]; then echo "BESTANDEN: ja"; exit 0; fi
echo "BESTANDEN: nein, ${#FAILS[@]} Prüfung(en) gescheitert:"
printf '  - %s\n' "${FAILS[@]}"
KEEP=1
exit 1
