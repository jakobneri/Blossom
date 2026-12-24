// Anmeldung mit Passkey: eigene Passkeys sehen, hinzufügen, löschen.
import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { errorText } from '../kern/api.ts'
import { currentLocale, text } from '../texte/index.ts'
import { addPasskey, listPasskeys, passkeysSupported, removePasskey, type PasskeyInfo } from './team-netz.ts'

const used = (ts: number | null) => (ts ? new Date(ts).toLocaleDateString(currentLocale(), { day: 'numeric', month: 'long' }) : text('einladung.passkey.never'))

export default function Passkeys() {
  const [list, setList] = useState<PasskeyInfo[] | null>(null)
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const load = useCallback(async () => {
    try {
      setList(await listPasskeys())
    } catch (e) {
      setProblem(errorText(text('kern.load'), e))
    }
  }, [])
  useEffect(() => {
    void load()
  }, [load])

  const add = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setProblem(null)
    try {
      await addPasskey(name)
      setName('')
      await load()
    } catch (err) {
      setProblem(errorText(text('einladung.passkey.add_failed'), err))
    }
    setBusy(false)
  }
  const remove = async (id: string) => {
    try {
      await removePasskey(id)
      await load()
    } catch (err) {
      setProblem(errorText(text('einladung.passkey.remove_failed'), err))
    }
  }

  return (
    <div className="passkeys">
      <p className="hint">{text('einladung.passkey.hint')}</p>
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      {list && list.length === 0 && <p className="quiet">{text('einladung.passkey.none')}</p>}
      <ul className="members">
        {(list ?? []).map((p) => (
          <li key={p.id}>
            {text('einladung.passkey.line', { name: p.name, used: used(p.last_used) })}{' '}
            <button type="button" className="link" onClick={() => void remove(p.id)}>{text('einladung.passkey.remove')}</button>
          </li>
        ))}
      </ul>
      {passkeysSupported() ? (
        <form className="actions" onSubmit={add}>
          <input className="field-input" placeholder={text('einladung.passkey.name')} aria-label={text('einladung.passkey.name')} value={name} onChange={(e) => setName(e.target.value)} />
          <button type="submit" className="link strong" disabled={busy}>{text(busy ? 'einladung.passkey.adding' : 'einladung.passkey.add')}</button>
        </form>
      ) : (
        <p className="quiet">{text('einladung.passkey.unsupported')}</p>
      )}
    </div>
  )
}
