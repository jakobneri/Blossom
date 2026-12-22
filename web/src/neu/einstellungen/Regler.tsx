// Bausteine der Einstellungen: jeder zeigt Beschriftung, Wert und „Zurücksetzen“ für genau einen Schlüssel.
import { useId, useState, type ReactNode } from 'react'
import { parseColor } from '../kern/farben.ts'
import { PALETTE } from '../kern/standard.ts'
import { text, type TextKey } from '../texte/index.ts'
import { valueOf, type SettingsApi } from './daten.ts'

/** Wert eines Schlüssels aus dem Entwurf: `ui.…` oder `editor.…`. */
export function current(c: SettingsApi, key: string): unknown {
  return valueOf({ ui: c.ui, editor: c.editor }, key)
}

export function isChanged(c: SettingsApi, key: string): boolean {
  return (c.data?.changed ?? []).some((k) => k === key || k.startsWith(`${key}.`))
}

export function Row({ c, id, label, hint, children, wide }: { c: SettingsApi; id: string; label: TextKey; hint?: TextKey; children: ReactNode; wide?: boolean }) {
  const changed = isChanged(c, id)
  return (
    <div className={`row${wide ? ' row-wide' : ''}`} data-key={id}>
      <div className="row-head">
        <span className="label" id={`l-${id}`}>{text(label)}</span>
        {changed && (
          <button type="button" className="link" onClick={() => c.reset(id)}>
            {text('einstellungen.reset')}
          </button>
        )}
      </div>
      {children}
      {hint && <p className="hint">{text(hint)}</p>}
    </div>
  )
}

export function Choice<V extends string | boolean>({
  c,
  id,
  label,
  hint,
  options,
}: {
  c: SettingsApi
  id: string
  label: TextKey
  hint?: TextKey
  options: [value: V, label: TextKey][]
}) {
  const value = current(c, id)
  return (
    <Row c={c} id={id} label={label} hint={hint}>
      <div className="choice" role="radiogroup" aria-labelledby={`l-${id}`}>
        {options.map(([v, name]) => (
          <button
            key={String(v)}
            type="button"
            role="radio"
            aria-checked={value === v}
            onClick={() => c.set(id, v)}
          >
            {text(name)}
          </button>
        ))}
      </div>
    </Row>
  )
}

export function Slider({
  c,
  id,
  label,
  hint,
  min,
  max,
  step = 1,
  unit = '',
}: {
  c: SettingsApi
  id: string
  label: TextKey
  hint?: TextKey
  min: number
  max: number
  step?: number
  unit?: string
}) {
  const value = Number(current(c, id))
  return (
    <Row c={c} id={id} label={label} hint={hint}>
      <div className="slider">
        <input
          type="range"
          aria-labelledby={`l-${id}`}
          min={min}
          max={max}
          step={step}
          value={value}
          onChange={(e) => c.set(id, Number(e.target.value))}
        />
        <span className="value">{value}{unit && ` ${unit}`}</span>
      </div>
    </Row>
  )
}

export function Clock({ c, id, label }: { c: SettingsApi; id: string; label: TextKey }) {
  return (
    <Row c={c} id={id} label={label}>
      <input
        type="time"
        className="field-input"
        aria-labelledby={`l-${id}`}
        value={String(current(c, id))}
        onChange={(e) => e.target.value && c.set(id, e.target.value)}
      />
    </Row>
  )
}

/** Farbwahl: Palette zum Antippen, Eingabe als `#rrggbb` oder `oklch(…)`. Ungültiges wird nicht gesendet. */
export function ColorPicker({
  value,
  onPick,
  auto,
  label,
}: {
  value: string
  onPick: (value: string) => void
  /** Mit „automatisch“-Knopf; `value` ist dann `auto` oder eine Farbe. */
  auto?: boolean
  label: string
}) {
  const [typed, setTyped] = useState<string | null>(null)
  const shown = typed ?? value
  const valid = parseColor(shown) !== null || (auto === true && shown === 'auto')
  const inputId = useId()
  return (
    <div className="colors">
      <div className="swatches" role="group" aria-label={label}>
        {auto && (
          <button type="button" className="auto" aria-pressed={value === 'auto'} onClick={() => { setTyped(null); onPick('auto') }}>
            {text('einstellungen.auto')}
          </button>
        )}
        {PALETTE.map((hex) => (
          <button
            key={hex}
            type="button"
            className="swatch"
            style={{ background: hex }}
            aria-label={hex}
            aria-pressed={value.toLowerCase() === hex}
            onClick={() => { setTyped(null); onPick(hex) }}
          />
        ))}
      </div>
      <input
        id={inputId}
        className="field-input mono"
        aria-label={label}
        aria-invalid={!valid}
        spellCheck={false}
        value={shown}
        onChange={(e) => {
          setTyped(e.target.value)
          const v = e.target.value.trim()
          if (parseColor(v) !== null || (auto && v === 'auto')) onPick(v)
        }}
        onBlur={() => setTyped(null)}
      />
      {!valid && <p className="hint warn">{text('einstellungen.color_invalid')}</p>}
    </div>
  )
}

export function Color({ c, id, label, auto }: { c: SettingsApi; id: string; label: TextKey; auto?: boolean }) {
  return (
    <Row c={c} id={id} label={label} wide>
      <ColorPicker value={String(current(c, id))} onPick={(v) => c.set(id, v)} auto={auto} label={text(label)} />
    </Row>
  )
}
