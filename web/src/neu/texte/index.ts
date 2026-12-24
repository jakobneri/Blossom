// Eine Datei je Bereich, damit Pakete sich nicht in die Quere kommen. Schlüssel beginnen mit dem Dateinamen.
import bearbeiten from './bearbeiten.ts'
import code from './code.ts'
import einladung from './einladung.ts'
import einstellungen from './einstellungen.ts'
import kern from './kern.ts'
import teams from './teams.ts'
import threads from './threads.ts'
import verbunden from './verbunden.ts'

export type Locale = 'de' | 'en'

const de = { ...kern.de, ...einstellungen.de, ...code.de, ...teams.de, ...threads.de, ...bearbeiten.de, ...einladung.de, ...verbunden.de }
export type TextKey = keyof typeof de
const en: Record<TextKey, string> = { ...kern.en, ...einstellungen.en, ...code.en, ...teams.en, ...threads.en, ...bearbeiten.en, ...einladung.en, ...verbunden.en }

export const TEXTS: Record<Locale, Record<TextKey, string>> = { de, en }

/** Dieselbe Sprachwahl wie in der alten Oberfläche. */
export function currentLocale(): Locale {
  try {
    return localStorage.getItem('blossom_locale') === 'en' ? 'en' : 'de'
  } catch {
    return 'de'
  }
}

export function text(key: TextKey, vars: Record<string, string | number> = {}, locale = currentLocale()): string {
  return TEXTS[locale][key].replace(/\{(\w+)\}/g, (all, name: string) => String(vars[name] ?? all))
}
