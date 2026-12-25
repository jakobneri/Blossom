// Threads im Team: Liste, Thread, Anfragen an meine Agenten und wer sie rufen darf (ADR 0031).
import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { errorText } from '../kern/api.ts'
import { useBereich } from '../kern/bereich.ts'
import { navigate, usePath } from '../kern/router.ts'
import { text } from '../texte/index.ts'
import { threadQuelle as q } from './quelle.ts'
import type { Anfrage, Nachricht, RufbarerAgent, Ruf, ThreadDetail, ThreadKurz, Weckwahl } from './typen.ts'
import './threads.css'

/** Thread-ID aus `threads/<id>`, sonst `null` (Liste). */
const idAus = (pfad: string) => pfad.split('/')[1] ?? null

export default function ThreadsRoute() {
  const id = idAus(usePath())
  const { id: team, nurLesen, name } = useBereich()
  return (
    <main className="neu-threads">
      <p className="th-krume">{team ? (name ?? '') : text('teams.personal')}</p>
      {id && team ? <Ansicht key={id} id={id} nurLesen={nurLesen} /> : <Liste team={team} nurLesen={nurLesen} />}
    </main>
  )
}

function useFehler() {
  const [fehler, setFehler] = useState<string | null>(null)
  const melden = useCallback((aktion: string, e: unknown) => setFehler(errorText(aktion, e)), [])
  return { fehler, melden, loeschen: () => setFehler(null) }
}

function Liste({ team, nurLesen }: { team: string | null; nurLesen: boolean }) {
  const [threads, setThreads] = useState<ThreadKurz[] | null>(null)
  const [anfragen, setAnfragen] = useState<Anfrage[]>([])
  const [wecken, setWecken] = useState<Weckwahl[]>([])
  const [offen, setOffen] = useState(false)
  const { fehler, melden } = useFehler()

  const laden = useCallback(async () => {
    try {
      const [a, w, t] = await Promise.all([q.anfragen(), q.weckwahl(), team ? q.liste() : Promise.resolve(null)])
      setAnfragen(a)
      setWecken(w)
      setThreads(t)
    } catch (e) {
      melden(text('threads.title'), e)
    }
  }, [team, melden])
  useEffect(() => void laden(), [laden])

  const entscheiden = async (a: Anfrage, ja: boolean) => {
    try {
      await q.entscheiden(a.id, ja)
      await laden()
    } catch (e) {
      melden(text('threads.title'), e)
    }
  }
  const setzen = async (w: Weckwahl, wahl: Weckwahl['wake_by']) => {
    try {
      await q.weckenSetzen(w.client_id, wahl)
      setWecken((l) => l.map((x) => (x.client_id === w.client_id ? { ...x, wake_by: wahl } : x)))
    } catch (e) {
      melden(text('threads.wakeTitle'), e)
    }
  }

  return (
    <>
      <button type="button" className="th-knopf th-zurueck" onClick={() => navigate('')}>← {text('kern.fields')}</button>
      <h1 className="th-titel">{text('threads.title')}</h1>
      {fehler && <p role="alert" className="th-fehler">{fehler}</p>}
      {anfragen.map((a) => (
        <section key={a.id} className="th-karte" aria-label={text('threads.requestTitle', { who: a.requested_by, agent: a.agent })}>
          <h2>{text('threads.requestTitle', { who: a.requested_by, agent: a.agent })}</h2>
          <p>{text('threads.requestIn', { title: a.thread_title, team: a.workspace })}</p>
          {a.excerpt && <blockquote>{a.excerpt}</blockquote>}
          <p className="th-recht">{text('threads.requestRights', { agent: a.agent })}</p>
          <div className="th-knoepfe">
            <button type="button" className="th-knopf th-ja" onClick={() => void entscheiden(a, true)}>{text('threads.allow')}</button>
            <button type="button" className="th-knopf" onClick={() => void entscheiden(a, false)}>{text('threads.notNow')}</button>
          </div>
        </section>
      ))}

      {!team && <p className="th-hinweis">{text('threads.personal')}</p>}
      {team && (
        <>
          {!nurLesen && !offen && (
            <button type="button" className="th-knopf th-ja" onClick={() => setOffen(true)}>{text('threads.new')}</button>
          )}
          {nurLesen && <p className="th-hinweis">{text('threads.guest')}</p>}
          {offen && <Neu onFertig={(id) => (id ? navigate(`threads/${id}`) : setOffen(false))} />}
          {threads && threads.length === 0 && !offen && <p className="th-hinweis">{text('threads.none')}</p>}
          <ul className="th-liste">
            {(threads ?? []).map((t) => (
              <li key={t.id}>
                <button type="button" className="th-zeile" onClick={() => navigate(`threads/${t.id}`)}>
                  <strong>{t.title}</strong>
                  <span>
                    {t.messages === 1 ? text('threads.messages1') : text('threads.messages', { n: t.messages })}
                    {' · '}
                    {t.created_by}
                  </span>
                  {t.unread > 0 && <em className="th-chip th-neu">{text('threads.unread', { n: t.unread })}</em>}
                  {t.status === 'done' && <em className="th-chip">{text('threads.done')}</em>}
                </button>
              </li>
            ))}
          </ul>
        </>
      )}

      <section className="th-wecken" aria-label={text('threads.wakeTitle')}>
        <h2>{text('threads.wakeTitle')}</h2>
        <p>{text('threads.wakeHint')} {text('threads.hookHint')}</p>
        {wecken.length === 0 && <p className="th-hinweis">{text('threads.wakeNone')}</p>}
        {wecken.map((w) => (
          <div key={w.client_id} className="th-wahl" role="group" aria-label={w.name}>
            <strong>{w.name}</strong>
            {(['owner', 'members', 'off'] as const).map((k) => (
              <button key={k} type="button" className="th-knopf" aria-pressed={w.wake_by === k} onClick={() => void setzen(w, k)}>
                {text(`threads.wake.${k}`)}
              </button>
            ))}
            <Hook w={w} onGeaendert={(url) => setWecken((l) => l.map((x) => (x.client_id === w.client_id ? { ...x, hook_url: url } : x)))} melden={melden} />
          </div>
        ))}
      </section>
    </>
  )
}

