import { useEffect, useMemo, useState } from 'react'
import { api, type SettingsSchema, type SettingsSchemaField, type SettingsValues } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { ChevronDownIcon, ChevronRightIcon, CloseIcon, InfoIcon, RotateResetIcon } from './Icons.tsx'

function cleanHelpText(help: string): string {
  return help
    .replace(/\s*\(CSS-Variablen\)/gi, '')
    .replace(/\s*CSS\s+`--[^`]+`\.?/gi, '')
    .replace(/\bCSS-/gi, '')
    .replace(/\s{2,}/g, ' ')
    .trim()
}

export function getNestedSetting(root: unknown, key: string): unknown {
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

export function isGraphSectionKey(key: string): boolean {
  return key.startsWith('graph.') || key.startsWith('code.')
}

export function SettingsSectionsList({
  schema,
  values,
  filter,
  sectionFilter,
  dirtySet,
  errors,
  openSections,
  onToggleSection,
  onPreview,
  onReset,
}: {
  schema: SettingsSchema
  values: SettingsValues
  filter: string
  sectionFilter: (sectionKey: string) => boolean
  dirtySet: ReadonlySet<string>
  errors: Record<string, string>
  openSections: Record<string, boolean>
  onToggleSection: (sectionKey: string, open: boolean) => void
  onPreview: (key: string, value: unknown) => void
  onReset: (keys: string[]) => void
}) {
  const { t } = useI18n()
  const needle = filter.trim().toLowerCase()

  const groupedSections = useMemo(() => {
    const bySection = new Map<string, SettingsSchemaField[]>()
    for (const f of schema.fields) {
      if (!sectionFilter(f.section)) continue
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
      .filter((s) => sectionFilter(s.key))
      .map((s) => ({ section: s, fields: bySection.get(s.key) ?? [] }))
      .filter((entry) => entry.fields.length > 0)
  }, [schema, sectionFilter, needle])

  return (
    <>
      {groupedSections.length === 0 && <p className="muted">{t('appearance.noMatchesEmpty')}</p>}
      {groupedSections.map(({ section, fields }) => {
        const sectionDirty = fields.some((f) => dirtySet.has(f.key))
        const isOpen = needle ? true : !!openSections[section.key]
        const sectionTip = cleanHelpText(section.help)
        return (
          <details
            key={section.key}
            className="settings-section"
            open={isOpen}
            onToggle={(e) => {
              if (needle) return
              onToggleSection(section.key, e.currentTarget.open)
            }}
          >
            <summary className="settings-section-head">
              <div className="settings-section-info">
                {isOpen ? <ChevronDownIcon size={14} /> : <ChevronRightIcon size={14} />}
                <strong>{section.label}</strong>
                {sectionTip && (
                  <span className="setting-info" title={sectionTip} aria-label={sectionTip}>
                    <InfoIcon size={13} />
                  </span>
                )}
              </div>
              <div className="actions">
                {sectionDirty && (
                  <>
                    <span className="changed-badge">{t('appearance.changedBadge')}</span>
                    <button
                      type="button"
                      className="icon-btn small ghost"
                      onClick={(e) => {
                        e.preventDefault()
                        e.stopPropagation()
                        onReset([section.key])
                      }}
                      aria-label={t('appearance.resetSection')}
                      data-tip={t('appearance.resetSection')}
                      data-tip-pos="top-end"
                    >
                      <RotateResetIcon size={14} />
                    </button>
                  </>
                )}
              </div>
            </summary>
            <div className="settings-fields">
              {fields.map((field) => (
                <FieldRow
                  key={field.key}
                  field={field}
                  value={getNestedSetting(values, field.key) ?? field.default}
                  isChanged={dirtySet.has(field.key)}
                  error={errors[field.key]}
                  onPreview={(v) => onPreview(field.key, v)}
                  onReset={() => onReset([field.key])}
                />
              ))}
            </div>
          </details>
        )
      })}
    </>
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
  const { t } = useI18n()
  const tip = cleanHelpText(field.help) || field.label
  return (
    <div className={`setting-row${isChanged ? ' is-changed' : ''}`} data-key={field.key}>
      <div className="setting-meta">
        <div className="setting-title">
          <label htmlFor={`setting-${field.key}`} title={tip}>
            <strong>{field.label}</strong>
          </label>
          {tip !== field.label && (
            <span className="setting-info" title={tip}>
              <InfoIcon size={13} />
            </span>
          )}
          {isChanged && <span className="changed-dot" title={t('appearance.differsFromDefault')} />}
        </div>
        {error && <small className="error">{error}</small>}
      </div>
      <div className="setting-control-wrap">
        <FieldControl field={field} value={value} onChange={onPreview} />
        {isChanged && (
          <button
            type="button"
            className="icon-btn small ghost reset-btn"
            onClick={onReset}
            aria-label={t('appearance.resetFieldAria', { label: field.label })}
            data-tip={t('appearance.fieldReset')}
            data-tip-pos="top-end"
          >
            <RotateResetIcon size={14} />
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
            aria-label={field.label}
            checked={Boolean(value)}
            onChange={(e) => onChange(e.target.checked)}
          />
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
  const [text, setText] = useState<string | null>(null)
  const commit = (raw: string) => {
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
        aria-label={field.label}
        onChange={(e) => commit(e.target.value)}
      />
      <input
        id={`setting-${field.key}`}
        type="number"
        min={min}
        max={max}
        step={step}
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
        aria-label={field.label}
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
  const { t } = useI18n()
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
            aria-label={t('appearance.colorIndexAria', { label: field.label, idx: idx + 1 })}
            onChange={(e) => updateAt(idx, e.target.value.toLowerCase())}
          />
          <input
            type="text"
            className="color-hex"
            value={c}
            maxLength={9}
            aria-label={t('appearance.colorHexAria', { label: field.label, idx: idx + 1 })}
            onChange={(e) => updateAt(idx, e.target.value)}
          />
          {value.length > minItems && (
            <button
              type="button"
              className="icon-btn small ghost"
              onClick={() => removeAt(idx)}
              aria-label={t('appearance.removeColorIdx', { idx: idx + 1 })}
              data-tip={t('appearance.removeShort')}
            >
              <CloseIcon size={13} />
            </button>
          )}
        </div>
      ))}
      {value.length < maxItems && (
        <button type="button" className="button small" onClick={addColor}>
          {t('appearance.paletteAdd')}
        </button>
      )}
    </div>
  )
}
