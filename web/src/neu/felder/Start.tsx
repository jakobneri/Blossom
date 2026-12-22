import { useEffect, useState, type CSSProperties } from 'react'
import type { FieldsResponse } from '../api-typen.ts'
import { errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { text } from '../texte/index.ts'
import './start.css'

/** Platzhalter bis W1: Felder als Streifen, zeigt Farben, Schriften und Gewichte. */
export default function Start() {
  const { api, evening, dark } = useNeu()
  const [data, setData] = useState<FieldsResponse | null>(null)
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    let active = true
    api.fields().then(
      (d) => active && setData(d),
      (e: unknown) => active && setError(e),
    )
    return () => {
      active = false
    }
  }, [api])

  if (error) return <p className="message" role="alert">{errorText(text('kern.load'), error)}</p>
  if (!data) return <p className="message">{text('kern.loading')}</p>
  return (
    <main className="stripes" aria-label={text('kern.fields')}>
      {data.fields.map((f) => {
        const style: CSSProperties = {
          flexGrow: (evening ? f.weight_evening : f.weight_day) * f.usage,
          background: dark ? f.tones.evening : f.tones.day,
          color: dark ? f.tones.text_evening : f.tones.text_day,
        }
        return (
          <section key={f.id} style={style}>
            <h2>{f.name}</h2>
            <p>
              {f.new_entries > 0 && <mark>{text('kern.new_count', { count: f.new_entries })}</mark>}{' '}
              {f.topics.map((t) => t.name).join(', ')}
            </p>
          </section>
        )
      })}
      {data.unassigned.entries > 0 && (
        <p className="unassigned">{text('kern.unassigned', { count: data.unassigned.entries })}</p>
      )}
    </main>
  )
}
