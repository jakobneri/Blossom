// Generische Einstellungsseite aus `/settings/schema` mit Live-Vorschau-Graph und `blossom.toml`-Editor (ADR 0012).
import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  api,
  type Graph,
  type SettingsSchemaField,
  type SettingsValues,
} from '../api.ts'
import type { SceneNode } from '../graph/Scene.tsx'
import { nodeStyleForHighlight, type NodeStyle } from '../graph/nebula.ts'
import { useSettings } from '../settings.tsx'

const Scene = lazy(() => import('../graph/Scene.tsx').then((m) => ({ default: m.Scene })))
const TomlEditor = lazy(() => import('../editor/TomlEditor.tsx'))

const FIXED_LAYERS = 'notes,knowledge,entities,code'

function getNested(root: unknown, key: string): unknown {
  let cur = root
  for (const part of key.split('.')) {
    if (!cur || typeof cur !== 'object') return undefined
    cur = (cur as Record<string, unknown>)[part]
  }
  return cur
}

function isHexRgb(s: string): boolean {
  return /^#[0-9a-fA-F]{6}$/.test(s)
}

function isHexColor(s: string): boolean {
  return /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(s)
}

function rgbPart(s: string): string {
  return isHexColor(s) ? s.slice(0, 7).toLowerCase() : '#000000'
}

function alphaByte(s: string): number {
  return s.length === 9 && isHexColor(s) ? parseInt(s.slice(7, 9), 16) : 255
}

function withAlpha(hex: string, alpha: number): string {
  const base = rgbPart(hex)
  const clamped = Math.max(0, Math.min(255, Math.round(alpha)))
  return `${base}${clamped.toString(16).padStart(2, '0')}`
}

export default function AppearanceSettings() {
  const {
    values,
    schema,
    version,
    toml,
    changed,
    warnings,
    pendingKeys,
    errors,
    saving,
    preview,
    reset,
    replaceToml,
  } = useSettings()

  const [tab, setTab] = useState<'controls' | 'file'>('controls')
  const [filter, setFilter] = useState('')
  const [openSections, setOpenSections] = useState<Record<string, boolean>>({ 'graph.physics': true })

  const dirtySet = useMemo(() => new Set([...changed, ...pendingKeys]), [changed, pendingKeys])
  const needle = filter.trim().toLowerCase()

  const groupedSections = useMemo(() => {
    if (!schema) return []
    const bySection = new Map<string, SettingsSchemaField[]>()
    for (const f of schema.fields) {
      if (
        needle &&
        !f.label.toLowerCase().includes(needle) &&
        !f.key.toLowerCase().includes(needle) &&
        !f.help.toLowerCase().includes(needle)
      ) {
        continue
      }
      const list = bySection.get(f.section) ?? []
      list.push(f)
      bySection.set(f.section, list)
    }
    return schema.sections
      .map((s) => ({ section: s, fields: bySection.get(s.key) ?? [] }))
      .filter((entry) => entry.fields.length > 0)
  }, [schema, needle])

  const resetAll = () => {
    if (!confirm('Alle Darstellungs- und Verhaltenseinstellungen auf die Standardwerte zurücksetzen?')) return
    void reset(['*'])
  }

  return (
    <section className="card appearance-card">
      <div className="appearance-head">
        <div>
          <h3>Darstellung &amp; Verhalten</h3>
          <p className="muted">
            Alle Werte aus <code>blossom.toml</code> (Version {version}). Änderungen werden live angezeigt und automatisch gespeichert.
          </p>
        </div>
        <div className="tabs" role="tablist" aria-label="Darstellungs-Ansicht">
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'controls'}
            className={tab === 'controls' ? 'active' : ''}
            onClick={() => setTab('controls')}
          >
            Regler
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'file'}
            className={tab === 'file' ? 'active' : ''}
            onClick={() => setTab('file')}
          >
            Datei (blossom.toml)
          </button>
        </div>
      </div>

      {warnings.length > 0 && (
        <div className="banner warn" role="status">
          <strong>Hinweise zur Einstellungsdatei:</strong>
          <ul className="plain">
            {warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        </div>
      )}

      {tab === 'controls' ? (
        <div className="appearance-body">
          <div className="appearance-toolbar">
            <input
              type="search"
              placeholder="Einstellungen filtern (Name, Schlüssel, Hilfe) …"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              aria-label="Einstellungen filtern"
            />
            <span className="save-state" aria-live="polite">
              {saving ? 'Speichert …' : pendingKeys.length > 0 ? 'Vorschau …' : 'Gespeichert'}
            </span>
            <button
              type="button"
              className="button small danger"
              disabled={dirtySet.size === 0}
              onClick={resetAll}
            >
              Alles zurücksetzen
            </button>
          </div>

          {errors._global && (
            <p className="banner warn" role="alert">
              Ungültige Einstellung: {errors._global}
            </p>
          )}

          {!schema ? (
            <p className="muted">Schema lädt …</p>
          ) : (
            <div className="appearance-layout">
              <div className="appearance-sections">
                {groupedSections.length === 0 && <p className="muted">Keine passenden Einstellungen gefunden.</p>}
                {groupedSections.map(({ section, fields }) => {
                  const sectionDirty = fields.some((f) => dirtySet.has(f.key))
                  const isOpen = needle ? true : !!openSections[section.key]
                  return (
                    <details
                      key={section.key}
                      className="settings-section"
                      open={isOpen}
                      onToggle={(e) => {
                        if (needle) return
                        const el = e.currentTarget
                        setOpenSections((prev) => ({ ...prev, [section.key]: el.open }))
                      }}
                    >
                      <summary className="settings-section-head">
                        <div className="settings-section-info">
                          <strong>{section.label}</strong>
                          <small className="muted">{section.help}</small>
                        </div>
                        <div className="actions">
                          {sectionDirty && <span className="changed-badge">geändert</span>}
                          <button
                            type="button"
                            className="button small ghost"
                            disabled={!sectionDirty}
                            onClick={(e) => {
                              e.preventDefault()
                              e.stopPropagation()
                              void reset([section.key])
                            }}
                          >
                            Sektion zurücksetzen
                          </button>
                        </div>
                      </summary>
                      <div className="settings-fields">
                        {fields.map((field) => (
                          <FieldRow
                            key={field.key}
                            field={field}
                            value={getNested(values, field.key) ?? field.default}
                            isChanged={dirtySet.has(field.key)}
                            error={errors[field.key]}
                            onPreview={(v) => preview(field.key, v)}
                            onReset={() => void reset([field.key])}
                          />
                        ))}
                      </div>
                    </details>
                  )
                })}
              </div>

              <PreviewGraph values={values} />
            </div>
          )}
        </div>
      ) : (
        <TomlTab toml={toml} version={version} onReplace={replaceToml} />
      )}
    </section>
  )
}