function Hook({ w, onGeaendert, melden }: { w: Weckwahl; onGeaendert: (url: string | null) => void; melden: (aktion: string, e: unknown) => void }) {
  const [url, setUrl] = useState(w.hook_url ?? '')
  const [secret, setSecret] = useState<string | null>(null)
  const speichern = async (e: FormEvent) => {
    e.preventDefault()
    try {
      const r = await q.hookSetzen(w.client_id, url.trim())
      setSecret(r.secret)
      onGeaendert(r.url)
    } catch (err) {
      melden(text('threads.hook'), err)
    }
  }
  const entfernen = async () => {
    try {
      await q.hookLoeschen(w.client_id)
      setUrl('')
      setSecret(null)
      onGeaendert(null)
    } catch (err) {
      melden(text('threads.hook'), err)
    }
  }
  return (
    <form className="th-hook" onSubmit={(e) => void speichern(e)}>
      <label>
        {text('threads.hook')}
        <input type="url" value={url} placeholder={text('threads.hookUrl')} onChange={(e) => setUrl(e.target.value)} />
      </label>
      <div className="th-knoepfe">
        <button type="submit" className="th-knopf th-ja" disabled={!url.trim()}>{text('threads.hookSave')}</button>
        {w.hook_url && <button type="button" className="th-knopf" onClick={() => void entfernen()}>{text('threads.hookRemove')}</button>}
      </div>
      {!w.hook_url && <small>{text('threads.hookOff')}</small>}
      {secret && (
        <p className="th-geheim">
          {text('threads.hookSecret')} <code>{secret}</code>
        </p>
      )}
    </form>
  )
}

