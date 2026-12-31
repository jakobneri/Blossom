// Bereich „Felder“: Anzahl, Namen, Farben, Reihenfolge und Gewichte (0 bis 12, Empfehlung 8), Schloss, Umbau.
import { useState } from 'react'
import type { ApiErrorBody, FieldConfig } from '../api-typen.ts'
import { ApiError } from '../kern/api.ts'
import { contrast, fieldTones, parseColor, readableText } from '../kern/farben.ts'
import { text } from '../texte/index.ts'
import { makeId, newField, type SettingsApi } from './daten.ts'
import { ColorPicker, Choice } from './Regler.tsx'
import Umbauten from './Umbauten.tsx'

export const MAX_FIELDS = 12
export const RECOMMENDED_FIELDS = 8

export default function Felder({ c }: { c: SettingsApi }) {
  const [open, setOpen] = useState<string | null>(null)
  const fields = c.ui.fields
  const hintsFor = (id: string) => (c.data?.hints ?? []).filter((h) => h.keys.some((k) => k.startsWith(`ui.fields.${id}`)))
  const blocked = c.error instanceof ApiError && c.error.status === 409 ? (c.error.body as Partial<ApiErrorBody>).blocked_by : undefined

  const patch = (id: string, change: Partial<FieldConfig>) => {
    for (const [key, value] of Object.entries(change)) c.set(`ui.fields.${id}.${key}`, value)
  }
  const move = (index: number, by: -1 | 1) => {
    const next = [...fields]
    ;[next[index], next[index + by]] = [next[index + by], next[index]]
    c.setFields(next)
  }
  const add = () => {
    const name = text('einstellungen.fields.new_name', { n: fields.length + 1 })
    const created = { ...newField(fields), name, id: makeId(name, fields.map((f) => f.id)) }
    c.setFields([...fields, created])
    setOpen(created.id)
  }

  return (
    <div className="fields-area">
      <p className="count">
        {text('einstellungen.fields.count', { count: fields.length, max: MAX_FIELDS })}
        {fields.length > RECOMMENDED_FIELDS && <span className="warn"> {text('einstellungen.fields.many', { n: RECOMMENDED_FIELDS })}</span>}
      </p>
      {blocked && (
        <p className="hint warn" role="alert">
          {text('einstellungen.fields.not_empty', { topics: blocked.topics, entries: blocked.entries })}
        </p>
      )}
      <ul className="field-list">
        {fields.map((f, i) => {
          const tones = fieldTones(f, c.ui.colors.calm)
          const expanded = open === f.id
          return (
            <li key={f.id} className="field-item">
              <div className="field-bar" style={{ background: tones.day, color: tones.text_day }}>
                <input
                  className="name"
                  aria-label={text('einstellungen.fields.name')}
                  maxLength={14}
                  value={f.name}
                  onChange={(e) => patch(f.id, { name: e.target.value })}
                  onBlur={(e) => !e.target.value.trim() && patch(f.id, { name: text('einstellungen.fields.new_name', { n: i + 1 }) })}
                />
                <button type="button" className="link" aria-expanded={expanded} onClick={() => setOpen(expanded ? null : f.id)}>
                  {text(expanded ? 'einstellungen.fields.close' : 'einstellungen.fields.edit')}
                </button>
              </div>
              {hintsFor(f.id).map((h) => (
                <p key={h.code + h.keys.join()} className="hint warn">{h.message}</p>
              ))}
              {expanded && <FieldEditor c={c} field={f} index={i} count={fields.length} patch={patch} move={move} />}
            </li>
          )
        })}
      </ul>
      <div className="actions">
        <button type="button" className="link strong" onClick={add} disabled={fields.length >= MAX_FIELDS}>
          {text('einstellungen.fields.add')}
        </button>
        <span className="quiet">{text('einstellungen.fields.free', { count: Math.max(0, MAX_FIELDS - fields.length) })}</span>
      </div>
      <p className="hint">{text('einstellungen.fields.agents')}</p>
      <Choice c={c} id="ui.fields_auto" label="einstellungen.fields.auto" hint="einstellungen.fields.auto_hint"
        options={[[true, 'einstellungen.yes'], [false, 'einstellungen.no']]} />
      <Choice c={c} id="ui.fields_reshape" label="einstellungen.fields.reshape" hint="einstellungen.fields.reshape_hint"
        options={[[true, 'einstellungen.yes'], [false, 'einstellungen.no']]} />
      <Umbauten c={c} />
    </div>
  )
}

function FieldEditor({
  c,
  field,
  index,
  count,
  patch,
  move,
}: {
  c: SettingsApi
  field: FieldConfig
  index: number
  count: number
  patch: (id: string, change: Partial<FieldConfig>) => void
  move: (index: number, by: -1 | 1) => void
}) {
  const tones = fieldTones(field, c.ui.colors.calm)
  const low = (surface: string, ink: string) => contrast(surface, ink) < 4.5
  const own = (v: string) => (v === 'auto' ? null : parseColor(v))
  const warnDay = low(tones.day, own(field.text) ?? readableText(tones.day))
  const warnEvening = low(tones.evening, own(field.text_dark) ?? readableText(tones.evening))
  const weight = (key: 'weight_day' | 'weight_evening', label: Parameters<typeof text>[0]) => (
    <label className="inline">
      <span className="label">{text(label)}</span>
      <input type="range" min={0.1} max={5} step={0.05} value={field[key]} onChange={(e) => patch(field.id, { [key]: Number(e.target.value) })} />
      <span className="value">{field[key].toFixed(2)}</span>
    </label>
  )
  return (
    <div className="field-editor">
      <p className="label">{text('einstellungen.fields.color')}</p>
      <ColorPicker value={field.color} label={text('einstellungen.fields.color')} onPick={(v) => patch(field.id, { color: v })} />
      <p className="label">{text('einstellungen.fields.color_dark')}</p>
      <ColorPicker auto value={field.color_dark} label={text('einstellungen.fields.color_dark')} onPick={(v) => patch(field.id, { color_dark: v })} />
      <p className="label">{text('einstellungen.fields.ink')}</p>
      <ColorPicker auto value={field.text} label={text('einstellungen.fields.ink')} onPick={(v) => patch(field.id, { text: v })} />
      <p className="label">{text('einstellungen.fields.ink_dark')}</p>
      <ColorPicker auto value={field.text_dark} label={text('einstellungen.fields.ink_dark')} onPick={(v) => patch(field.id, { text_dark: v })} />
      {(warnDay || warnEvening) && <p className="hint warn">{text('einstellungen.fields.low_contrast')}</p>}
      <div className="weights">
        {weight('weight_day', 'einstellungen.fields.weight_day')}
        {weight('weight_evening', 'einstellungen.fields.weight_evening')}
      </div>
      <p className="hint">{text('einstellungen.fields.weight_hint')}</p>
      <label className="inline">
        <input type="checkbox" checked={field.lock === true} onChange={(e) => patch(field.id, { lock: e.target.checked })} />
        <span className="label">{text('einstellungen.fields.lock')}</span>
      </label>
      <p className="hint">{text('einstellungen.fields.lock_hint')}</p>
      <div className="actions">
        <button type="button" className="link" disabled={index === 0} onClick={() => move(index, -1)}>{text('einstellungen.fields.up')}</button>
        <button type="button" className="link" disabled={index === count - 1} onClick={() => move(index, 1)}>{text('einstellungen.fields.down')}</button>
        <button type="button" className="link" onClick={() => c.setFields(c.ui.fields.filter((f) => f.id !== field.id))}>
          {text('einstellungen.fields.remove')}
        </button>
      </div>
    </div>
  )
}
