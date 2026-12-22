// Bereich „Als Datei“: dieselben Werte als TOML. Der Server prüft die Datei und nennt alle Probleme.
import { useEffect, useState } from 'react'
import { text } from '../texte/index.ts'
import { type SettingsApi } from './daten.ts'

export default function Datei({ c }: { c: SettingsApi }) {
  const saved = c.data?.toml ?? ''
  const [draft, setDraft] = useState(saved)
  const [problem, setProblem] = useState<string | null>(null)
  const [confirm, setConfirm] = useState(false)
  // Änderungen von außen (Regler, Agent) übernehmen, solange nichts getippt ist.
  const [edited, setEdited] = useState(false)
  useEffect(() => {
    if (!edited) setDraft(saved)
  }, [saved, edited])

  const save = async () => {
    setProblem(null)
    const failed = await c.saveToml(draft)
    if (failed === null) setEdited(false)
    else setProblem(failed || text('einstellungen.file.failed'))
  }
  return (
    <div className="file">
      <p className="hint">{text('einstellungen.file.intro')}</p>
      <textarea
        className="toml mono"
        spellCheck={false}
        aria-label={text('einstellungen.file.label')}
        value={draft}
        rows={Math.min(28, Math.max(10, draft.split('\n').length + 2))}
        onChange={(e) => {
          setDraft(e.target.value)
          setEdited(true)
        }}
      />
      {problem && <pre className="hint warn" role="alert">{problem}</pre>}
      <div className="actions">
        <button type="button" className="link strong" disabled={!edited} onClick={save}>{text('einstellungen.file.save')}</button>
        <button type="button" className="link" disabled={!edited} onClick={() => { setDraft(saved); setEdited(false); setProblem(null) }}>
          {text('einstellungen.file.discard')}
        </button>
        <button type="button" className="link" onClick={() => setConfirm(true)}>{text('einstellungen.file.reset_all')}</button>
      </div>
      {confirm && (
        <div className="confirm" role="alertdialog" aria-label={text('einstellungen.file.reset_all')}>
          <p>{text('einstellungen.file.reset_confirm')}</p>
          <div className="actions">
            <button type="button" className="link strong" onClick={() => { void c.resetAll(); setConfirm(false); setEdited(false) }}>
              {text('einstellungen.file.reset_yes')}
            </button>
            <button type="button" className="link" onClick={() => setConfirm(false)}>{text('einstellungen.cancel')}</button>
          </div>
        </div>
      )}
    </div>
  )
}