function FieldRow({
  field,
  value,
  isChanged,
  error,
  onPreview,
  onReset,
}: {
  field: SettingsSchemaField
  value: unknown
  isChanged: boolean
  error?: string
  onPreview: (v: unknown) => void
  onReset: () => void
}) {
  return (
    <div className={`setting-row${isChanged ? ' is-changed' : ''}`} data-key={field.key}>
      <div className="setting-meta">
        <div className="setting-title">
          <label htmlFor={`setting-${field.key}`}>
            <strong>{field.label}</strong>
          </label>
          <code className="setting-key">{field.key}</code>
          {isChanged && <span className="changed-dot" title="Vom Standard abweichend" />}
        </div>
        <small className="muted">{field.help}</small>
        {error && <small className="error">{error}</small>}
      </div>
      <div className="setting-control-wrap">
        <FieldControl field={field} value={value} onChange={onPreview} />
        {isChanged && (
          <button
            type="button"
            className="button small ghost reset-btn"
            onClick={onReset}
            aria-label={`${field.label} auf Standard zurücksetzen`}
            title="Auf Standard zurücksetzen"
          >
            ↺ Standard
          </button>
        )}
      </div>
    </div>
  )
}

function FieldControl({
  field,
  value,
  onChange,
}: {
  field: SettingsSchemaField
  value: unknown
  onChange: (v: unknown) => void
}) {
  switch (field.type) {
    case 'number':
    case 'integer':
      return <NumberControl field={field} value={typeof value === 'number' ? value : Number(field.default)} onChange={onChange} />
    case 'bool':
      return (
        <label className="switch-wrap">
          <input
            id={`setting-${field.key}`}
            type="checkbox"
            className="switch"
            checked={Boolean(value)}
            onChange={(e) => onChange(e.target.checked)}
          />
          <span className="muted small">{value ? 'An' : 'Aus'}</span>
        </label>
      )
    case 'color':
      return <ColorControl field={field} value={typeof value === 'string' ? value : String(field.default)} onChange={onChange} />
    case 'palette':
      return (
        <PaletteControl
          field={field}
          value={Array.isArray(value) ? value.map(String) : (field.default as string[])}
          onChange={onChange}
        />
      )
    case 'choice':
      return (
        <select
          id={`setting-${field.key}`}
          value={typeof value === 'string' ? value : String(field.default)}
          onChange={(e) => onChange(e.target.value)}
        >
          {(field.options ?? []).map((opt) => (
            <option key={opt} value={opt}>
              {opt}
            </option>
          ))}
        </select>
      )
    case 'text':
      if (field.key === 'graph.topics.root') {
        return (
          <EntityPicker
            id={`setting-${field.key}`}
            value={typeof value === 'string' ? value : String(field.default)}
            maxLength={field.max_len}
            onChange={onChange}
          />
        )
      }
      return (
        <input
          id={`setting-${field.key}`}
          type="text"
          className="setting-text"
          value={typeof value === 'string' ? value : String(field.default)}
          maxLength={field.max_len}
          onChange={(e) => onChange(e.target.value)}
        />
      )
  }
}

