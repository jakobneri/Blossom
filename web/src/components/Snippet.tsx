/** Treffer sind mit **…** markiert; ohne HTML rendern. */
export default function Snippet({ text }: { text: string }) {
  const parts = text.split('**')
  return (
    <span className="snippet">
      {parts.map((p, i) => (i % 2 ? <mark key={i}>{p}</mark> : <span key={i}>{p}</span>))}
    </span>
  )
}