function Neu({ onFertig }: { onFertig: (id: string | null) => void }) {
  const [titel, setTitel] = useState('')
  const [nachricht, setNachricht] = useState('')
  const [rufe, setRufe] = useState<string[]>([])
  const [agenten, setAgenten] = useState<RufbarerAgent[]>([])
  const [laeuft, setLaeuft] = useState(false)
  const { fehler, melden } = useFehler()
  useEffect(() => void q.agenten().then(setAgenten, () => setAgenten([])), [])

  const senden = async (e: FormEvent) => {
    e.preventDefault()
    setLaeuft(true)
    try {
      const d = await q.anlegen(titel.trim(), nachricht.trim(), nachricht.trim() ? rufe : [])
      onFertig(d.thread.id)
    } catch (err) {
      melden(text('threads.save'), err)
      setLaeuft(false)
    }
  }
  return (
    <form className="th-form" onSubmit={(e) => void senden(e)}>
      <label>
        {text('threads.titleField')}
        <input value={titel} maxLength={160} required onChange={(e) => setTitel(e.target.value)} />
      </label>
      <label>
        {text('threads.messageField')}
        <textarea value={nachricht} rows={4} onChange={(e) => setNachricht(e.target.value)} />
      </label>
      <AgentenWahl agenten={agenten} gewaehlt={rufe} onChange={setRufe} />
      {fehler && <p role="alert" className="th-fehler">{fehler}</p>}
      <div className="th-knoepfe">
        <button type="submit" className="th-knopf th-ja" disabled={laeuft || !titel.trim() || (rufe.length > 0 && !nachricht.trim())}>
          {text('threads.save')}
        </button>
        <button type="button" className="th-knopf" onClick={() => onFertig(null)}>{text('threads.cancel')}</button>
      </div>
    </form>
  )
}

/** Mehrere Agenten verschiedener Besitzer lassen sich zugleich rufen. */
function AgentenWahl({ agenten, gewaehlt, onChange }: { agenten: RufbarerAgent[]; gewaehlt: string[]; onChange: (l: string[]) => void }) {
  if (agenten.length === 0) return <p className="th-hinweis">{text('threads.callNone')}</p>
  return (
    <fieldset className="th-agenten">
      <legend>{text('threads.call')}</legend>
      {agenten.map((a) => {
        const an = gewaehlt.includes(a.client_id)
        return (
          <button
            key={a.client_id}
            type="button"
            className="th-knopf"
            aria-pressed={an}
            onClick={() => onChange(an ? gewaehlt.filter((x) => x !== a.client_id) : [...gewaehlt, a.client_id])}
          >
            <strong>{a.name}</strong>
            <small>
              {a.mine ? text('threads.callOwn') : text('threads.agentOf', { owner: a.owner })}
              {a.needs_approval ? ` · ${text('threads.callApproval', { owner: a.owner })}` : ''}
            </small>
          </button>
        )
      })}
    </fieldset>
  )
}

