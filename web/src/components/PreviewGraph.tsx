// Live-Vorschau-Graph für die Einstellungen (ADR 0012).
import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, type Graph, type SettingsValues } from '../api.ts'
import type { SceneNode } from '../graph/Scene.tsx'
import { nodeStyleForHighlight, type NodeStyle } from '../graph/nebula.ts'

const Scene = lazy(() => import('../graph/Scene.tsx').then((m) => ({ default: m.Scene })))

const FIXED_LAYERS = 'notes,knowledge,entities,code'

export default function PreviewGraph({ values }: { values: SettingsValues }) {
  const [graph, setGraph] = useState<Graph | null>(null)
  const [error, setError] = useState('')
  const [selected, setSelected] = useState<SceneNode | null>(null)
  const [settling, setSettling] = useState(false)
  const [collapsed, setCollapsed] = useState(false)
  const [layoutSeq, setLayoutSeq] = useState(0)
  const centerRef = useRef(() => {})

  useEffect(() => {
    let cancelled = false
    api
      .graph({ layers: FIXED_LAYERS, limit: 300 })
      .then((g) => {
        if (!cancelled) setGraph(g)
      })
      .catch((e: Error) => {
        if (!cancelled) setError(e.message)
      })
    return () => {
      cancelled = true
    }
  }, [])

  // Physik- oder Themen-Änderungen automatisch entprellt (400 ms) neu berechnen.
  const physicsKey = useMemo(
    () => JSON.stringify([values.graph.physics, values.graph.topics]),
    [values.graph.physics, values.graph.topics],
  )
  const prevPhysicsRef = useRef(physicsKey)
  useEffect(() => {
    if (prevPhysicsRef.current === physicsKey) return
    prevPhysicsRef.current = physicsKey
    const t = setTimeout(() => setLayoutSeq((s) => s + 1), 400)
    return () => clearTimeout(t)
  }, [physicsKey])

  const highlight = useMemo(
    () => (selected ? { selectedId: selected.id, nodes: new Set([selected.id]), edges: new Set<string>() } : null),
    [selected],
  )
  const style = useCallback(
    (n: SceneNode, puffEvery: number): NodeStyle =>
      nodeStyleForHighlight(n.id, highlight, puffEvery, values.graph.nodes),
    [highlight, values.graph.nodes],
  )
  const sceneNodes: SceneNode[] = useMemo(() => (graph?.nodes ?? []).map((n) => ({ ...n })), [graph])

  return (
    <aside className="appearance-preview">
      <div className="preview-head">
        <strong>Vorschau-Graph</strong>
        <div className="actions">
          <button
            type="button"
            className="button small"
            onClick={() => setLayoutSeq((s) => s + 1)}
            disabled={!graph || graph.nodes.length === 0}
          >
            {settling ? 'Layout …' : 'Layout neu berechnen'}
          </button>
          <button
            type="button"
            className="button small ghost preview-collapse"
            onClick={() => setCollapsed((c) => !c)}
            aria-expanded={!collapsed}
          >
            {collapsed ? 'Anzeigen' : 'Einklappen'}
          </button>
        </div>
      </div>
      {!collapsed && (
        <div className="preview-stage">
          {error && <p className="error pad">{error}</p>}
          {!graph && !error && <p className="muted pad">Vorschau lädt …</p>}
          {graph && graph.nodes.length === 0 && (
            <p className="muted pad">Noch keine Knoten für die Vorschau vorhanden.</p>
          )}
          {graph && sceneNodes.length > 0 && (
            <Suspense fallback={<p className="muted pad">3D-Vorschau lädt …</p>}>
              <Scene
                nodes={sceneNodes}
                edges={graph.edges}
                clusters={graph.clusters}
                style={style}
                highlight={highlight}
                onSelect={setSelected}
                onSettling={setSettling}
                centerRef={centerRef}
                layoutSeq={layoutSeq}
                root={graph.root ?? null}
              />
            </Suspense>
          )}
        </div>
      )}
    </aside>
  )
}
