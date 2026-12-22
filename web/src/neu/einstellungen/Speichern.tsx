// Bereich „Speichern“: feste Regeln („Alles mit Reifen immer hierher“) ansehen und streichen.
import { useCallback, useEffect, useState } from 'react'
import type { Page, Rule } from '../api-typen.ts'
import { errorText, request } from '../kern/api.ts'
import { fieldTones } from '../kern/farben.ts'
import { text } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'
import { isMissing } from './fehlt.ts'

const mocked = () => import.meta.env.DEV && sessionStorage.getItem('neu_mock') === '1'

export default function Speichern({ c }: { c: SettingsApi }) {
  const [rules, setRules] = useState<Rule[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [failed, setFailed] = useState<unknown>(null)

  const load = useCallback(async () => {
    try {
      if (mocked()) {
        setRules([{ id: 'mock-1', words: ['Zelt', 'Schlafsack'], field: c.ui.fields[0]?.id ?? '', topic: { id: 't', name: 'Beispiel' }, created_at: 0, version: 1 }])
        return
      }
      setRules((await request<Page<Rule>>('GET', '/rules')).items)
    } catch (e) {
      setError(e)
    }
  }, [c.ui.fields])
  useEffect(() => {
    void load()
  }, [load])

  const remove = async (rule: Rule) => {
    setFailed(null)
    try {
      if (!mocked()) await request('DELETE', `/rules/${rule.id}`, undefined)
      setRules((list) => list?.filter((r) => r.id !== rule.id) ?? null)
    } catch (e) {
      setFailed(e)
    }
  }

  if (isMissing(error)) return <p className="quiet">{text('einstellungen.rules.missing')}</p>
  if (error) return <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p>
  if (!rules) return <p className="hint">{text('kern.loading')}</p>
  return (
    <div className="rules">
      <p className="hint">{text('einstellungen.rules.intro')}</p>
      {rules.length === 0 && <p className="quiet">{text('einstellungen.rules.none')}</p>}
      <ul>
        {rules.map((r) => {
          const field = c.ui.fields.find((f) => f.id === r.field)
          const tones = field && fieldTones(field, c.ui.colors.calm)
          return (
            <li key={r.id}>
              <span>{text('einstellungen.rules.line', { words: r.words.join(', ') })} </span>
              <mark style={tones ? { background: tones.day, color: tones.text_day } : undefined}>
                {r.topic?.name ?? field?.name ?? r.field}
              </mark>{' '}
              <button type="button" className="link" onClick={() => remove(r)}>{text('einstellungen.rules.remove')}</button>
            </li>
          )
        })}
      </ul>
      {failed !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.rules.removing'), failed)}</p>}
    </div>
  )
}
