// Suche nach Reglern: Beschriftung, Gruppe, Schlüssel und Suchwörter; alle Wörter der Eingabe müssen vorkommen.
import { text, type TextKey } from '../texte/index.ts'

export interface Searchable {
  id: string
  group: TextKey
  label: TextKey
  words: string[]
}

export function findItems<T extends Searchable>(query: string, items: T[]): T[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return []
  return items.filter((item) => {
    const hay = `${text(item.label)} ${text(item.group)} ${item.id} ${item.words.join(' ')}`.toLowerCase()
    return words.every((w) => hay.includes(w))
  })
}
