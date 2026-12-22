// Code aus der Suche: alle Stellen zu einem Wort oder eine Stelle mit ihren Aufrufern.
import { useMemo } from 'react'
import { CodeSeite } from '../code/CodeSeite.tsx'
import { CodeTreffer } from '../code/CodeStellen.tsx'
import { errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { text } from '../texte/index.ts'
import { useLoad } from './laden.ts'
import { START, type CodeRoute, type Route } from './route.ts'
import './seiten.css'

export default function Code({ code, go }: { code: CodeRoute; go: (route: Route) => void }) {
  const { api } = useNeu()
  const source = useMemo(() => ({ ansicht: (graph?: string) => api.code(graph) }), [api])
  if (code.key !== undefined)
    return <CodeSeite quelle={source} graphId={code.graph} stelleKey={code.key} onOpen={(key) => go({ ...START, code: { graph: code.graph, key } })} />
  return <Liste query={code.query ?? ''} go={go} />
}

function Liste({ query, go }: { query: string; go: (route: Route) => void }) {
  const { api } = useNeu()
  const { data, error } = useLoad(() => api.symbols(query), query)
  return (
    <div className="neu-code-treffer">
      <h1 className="neu-code-titel">{text('suche.code')}</h1>
      {error ? (
        <p role="alert">{errorText(text('kern.load'), error)}</p>
      ) : !data ? (
        <p className="leise">{text('kern.loading')}</p>
      ) : (
        <CodeTreffer stellen={data} onOpen={(key) => go({ ...START, code: { graph: data.find((s) => s.key === key)?.graph, key } })} />
      )}
    </div>
  )
}
