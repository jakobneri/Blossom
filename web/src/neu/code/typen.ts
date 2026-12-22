import type { CodeConfidence, CodeSymbolKind } from '../../api.ts'

export type { CodeConfidence, CodeSymbolKind }

/** Eine Stelle im Code, so wie die Oberfläche sie zeigt. */
export interface Stelle {
  key: string
  name: string
  kind: CodeSymbolKind
  /** `null` = nicht im Repo (Bibliothek, Aufruf von außen). */
  datei: string | null
  zeile: number | null
  /** Zahl der bekannten Verbindungen. */
  grad: number
  /** Signatur und erste Doku-Zeile kommen erst mit Server-Paket S1b. Bis dahin `null`. */
  signatur: string | null
  doku: string | null
}

export type Bezug = 'ruft' | 'importiert' | 'enthaelt' | 'nutzt'

export interface Kante {
  von: string
  nach: string
  bezug: Bezug
  confidence: CodeConfidence
}

/** Quelle der Daten: der Code-Graph eines Repos, auf die Teile gekürzt, die die Seite braucht. */
export interface CodeAnsicht {
  graphId: string
  name: string
  commit: string | null
  stellen: Stelle[]
  kanten: Kante[]
}

export interface Reichweite {
  /** Bekannte Aufrufer ersten Grades. */
  direkt: number
  /** Mindestens so viele Stellen hängen in zwei Schritten daran. */
  stellen: number
  dateien: number
}

export interface CodeDetail {
  stelle: Stelle
  aufrufer: Stelle[]
  verwendungen: Stelle[]
  importiertVon: Stelle[]
  ruftAuf: Stelle[]
  benutzt: Stelle[]
  importiert: Stelle[]
  kinder: Stelle[]
  /** Eltern (Klasse, Datei), wenn bekannt. */
  eltern: Stelle | null
  /** `null` bei Dateien. */
  reichweite: Reichweite | null
}
