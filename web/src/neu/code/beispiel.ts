// Neutrale Beispieldaten für Mock-Betrieb, Entwicklung und Tests. Erfunden, kein echter Code.
import type { CodeAnsicht, Kante, Stelle } from './typen.ts'

const s = (
  key: string,
  name: string,
  kind: Stelle['kind'],
  datei: string | null,
  zeile: number | null,
  grad: number,
  doku: string | null = null,
  signatur: string | null = null,
): Stelle => ({ key, name, kind, datei, zeile, grad, signatur, doku })

const k = (von: string, nach: string, bezug: Kante['bezug'], confidence: Kante['confidence'] = 'EXTRACTED'): Kante => ({
  von,
  nach,
  bezug,
  confidence,
})

export const beispielAnsicht: CodeAnsicht = {
  graphId: 'beispiel',
  name: 'Beispielprojekt',
  commit: 'abc1234',
  stellen: [
    s('f:lager', 'lager.rs', 'file', 'crates/lager/src/lager.rs', null, 5),
    s('f:dienst', 'dienst.rs', 'file', 'crates/dienst/src/dienst.rs', null, 4),
    s('f:server', 'server.rs', 'file', 'crates/server/src/server.rs', null, 3),
    s('f:test', 'dienst_test.rs', 'file', 'crates/dienst/tests/dienst_test.rs', null, 1),
    s('Lager', 'Lager', 'struct', 'crates/lager/src/lager.rs', 12, 6, 'Hält alle Einträge und stellt sie bereit.', 'pub struct Lager'),
    s('Lager::lesen', 'Lager::lesen', 'method', 'crates/lager/src/lager.rs', 30, 4, 'Liest einen Eintrag nach ID.', 'pub fn lesen(&self, id: Id) -> Option<Eintrag>'),
    s('Lager::schreiben', 'Lager::schreiben', 'method', 'crates/lager/src/lager.rs', 48, 3, 'Schreibt einen Eintrag und erhöht die Version.'),
    s('Dienst', 'Dienst', 'struct', 'crates/dienst/src/dienst.rs', 9, 5),
    s('suchen', 'suchen', 'function', 'crates/dienst/src/dienst.rs', 40, 3, 'Sucht nach Wörtern und nach Bedeutung.', 'pub fn suchen(q: &str) -> Vec<Treffer>'),
    s('speichern', 'speichern', 'function', 'crates/dienst/src/dienst.rs', 77, 2, 'Speichert einen neuen Eintrag.'),
    s('antwort', 'antwort', 'function', 'crates/server/src/server.rs', 21, 2),
    s('test_suchen', 'test_suchen', 'function', 'crates/dienst/tests/dienst_test.rs', 5, 1),
    s('serde', 'serde::Serialize', 'other', null, null, 2),
  ],
  kanten: [
    k('f:lager', 'Lager', 'enthaelt'),
    k('Lager', 'Lager::lesen', 'enthaelt'),
    k('Lager', 'Lager::schreiben', 'enthaelt'),
    k('f:dienst', 'Dienst', 'enthaelt'),
    k('f:dienst', 'suchen', 'enthaelt'),
    k('f:dienst', 'speichern', 'enthaelt'),
    k('f:server', 'antwort', 'enthaelt'),
    k('f:test', 'test_suchen', 'enthaelt'),
    k('suchen', 'Lager::lesen', 'ruft'),
    k('speichern', 'Lager::schreiben', 'ruft'),
    k('antwort', 'suchen', 'ruft'),
    k('antwort', 'speichern', 'ruft', 'INFERRED'),
    k('test_suchen', 'suchen', 'ruft'),
    k('Dienst', 'Lager', 'nutzt'),
    k('f:dienst', 'f:lager', 'importiert'),
    k('f:server', 'f:dienst', 'importiert'),
    k('f:lager', 'serde', 'importiert'),
  ],
}
