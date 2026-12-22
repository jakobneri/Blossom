import type { UiConfig } from '../api-typen.ts'

const minutes = (hhmm: string) => Number(hhmm.slice(0, 2)) * 60 + Number(hhmm.slice(3, 5))

/** Abend nach `[ui.time]`, Ortszeit des Geräts. Bestimmt die Gewichte der Felder. */
export function isEvening(now: Date, time: UiConfig['time']): boolean {
  const t = now.getHours() * 60 + now.getMinutes()
  const day = minutes(time.day_from)
  const evening = minutes(time.evening_from)
  const isDay = day < evening ? t >= day && t < evening : t >= day || t < evening
  return !isDay
}

/** Dunkle Farben nach `ui.time.dark`, unabhängig von den Gewichten. */
export function isDark(now: Date, time: UiConfig['time'], systemDark: boolean): boolean {
  switch (time.dark) {
    case 'always':
      return true
    case 'never':
      return false
    case 'system':
      return systemDark
    default:
      return isEvening(now, time)
  }
}
