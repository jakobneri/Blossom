// Seiten der neuen Oberfläche: eine Zeile je Paket (docs/neu/besitz.md).
import { lazy, type ComponentType } from 'react'
import type { TextKey } from './texte/index.ts'

export interface Page {
  /** Pfad unterhalb von `/neu`; gilt auch für alles darunter. '' ist die Startseite. */
  path: string
  title: TextKey
  /** Immer `lazy`, damit jede Seite erst beim Öffnen lädt. */
  component: ComponentType
}

export const PAGES: Page[] = [
  { path: '', title: 'kern.fields', component: lazy(() => import('./felder/Start.tsx')) },
  { path: 'code', title: 'code.title', component: lazy(() => import('./code/Seite.tsx')) },
  { path: 'teams', title: 'teams.title', component: lazy(() => import('./teams/Seite.tsx')) },
  { path: 'threads', title: 'threads.title', component: lazy(() => import('./threads/Seite.tsx')) },
  { path: 'papierkorb', title: 'papierkorb.title', component: lazy(() => import('./bearbeiten/Papierkorb.tsx')) },
  { path: 'einstellungen', title: 'einstellungen.title', component: lazy(() => import('./einstellungen/Einstellungen.tsx')) },
]

export function findPage(path: string, pages = PAGES): Page | null {
  const hits = pages.filter((p) => (p.path === '' ? path === '' : path === p.path || path.startsWith(`${p.path}/`)))
  return hits.sort((a, b) => b.path.length - a.path.length)[0] ?? null
}
