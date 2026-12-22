// Einstellungen ohne Server, nur im Dev-Server (`?mock=1`). Prüft nichts, speichert nur im Speicher.
import { ApiError } from '../kern/api.ts'
import { mockUi } from '../kern/mock.ts'
import { DEFAULTS, setValue, valueOf, type Backend } from './daten.ts'

type Tree = { [key: string]: unknown }

export function mockBackend(): Backend {
  const wanted = Number(new URLSearchParams(location.search).get('felder') ?? 5)
  let values = structuredClone({ ui: mockUi(Math.min(12, Math.max(1, wanted || 5))), editor: DEFAULTS.editor }) as Tree
  let version = 1
  const changed = new Set<string>()

  const hints = () => {
    const count = (values.ui as { fields: unknown[] }).fields.length
    return count > 8
      ? [{ code: 'many_fields' as const, keys: ['ui.fields'], message: 'Mehr als 8 Felder: am Handy wird es eng.' }]
      : []
  }
  const raw = () => ({
    version,
    toml: [...changed].map((k) => `${k} = ${JSON.stringify(valueOf(values, k))}`).join('\n'),
    values,
    changed: [...changed],
    warnings: [],
    hints: hints(),
  })

  return {
    load: async () => raw(),
    patch: async (body) => {
      if (body.version !== undefined && body.version !== version)
        throw new ApiError(409, { error: 'conflict', message: 'Version veraltet.' })
      if (body.toml !== undefined) throw new ApiError(422, { error: 'invalid', message: 'Mock: Die Datei wird nicht geprüft.' })
      for (const [key, value] of Object.entries(body.set ?? {})) {
        values = setValue(values, key, value)
        changed.add(key)
      }
      for (const key of body.reset ?? []) {
        if (key === '*') {
          values = structuredClone(DEFAULTS) as unknown as Tree
          changed.clear()
        } else {
          values = setValue(values, key, valueOf(DEFAULTS, key))
          changed.delete(key)
        }
      }
      version += 1
      return raw()
    },
  }
}
