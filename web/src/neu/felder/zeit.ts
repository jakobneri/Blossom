import { useEffect, useState } from 'react'
import type { SuggestResponse } from '../api-typen.ts'
import type { NeuApi } from '../kern/api.ts'
import { splitNote } from './ziele.ts'

/** Wert, der erst nach `ms` Ruhe nachzieht; kein Dauer-Timer. */
export function useDebounced<T>(value: T, ms: number): T {
  const [shown, setShown] = useState(value)
  useEffect(() => {
    const id = setTimeout(() => setShown(value), ms)
    return () => clearTimeout(id)
  }, [value, ms])
  return shown
}

/**
 * Vorschlag für einen Text, 300 ms nach der letzten Taste. Bis die Antwort da ist, bleibt der letzte
 * stehen und `pending` gilt; `suggest` ist `null`, wenn es noch keinen gab oder der Aufruf scheitert.
 */
export function useSuggest(api: NeuApi, value: string): { suggest: SuggestResponse | null; pending: boolean } {
  const wanted = useDebounced(value.trim(), 300)
  const [state, setState] = useState<{ of: string; suggest: SuggestResponse | null }>({ of: '', suggest: null })
  useEffect(() => {
    let live = true
    const load = wanted.length > 1 ? api.suggest(splitNote(wanted)) : Promise.resolve(null)
    load.then(
      (suggest) => live && setState({ of: wanted, suggest }),
      () => live && setState({ of: wanted, suggest: null }),
    )
    return () => {
      live = false
    }
  }, [api, wanted])
  const now = value.trim()
  return { suggest: now ? state.suggest : null, pending: state.of !== now }
}
