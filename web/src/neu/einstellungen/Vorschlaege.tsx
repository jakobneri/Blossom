// Vorschläge von Agenten, einen Eintrag zwischen Persönlich und einem Team zu übertragen. Der Nutzer entscheidet.
import { useCallback, useEffect, useState } from 'react'
import { errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { decideProposal, listProposals, type Proposal } from './team-netz.ts'

/** Persönlich heißt im Server nach der E-Mail des Nutzers; im Satz steht „Persönlich“. */
const place = (id: string, name: string, personal: string | null) => (id === personal ? text('einladung.proposals.personal') : name)

export default function Vorschlaege({ personal }: { personal: string | null }) {
  const [list, setList] = useState<Proposal[] | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const load = useCallback(async () => {
    try {
      setList(await listProposals())
    } catch (e) {
      setProblem(errorText(text('kern.load'), e))
    }
  }, [])
  useEffect(() => {
    void load()
  }, [load])

  const decide = async (id: string, accept: boolean) => {
    setBusy(true)
    setProblem(null)
    try {
      await decideProposal(id, accept)
    } catch (e) {
      setProblem(errorText(text('einladung.proposals.failed'), e))
    }
    await load()
    setBusy(false)
  }
  if (!list?.length && !problem) return null
  return (
    <section className="group vorschlaege">
      <h2>{text('einladung.proposals.title')}</h2>
      <p className="hint">{text('einladung.proposals.hint')}</p>
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      <ul className="members">
        {(list ?? []).map((p) => (
          <li key={p.id}>
            <p>
              {text('einladung.proposals.line', {
                agent: p.agent || '—',
                title: p.title,
                from: place(p.from_workspace, p.from_name, personal),
                to: place(p.to_workspace, p.to_name, personal),
                mode: text(p.mode === 'move' ? 'einladung.proposals.move' : 'einladung.proposals.copy'),
              })}
            </p>
            {p.excerpt && <p className="hint auszug">{p.excerpt}</p>}
            <div className="actions">
              <button type="button" className="link strong" disabled={busy} onClick={() => void decide(p.id, true)}>{text('einladung.proposals.accept')}</button>
              <button type="button" className="link" disabled={busy} onClick={() => void decide(p.id, false)}>{text('einladung.proposals.reject')}</button>
            </div>
          </li>
        ))}
      </ul>
    </section>
  )
}