function Ansicht({ id, nurLesen }: { id: string; nurLesen: boolean }) {
  const [d, setD] = useState<ThreadDetail | null>(null)
  const [agenten, setAgenten] = useState<RufbarerAgent[]>([])
  const [body, setBody] = useState('')
  const [rufe, setRufe] = useState<string[]>([])
  const [laeuft, setLaeuft] = useState(false)
  const { fehler, melden, loeschen } = useFehler()

  const laden = useCallback(async () => {
    try {
      setD(await q.thread(id))
    } catch (e) {
      melden(text('threads.title'), e)
    }
  }, [id, melden])
  useEffect(() => void laden(), [laden])
  useEffect(() => void q.agenten().then(setAgenten, () => setAgenten([])), [])
  // Neue Antworten holen, solange der Thread offen und sichtbar ist (nur im Browser, ohne Server-Polling).
  useEffect(() => {
    const t = setInterval(() => document.visibilityState === 'visible' && void laden(), 20_000)
    const f = () => document.visibilityState === 'visible' && void laden()
    document.addEventListener('visibilitychange', f)
    return () => {
      clearInterval(t)
      document.removeEventListener('visibilitychange', f)
    }
  }, [laden])

  const senden = async (e: FormEvent) => {
    e.preventDefault()
    if (!body.trim()) return
    setLaeuft(true)
    loeschen()
    try {
      await q.schreiben(id, body.trim(), rufe)
      setBody('')
      setRufe([])
      await laden()
    } catch (err) {
      melden(text('threads.send'), err)
    }
    setLaeuft(false)
  }
  const umschalten = async () => {
    if (!d) return
    try {
      await q.status(id, d.thread.status === 'open' ? 'done' : 'open')
      await laden()
    } catch (err) {
      melden(text('threads.markDone'), err)
    }
  }

  if (!d) return fehler ? <p role="alert" className="th-fehler">{fehler}</p> : <p>{text('teams.loading')}</p>
  const fertig = d.thread.status === 'done'
  return (
    <>
      <button type="button" className="th-knopf th-zurueck" onClick={() => navigate('threads')}>← {text('threads.back')}</button>
      <h1 className="th-titel th-klein">{d.thread.title}</h1>
      {fertig && <p className="th-hinweis">{text('threads.statusDone')}</p>}
      <ol className="th-nachrichten">
        {d.messages.map((m) => (
          <Zeile key={m.id} m={m} titel={d.thread.title} nurLesen={nurLesen} />
        ))}
      </ol>
      <ul className="th-rufe">
        {d.calls
          .filter((c) => c.status !== 'done')
          .map((c) => (
            <li key={c.id}>{rufText(c)}</li>
          ))}
      </ul>
      {fehler && <p role="alert" className="th-fehler">{fehler}</p>}
      {nurLesen ? (
        <p className="th-hinweis">{text('threads.guest')}</p>
      ) : (
        <form className="th-schreiben" onSubmit={(e) => void senden(e)}>
          {!fertig && (
            <>
              <textarea value={body} rows={3} placeholder={text('threads.messageHint')} aria-label={text('threads.messageHint')} onChange={(e) => setBody(e.target.value)} />
              <AgentenWahl agenten={agenten} gewaehlt={rufe} onChange={setRufe} />
            </>
          )}
          <div className="th-knoepfe">
            {!fertig && (
              <button type="submit" className="th-knopf th-ja" disabled={laeuft || !body.trim()}>
                {text('threads.send')}
              </button>
            )}
            <button type="button" className="th-knopf" onClick={() => void umschalten()}>
              {fertig ? text('threads.reopen') : text('threads.markDone')}
            </button>
          </div>
        </form>
      )}
    </>
  )
}

function rufText(c: Ruf): string {
  const v = { agent: c.agent, owner: c.owner }
  const wake = c.wake === 'sent' ? ` · ${text('threads.wakeSent')}` : c.wake === 'failed' ? ` · ${text('threads.wakeFailed')}` : ''
  if (c.status === 'pending') return text('threads.callsPending', v)
  if (c.status === 'approved') return text('threads.callsApproved', v) + wake
  if (c.status === 'denied') return text('threads.callsDenied', v)
  return text('threads.callsDone', v)
}

function Zeile({ m, titel, nurLesen }: { m: Nachricht; titel: string; nurLesen: boolean }) {
  const [gespeichert, setGespeichert] = useState(false)
  const [laeuft, setLaeuft] = useState(false)
  const { fehler, melden, loeschen } = useFehler()
  const speichern = async () => {
    setLaeuft(true)
    loeschen()
    try {
      await q.alsEintrag(titel.slice(0, 120), m.body_md.trim())
      setGespeichert(true)
    } catch (e) {
      melden(text('threads.saveEntry'), e)
    } finally {
      setLaeuft(false)
    }
  }
  const agent = m.author.kind === 'agent'
  const zeit = new Date(m.created_at).toLocaleString('de-DE', { hour: '2-digit', minute: '2-digit', day: '2-digit', month: '2-digit' })
  return (
    <li className={agent ? 'th-msg th-agent' : 'th-msg'}>
      <span className="th-von">
        {m.author.name}
        {agent && m.author.owner ? <i> {text('threads.agentOf', { owner: m.author.owner })}</i> : null}
        {m.author.mine && !agent ? ` (${text('threads.mine')})` : ''} · {zeit}
      </span>
      <div className="th-text">{m.body_md}</div>
      {agent && <small>{text('threads.agentNote')}</small>}
      {!nurLesen && !gespeichert && (
        <button type="button" className="th-knopf" disabled={laeuft} onClick={() => void speichern()}>{text('threads.saveEntry')}</button>
      )}
      {gespeichert && <small>{text('threads.savedEntry')}</small>}
      {fehler && <small role="alert" className="th-fehler">{fehler}</small>}
    </li>
  )
}
