#!/usr/bin/env bash
# Rollback-Probe: Prüft, dass ein Server-Rollback auf einer schon migrierten Datenbank klappt.
#
#   deploy/ops/rollback-probe.sh --old <blossomd-alt> --new <blossomd-neu> [--db <snapshot.db>] [--keep] [--strict]
#
# Ablauf (alles auf einer Kopie, nie auf der echten Datenbank):
#   1. Kopie der Datenbank anlegen (--db) oder mit dem ALTEN Binary eine Testdatenbank mit
#      erfundenen Einträgen erzeugen. Ein API-Token anlegen.
#   2. NEUEN Server auf der Kopie starten (migriert), lesen, suchen, Einträge anlegen,
#      ändern und verschieben, beenden.
#   3. ALTEN Server auf derselben Datenbank starten und prüfen: Health, alles Alte und Neue
#      lesbar, Suche findet es, Schreiben, Ändern, Verschieben und Löschen gehen.
#   4. Integritätsprüfung der Datenbank.
# Verweigert der alte Server die neuere Schema-Version (Absicht), gilt der Rollback per Snapshot
# (update.sh --rollback) und wird geprüft; mit --strict zählt das als Fehler.
# Exit 0 = bestanden, sonst 1 mit Liste der gescheiterten Prüfungen.
#
# --db muss ein Snapshot sein (`blossomd snapshot <Datei>`), nicht die laufende Datei.
# Voraussetzung: bash, curl, jq, python3. Der Server läuft ohne Embedding-Modell
# (nur Volltextsuche), das reicht für die Probe.
set -uo pipefail

OLD="" NEW="" SRC="" KEEP=0 STRICT=0 PORT="${PROBE_PORT:-18099}"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --old) OLD="$2"; shift 2 ;;
    --new) NEW="$2"; shift 2 ;;
    --db) SRC="$2"; shift 2 ;;
    --port) PORT="$2"; shift 2 ;;
    --keep) KEEP=1; shift ;;
    --strict) STRICT=1; shift ;; # alter Server muss auf der migrierten Datenbank laufen
    -h|--help) sed -n '2,22p' "$0"; exit 0 ;;
    *) echo "Unbekannte Option: $1" >&2; exit 2 ;;
  esac
done
[[ -x "$OLD" && -x "$NEW" ]] || { echo "--old und --new müssen ausführbare blossomd-Dateien sein" >&2; exit 2; }
[[ -z "$SRC" || -f "$SRC" ]] || { echo "Datenbank nicht gefunden: $SRC" >&2; exit 2; }
for t in curl jq python3; do command -v "$t" >/dev/null || { echo "$t fehlt" >&2; exit 2; }; done

W="$(mktemp -d)"
PID=""
FAILS=()
BASE="http://127.0.0.1:$PORT"
API="$BASE/api/v1"
UNIQ="probe$RANDOM$RANDOM" # Suchbegriff, den es sonst nirgends gibt

stop_server() {
  [[ -n "$PID" ]] || return 0
  kill -TERM "$PID" 2>/dev/null
  for _ in $(seq 50); do kill -0 "$PID" 2>/dev/null || break; sleep 0.1; done
  kill -KILL "$PID" 2>/dev/null
  wait "$PID" 2>/dev/null
  PID=""
}
cleanup() {
  stop_server
  if [[ $KEEP -eq 1 ]]; then echo "Arbeitsordner behalten: $W"; else rm -rf "$W"; fi
}
trap cleanup EXIT

ok() { echo "  ok   $1"; }
bad() { echo "  FAIL $1"; FAILS+=("$2: $1"); }
check() { # check <Phase> <Beschreibung> <Befehl...>
  local phase="$1" what="$2"; shift 2
  if "$@" >/dev/null 2>&1; then ok "$what"; else bad "$what" "$phase"; fi
}

mkdir -p "$W/data"
cat > "$W/config.toml" <<CFG
[server]
listen = "127.0.0.1:$PORT"

[storage]
data_dir = "$W/data"

