// Welche Oberfläche gilt: die neue (Standard) oder die alte. Je Nutzer, gespeichert als `ui.neu_enabled`.
import { useEffect, useState } from 'react'
import { text } from '../texte/index.ts'
import { type SettingsApi } from './daten.ts'

export default function Oberflaeche({ c }: { c: SettingsApi }) {
  const [leaving, setLeaving] = useState(false)
  const saved = c.data?.ui.neu_enabled
  // Erst wechseln, wenn der Server den Wert bestätigt hat; sonst gäbe es /neu danach schon nicht mehr.
  useEffect(() => {
    if (leaving && saved === false) location.assign('/f/')
  }, [leaving, saved])

  const choose = (neu: boolean) => {
    if (neu === c.ui.neu_enabled) return
    c.set('ui.neu_enabled', neu)
    if (!neu) setLeaving(true)
  }
  return (
    <div className="row" data-key="neu_enabled">
      <div className="row-head"><span className="label" id="l-neu_enabled">{text('einstellungen.ui.label')}</span></div>
      <div className="choice" role="radiogroup" aria-labelledby="l-neu_enabled">
        {([true, false] as const).map((neu) => (
          <button key={String(neu)} type="button" role="radio" aria-checked={c.ui.neu_enabled === neu} disabled={leaving} onClick={() => choose(neu)}>
            {text(neu ? 'einstellungen.ui.new' : 'einstellungen.ui.old')}
          </button>
        ))}
      </div>
      <p className="hint">{text('einstellungen.ui.hint')}</p>
    </div>
  )
}
