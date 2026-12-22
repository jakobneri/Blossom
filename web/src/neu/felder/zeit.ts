import { useEffect, useState } from 'react'

/** Wert, der erst nach `ms` Ruhe nachzieht; kein Dauer-Timer. */
export function useDebounced<T>(value: T, ms: number): T {
  const [shown, setShown] = useState(value)
  useEffect(() => {
    const id = setTimeout(() => setShown(value), ms)
    return () => clearTimeout(id)
  }, [value, ms])
  return shown
}
