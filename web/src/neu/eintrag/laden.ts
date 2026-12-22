import { useEffect, useState } from 'react'

/** Lädt, wenn sich `key` ändert; ändert sich nur `stamp`, bleibt der alte Stand bis zur Antwort stehen. */
export function useLoad<T>(load: () => Promise<T>, key: string, stamp: string | number = 0): { data: T | null; error: unknown } {
  const [state, setState] = useState<{ key: string; data: T | null; error: unknown }>({ key: '', data: null, error: null })
  useEffect(() => {
    let active = true
    load().then(
      (data) => active && setState({ key, data, error: null }),
      (error: unknown) => active && setState({ key, data: null, error }),
    )
    return () => {
      active = false
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, stamp])
  return state.key === key ? state : { data: null, error: null }
}