[auth]
secrets_file = "$W/secrets.toml"
allowed_google_accounts = ["probe@example.invalid"]
CFG
printf 'google_client_id = ""\ngoogle_client_secret = ""\n' > "$W/secrets.toml"
chmod 600 "$W/secrets.toml"

start_server() { # start_server <Binary> <Phase>
  stop_server
  "$1" --config "$W/config.toml" >"$W/server-$2.log" 2>&1 &
  PID=$!
  for _ in $(seq 100); do
    curl -fsS "$BASE/health" >/dev/null 2>&1 && return 0
    kill -0 "$PID" 2>/dev/null || break
    sleep 0.1
  done
  echo "  Server ($2) startet nicht, Log:" >&2
  tail -n 15 "$W/server-$2.log" >&2
  return 1
}

# curl mit Token; setzt $CODE und $BODY.
call() { # call <Methode> <Pfad> [JSON]
  local out
  out="$(curl -sS -o "$W/body" -w '%{http_code}' -X "$1" "$API$2" \
    -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
    ${3:+--data "$3"} 2>&1)" || { CODE=000; BODY=""; return 1; }
  CODE="$out"; BODY="$(cat "$W/body")"
  [[ "$CODE" == 2* ]]
}
call_ok() { call "$@" >/dev/null 2>&1; }

jq_eq() { [[ "$(jq -r "$1" <<<"$BODY")" == "$2" ]]; }

# ---------- 1. Datenbank vorbereiten ----------
echo "== 1. Vorbereitung"
DB="$W/data/blossom.db"
if [[ -n "$SRC" ]]; then
  cp "$SRC" "$DB" && ok "Kopie von $(basename "$SRC") angelegt" || { echo "Kopieren scheitert" >&2; exit 1; }
fi
TOKEN="$("$OLD" --config "$W/config.toml" token create --name probe --scopes notes:read,notes:write,knowledge:read,knowledge:write 2>/dev/null | tail -n1)"
[[ -n "$TOKEN" ]] || { echo "Token anlegen scheitert (altes Binary)" >&2; exit 1; }
ok "Token angelegt"

start_server "$OLD" seed || exit 1
ok "Altes Binary $("$OLD" --version) startet auf der Datenbank"
SEED_IDS=()
for i in 1 2 3; do
  if call POST /notes "{\"title\":\"Seed $i\",\"path\":\"Probe-Alt/\",\"body_md\":\"Alter Inhalt $i $UNIQ-alt\",\"tags\":[\"probe\"]}"; then
    SEED_IDS+=("$(jq -r .id <<<"$BODY")")
  else bad "Seed-Notiz $i anlegen (HTTP $CODE)" seed; fi
done
call_ok POST /knowledge "{\"content\":\"Erfundenes Wissen $UNIQ-alt\",\"kind\":\"fact\",\"entities\":[{\"name\":\"ProbeThema\"}]}" \
  && ok "Seed-Wissen angelegt" || bad "Seed-Wissen anlegen (HTTP $CODE)" seed