/** Textfeld mit Vorschlägen aus den vorhandenen Entitäten (Root-Knoten, ADR 0014). */
function EntityPicker({
  id,
  value,
  maxLength,
  onChange,
}: {
  id: string
  value: string
  maxLength?: number
  onChange: (v: string) => void
}) {
  const [names, setNames] = useState<string[]>([])
  useEffect(() => {
    let cancelled = false
    api
      .graph({ layers: 'entities', limit: 5000 })
      .then((g) => {
        if (cancelled) return
        const top = [...g.nodes].filter((n) => n.kind === 'entity').sort((a, b) => b.degree - a.degree)
        setNames(top.map((n) => n.label))
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [])
  return (
    <>
      <input
        id={id}
        type="text"
        className="setting-text"
        list={`${id}-list`}
        placeholder="Standard: Entität mit deinem Namen"
        value={value}
        maxLength={maxLength}
        onChange={(e) => onChange(e.target.value)}
      />
      <datalist id={`${id}-list`}>
        {names.map((n) => (
          <option key={n} value={n} />
        ))}
      </datalist>
    </>
  )
}

function NumberControl({
  field,
  value,
  onChange,
}: {
  field: SettingsSchemaField
  value: number
  onChange: (v: number) => void
}) {
  const min = field.min ?? 0
  const max = field.max ?? 100
  const step = field.step ?? (field.type === 'integer' ? 1 : 0.01)
  // Eingabe während des Tippens (leer, „0.“), bis das Feld den Fokus verliert.
  const [text, setText] = useState<string | null>(null)
  const commit = (raw: string) => {
    // Leeres oder halb getipptes Feld nicht als 0 übernehmen.
    if (raw.trim() === '') return
    const parsed = Number(raw)
    if (!Number.isFinite(parsed)) return
    onChange(field.type === 'integer' ? Math.round(parsed) : parsed)
  }
  return (
    <div className="setting-number">
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={Math.max(min, Math.min(max, value))}
        aria-label={`${field.label} Schieberegler`}
        onChange={(e) => commit(e.target.value)}
      />
      <input
        id={`setting-${field.key}`}
        type="number"
        min={min}
        max={max}
        step={step}
        // Getippten Text zeigen, solange er zum Wert passt; nach Ablehnung (422) oder Reset gilt der Wert.
        value={text !== null && (text.trim() === '' || Number(text) === value) ? text : value}
        onChange={(e) => {
          setText(e.target.value)
          commit(e.target.value)
        }}
        onBlur={() => setText(null)}
      />
    </div>
  )
}

function ColorControl({
  field,
  value,
  onChange,
}: {
  field: SettingsSchemaField
  value: string
  onChange: (v: string) => void
}) {
  const supportsAlpha = value.length === 9 || String(field.default).length === 9
  const rgb = rgbPart(value)
  const alpha = alphaByte(value)
  return (
    <div className="setting-color">
      <input
        type="color"
        value={rgb}
        aria-label={`${field.label} Farbwähler`}
        onChange={(e) => {
          const picked = e.target.value.toLowerCase()
          onChange(supportsAlpha ? withAlpha(picked, alpha) : picked)
        }}
      />
      <input
        id={`setting-${field.key}`}
        type="text"
        className="color-hex"
        value={value}
        maxLength={9}
        onChange={(e) => onChange(e.target.value)}
      />
      {supportsAlpha && (
        <label className="alpha-wrap">
          <span className="muted small">Alpha</span>
          <input
            type="range"
            min={0}
            max={255}
            step={1}
            value={alpha}
            aria-label={`${field.label} Alpha`}
            onChange={(e) => onChange(withAlpha(isHexRgb(rgb) ? rgb : String(field.default), Number(e.target.value)))}
          />
        </label>
      )}
    </div>
  )
}

function PaletteControl({
  field,
  value,
  onChange,
}: {
  field: SettingsSchemaField
  value: string[]
  onChange: (v: string[]) => void
}) {
  const minItems = field.min_items ?? 1
  const maxItems = field.max_items ?? 32
  const updateAt = (idx: number, next: string) => {
    const copy = [...value]
    copy[idx] = next
    onChange(copy)
  }
  const removeAt = (idx: number) => {
    if (value.length <= minItems) return
    onChange(value.filter((_, i) => i !== idx))
  }
  const addColor = () => {
    if (value.length >= maxItems) return
    onChange([...value, value[value.length - 1] ?? '#f28db2'])
  }
  return (
    <div className="setting-palette" id={`setting-${field.key}`}>
      {value.map((c, idx) => (
        <div key={idx} className="palette-item">
          <input
            type="color"
            value={rgbPart(c)}
            aria-label={`${field.label} Farbe ${idx + 1}`}
            onChange={(e) => updateAt(idx, e.target.value.toLowerCase())}
          />
          <input
            type="text"
            className="color-hex"
            value={c}
            maxLength={9}
            aria-label={`${field.label} Farbcode ${idx + 1}`}
            onChange={(e) => updateAt(idx, e.target.value)}
          />
          {value.length > minItems && (
            <button
              type="button"
              className="button small ghost"
              onClick={() => removeAt(idx)}
              aria-label={`Farbe ${idx + 1} entfernen`}
              title="Entfernen"
            >
              ×
            </button>
          )}
        </div>
      ))}
      {value.length < maxItems && (
        <button type="button" className="button small" onClick={addColor}>
          + Farbe
        </button>
      )}
    </div>
  )
}

function PreviewGraph({ values }: { values: SettingsValues }) {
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

function TomlTab({
  toml,
  version,
  onReplace,
}: {
  toml: string
  version: number
  onReplace: (text: string) => Promise<void>
}) {
  const [draft, setDraft] = useState(toml)
  const [syncedToml, setSyncedToml] = useState(toml)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [savedMsg, setSavedMsg] = useState('')
  const fileInputRef = useRef<HTMLInputElement>(null)

  if (toml !== syncedToml) {
    setSyncedToml(toml)
    setDraft(toml)
  }

  const saveText = async (text: string) => {
    setBusy(true)
    setError('')
    setSavedMsg('')
    try {
      await onReplace(text)
      setSavedMsg('Gespeichert.')
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  const download = () => {
    const blob = new Blob([draft], { type: 'text/plain;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = 'blossom.toml'
    a.click()
    URL.revokeObjectURL(url)
  }

  const onUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    e.target.value = ''
    if (!file) return
    const text = await file.text()
    setDraft(text)
    await saveText(text)
  }

  return (
    <div className="toml-tab">
      <div className="appearance-toolbar">
        <button
          type="button"
          className="button primary small"
          disabled={busy}
          onClick={() => void saveText(draft)}
        >
          {busy ? 'Speichert …' : 'Speichern'}
        </button>
        <button type="button" className="button small" onClick={download}>
          Herunterladen
        </button>
        <button
          type="button"
          className="button small"
          disabled={busy}
          onClick={() => fileInputRef.current?.click()}
        >
          Hochladen
        </button>
        <input
          ref={fileInputRef}
          type="file"
          accept=".toml,text/plain"
          hidden
          onChange={(e) => void onUpload(e)}
        />
        <small className="muted">Version {version}</small>
        {savedMsg && <small className="ok">{savedMsg}</small>}
      </div>
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      <Suspense fallback={<p className="muted">Editor lädt …</p>}>
        <TomlEditor value={draft} onChange={setDraft} />
      </Suspense>
    </div>
  )
}
