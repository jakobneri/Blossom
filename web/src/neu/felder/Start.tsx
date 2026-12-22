import { useEffect, useState } from 'react'
import type { FieldsResponse } from '../api-typen.ts'
import { errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { text } from '../texte/index.ts'
import Felder from './Felder.tsx'

/** Startseite: die Felder um den Punkt. */
export default function Start() {
  const { api } = useNeu()
  const [data, setData] = useState<FieldsResponse | null>(null)
  const [error, setError] = useState<unknown>(null)

  const [reload, setReload] = useState(0)
  useEffect(() => {
    let active = true
    api.fields().then(
      (d) => active && setData(d),
      (e: unknown) => active && setError(e),
    )
    return () => {
      active = false
    }
  }, [api, reload])

  if (error) return <p className="message" role="alert">{errorText(text('kern.load'), error)}</p>
  if (!data) return <p className="message">{text('kern.loading')}</p>
  return (
    <>
      <Felder data={data} onChanged={() => setReload((n) => n + 1)} />
      {/* Die alte Oberfläche bleibt erreichbar (ADR 0026), bis sie entfällt. */}
      <a className="alt-link" href="/f/">
        {text('kern.oldInterface')}
      </a>
    </>
  )
}
