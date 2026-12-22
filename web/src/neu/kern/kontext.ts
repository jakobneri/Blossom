import { createContext, useContext } from 'react'
import type { UiConfig } from '../api-typen.ts'
import type { NeuApi } from './api.ts'

export interface NeuContext {
  api: NeuApi
  ui: UiConfig
  /** Abend nach `[ui.time]`: welches Gewicht gilt. */
  evening: boolean
  /** Dunkle Farben. */
  dark: boolean
}

export const Context = createContext<NeuContext | null>(null)

export function useNeu(): NeuContext {
  const value = useContext(Context)
  if (!value) throw new Error('useNeu outside of App')
  return value
}
