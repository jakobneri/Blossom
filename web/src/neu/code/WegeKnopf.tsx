// Direkter Knopf zu den Abläufen eines Themas: erscheint, wenn der Name des Themas zu einem Code-Graphen passt.
import Symbol from '../kern/Symbol.tsx'
import { useLoad } from '../eintrag/laden.ts'
import { navigate } from '../kern/router.ts'
import { text } from '../texte/index.ts'
import { wege } from './wege.ts'

export default function WegeKnopf({ name }: { name: string }) {
  const { data } = useLoad(wege.list, 'wege')
  const own = data?.filter((w) => w.graph.toLowerCase() === name.trim().toLowerCase()) ?? []
  if (own.length === 0) return null
  const label = text('wege.title')
  return (
    <div className="runde">
      <button type="button" aria-label={label} title={label} onClick={() => navigate('code')}>
        <Symbol name="code" />
      </button>
    </div>
  )
}
