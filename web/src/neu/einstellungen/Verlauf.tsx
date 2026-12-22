// Verlauf der Einstellungen: wer was geändert hat, Änderungen von Agenten weiß markiert, mit „Zurücknehmen“.
import { useCallback, useEffect, useState } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'
import { isMissing } from './fehlt.ts'
import { describe } from './format.ts'
import { history, undo } from './netz.ts'
import type { SettingsChange } from './s1b-typen.ts'

export default function Verlauf({ c, limit }: { c: SettingsApi; limit?: number }) {
  const [list, setList] = useState<SettingsChange[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [problem, setProblem] = useState<string | null>(null)

  const load = useCallback(async () => {
    try {
      setList(await history())
    } catch (e) {
      setError(e)
    }
  }, [])
  useEffect(() => {
    void load()
  }, [load, c.data?.version])

  const back = async (change: SettingsChange) => {
    setProblem(null)
    try {
      await undo(change.version)
      await c.reload()
      await load()
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        const keys = (e.body as { conflicting_keys?: string[] }).conflicting_keys
        setProblem(keys?.length ? text('einstellungen.history.conflict', { keys: keys.join(', ') }) : text('einstellungen.history.done'))
        await load()
      } else setProblem(errorText(text('einstellungen.history.undoing'), e))
    }
  }

  if (isMissing(error)) return <p className="quiet">{text('einstellungen.history.missing')}</p>
  if (error) return <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p>
  if (!list) return <p className="hint">{text('kern.loading')}</p>
  const shown = limit ? list.filter((x) => !x.undone_by && !x.undo_of).slice(0, limit) : list
  if (!shown.length) return <p className="quiet">{text('einstellungen.history.none')}</p>
  return (
    <div className="history">
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      <ul>
        {shown.map((x) => {
          const agent = x.author.kind === 'agent'
          const who = agent ? (x.author.name ?? text('einstellungen.history.agent')) : text('einstellungen.history.you')
          return (
            <li key={x.version}>
              <span className="quiet">{new Date(x.at).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' })}</span>{' '}
              {agent ? <mark className="fresh">{who}</mark> : <b>{who}</b>}{' '}
              <span>{x.undo_of ? text('einstellungen.history.undo_of', { version: x.undo_of }) : describe(x)}</span>{' '}
              {x.undone_by ? (
                <span className="quiet">{text('einstellungen.history.undone')}</span>
              ) : x.truncated ? (
                <span className="quiet">{text('einstellungen.history.truncated')}</span>
              ) : !x.undo_of ? (
                <button type="button" className="link" onClick={() => back(x)}>{text('einstellungen.history.undo')}</button>
              ) : null}
            </li>
          )
        })}
      </ul>
    </div>
  )
}