stop_server
[[ ${#FAILS[@]} -eq 0 ]] || { printf 'Abbruch: %s\n' "${FAILS[@]}" >&2; exit 1; }
# Stand vor dem neuen Server, wie der Snapshot vor einem Deploy.
cp "$DB" "$W/pre-migration.db"
[[ -f "$DB-wal" ]] && cp "$DB-wal" "$W/pre-migration.db-wal"

# ---------- 2. Neuer Server ----------
echo "== 2. Neuer Server $("$NEW" --version) migriert und schreibt"
start_server "$NEW" new || { bad "Neuer Server startet" neu; printf '\nBESTANDEN: nein\n'; exit 1; }
ok "Neuer Server startet (Migration)"
check neu "Health" curl -fsS "$BASE/health"
call GET "/notes/${SEED_IDS[0]}" && jq_eq .title "Seed 1" && ok "Alte Notiz lesbar" || bad "Alte Notiz lesbar (HTTP $CODE)" neu
call GET "/search?q=$UNIQ-alt" && [[ "$(jq 'length' <<<"$BODY" 2>/dev/null)" != "0" ]] && ok "Suche findet Altes" || bad "Suche findet Altes (HTTP $CODE)" neu

NEW_IDS=()
for i in 1 2 3; do
  if call POST /notes "{\"title\":\"Neu $i\",\"path\":\"Probe-Neu/\",\"body_md\":\"Neuer Inhalt $i $UNIQ-neu\"}"; then
    NEW_IDS+=("$(jq -r .id <<<"$BODY")")
  else bad "Neue Notiz $i anlegen (HTTP $CODE)" neu; fi
done
[[ ${#NEW_IDS[@]} -eq 3 ]] && ok "3 Notizen angelegt"
call_ok POST /notes/move "{\"ids\":[\"${NEW_IDS[0]}\",\"${SEED_IDS[0]}\"],\"folder\":\"Probe-Verschoben/\"}" \
  && ok "2 Notizen verschoben" || bad "Notizen verschieben (HTTP $CODE)" neu
call GET "/notes/${NEW_IDS[1]}" && VER="$(jq -r .version <<<"$BODY")" \
  && call_ok PATCH "/notes/${NEW_IDS[1]}" "{\"version\":$VER,\"body_md\":\"Geändert vom neuen Server $UNIQ-neu\"}" \
  && ok "Notiz geändert" || bad "Notiz ändern (HTTP $CODE)" neu
call_ok POST /knowledge "{\"content\":\"Neues Wissen $UNIQ-neu\",\"kind\":\"fact\",\"entities\":[{\"name\":\"ProbeThema\"}]}" \
  && ok "Wissen angelegt" || bad "Wissen anlegen (HTTP $CODE)" neu
stop_server

# ---------- 3. Alter Server auf migrierter Datenbank ----------
echo "== 3. Alter Server $("$OLD" --version) auf derselben Datenbank"
if ! start_server "$OLD" rollback; then
  if grep -q "newer than this blossomd supports" "$W/server-rollback.log" && [[ $STRICT -eq 0 ]]; then
    # Beschlossen (22.12.): Der alte Server verweigert eine neuere Schema-Version absichtlich,
    # Rollback geht über den Snapshot vor dem Deploy (update.sh --rollback). Das wird geprüft.
    ok "Alter Server verweigert die neuere Schema-Version (erwartet), Rollback per Snapshot"
    rm -f "$DB" "$DB-wal" "$DB-shm"; cp "$W"/pre-migration.db "$DB"; [[ -f "$W/pre-migration.db-wal" ]] && cp "$W/pre-migration.db-wal" "$DB-wal"
    if start_server "$OLD" snapshot; then
      ok "Alter Server startet mit dem Snapshot vor der Migration"
      call GET "/notes/${SEED_IDS[1]}" && jq_eq .title "Seed 2" && ok "Snapshot: alte Notiz lesbar" || bad "Snapshot: alte Notiz lesbar (HTTP $CODE)" snapshot
      call GET "/search?q=$UNIQ-alt" && [[ "$(jq 'length' <<<"$BODY" 2>/dev/null)" != "0" ]] && ok "Snapshot: Suche findet Altes" || bad "Snapshot: Suche findet Altes (HTTP $CODE)" snapshot
      call_ok POST /notes "{\"title\":\"Nach Snapshot-Rollback\",\"path\":\"Probe-Neu/\",\"body_md\":\"Geschrieben $UNIQ-rb\"}" && ok "Snapshot: Schreiben" || bad "Snapshot: Schreiben (HTTP $CODE)" snapshot
      echo "  Hinweis: Änderungen des neuen Servers seit dem Deploy fehlen nach diesem Rollback (so gewollt)."
      stop_server
    else bad "Alter Server startet auch mit dem Snapshot nicht" snapshot; fi
  else
    bad "Alter Server startet auf migrierter Datenbank" rollback
  fi
else
  ok "Alter Server startet"
  check rollback "Health" curl -fsS "$BASE/health"
  call GET "/notes/${SEED_IDS[1]}" && jq_eq .title "Seed 2" && ok "Alte Notiz lesbar" || bad "Alte Notiz lesbar (HTTP $CODE)" rollback
  call GET "/notes/${NEW_IDS[2]}" && jq_eq .title "Neu 3" && ok "Vom neuen Server angelegte Notiz lesbar" || bad "Neue Notiz lesbar (HTTP $CODE)" rollback
  call GET "/notes/${SEED_IDS[0]}" && [[ "$(jq -r .path <<<"$BODY")" == Probe-Verschoben/Seed\ 1* ]] && ok "Verschobene Notiz am neuen Ort" \
    || bad "Verschobene Notiz am neuen Ort (HTTP $CODE, Pfad $(jq -r .path <<<"$BODY" 2>/dev/null))" rollback
  call GET "/notes?limit=100" && [[ "$(jq 'length' <<<"$BODY" 2>/dev/null)" -ge 6 ]] && ok "Liste zeigt alle 6 Notizen" || bad "Liste zeigt alle 6 Notizen (HTTP $CODE)" rollback
  call GET "/search?q=$UNIQ-neu" && [[ "$(jq 'length' <<<"$BODY" 2>/dev/null)" != "0" ]] && ok "Suche findet Neues" || bad "Suche findet Neues (HTTP $CODE)" rollback
  call GET "/search?q=$UNIQ-alt" && [[ "$(jq 'length' <<<"$BODY" 2>/dev/null)" != "0" ]] && ok "Suche findet Altes" || bad "Suche findet Altes (HTTP $CODE)" rollback
  call GET "/knowledge?limit=100" && [[ "$(jq 'length' <<<"$BODY" 2>/dev/null)" -ge 2 ]] && ok "Wissen lesbar (2 Einträge)" || bad "Wissen lesbar (HTTP $CODE)" rollback
  call_ok GET /graph && ok "Graph-Abfrage" || bad "Graph-Abfrage (HTTP $CODE)" rollback

  if call POST /notes "{\"title\":\"Nach Rollback\",\"path\":\"Probe-Neu/\",\"body_md\":\"Geschrieben vom alten Server $UNIQ-rb\"}"; then
    RB_ID="$(jq -r .id <<<"$BODY")"; ok "Schreiben: Notiz anlegen"
    call GET "/notes/$RB_ID"; VER="$(jq -r .version <<<"$BODY")"
    call_ok PATCH "/notes/$RB_ID" "{\"version\":$VER,\"body_md\":\"Geändert $UNIQ-rb\"}" && ok "Schreiben: ändern" || bad "Schreiben: ändern (HTTP $CODE)" rollback
    call_ok POST /notes/move "{\"ids\":[\"$RB_ID\"],\"folder\":\"Probe-Alt/\"}" && ok "Schreiben: verschieben" || bad "Schreiben: verschieben (HTTP $CODE)" rollback
    call GET "/notes/$RB_ID"; VER="$(jq -r .version <<<"$BODY")"
    call_ok DELETE "/notes/$RB_ID?version=$VER" && ok "Schreiben: löschen" || bad "Schreiben: löschen (HTTP $CODE)" rollback
  else bad "Schreiben: Notiz anlegen (HTTP $CODE)" rollback; fi
  call_ok POST /knowledge "{\"content\":\"Nach Rollback $UNIQ-rb\",\"kind\":\"fact\"}" && ok "Schreiben: Wissen" || bad "Schreiben: Wissen (HTTP $CODE)" rollback
  stop_server
fi

# ---------- 4. Datenbank ----------
echo "== 4. Datenbank"
INTEG="$(python3 -I - "$DB" <<'PY'
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
print(c.execute("pragma integrity_check").fetchone()[0])
PY
)"
[[ "$INTEG" == "ok" ]] && ok "integrity_check ok" || bad "integrity_check: $INTEG" db
grep -qi "panic\|migration.*fail" "$W"/server-*.log && bad "Panic oder Migrationsfehler im Log" log || ok "Keine Panics im Log"

echo
if [[ ${#FAILS[@]} -eq 0 ]]; then
  echo "BESTANDEN: ja (alt $("$OLD" --version | cut -d' ' -f2) ← neu $("$NEW" --version | cut -d' ' -f2))"
  exit 0
fi
echo "BESTANDEN: nein, ${#FAILS[@]} Prüfung(en) gescheitert:"
printf '  - %s\n' "${FAILS[@]}"
KEEP=1
exit 1
