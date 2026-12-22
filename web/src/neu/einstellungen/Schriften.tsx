// Schriften: Auswahl mit eigenen Schriften und Hochladen (`/fonts`). Eigene Schriften gelten als `upload:<id>`.
import { createContext, useContext, useEffect, useRef, useState } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { text, type TextKey } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'
import { isMissing } from './fehlt.ts'
import { fontUrl, listFonts, mocked, removeFont, uploadFont } from './netz.ts'
import { current, Row } from './Regler.tsx'
import type { Font } from './s1b-typen.ts'

/** Eigene Schriften, neu laden, und ob der Server `/fonts` noch nicht kennt. */
type Fonts = [fonts: Font[], reload: () => Promise<void>, missing: boolean]
export const FontsContext = createContext<Fonts>([[], async () => undefined, false])

const FAMILY = (id: string) => `Blossom Upload ${id}`
const loaded = new Set<string>()

/** Lädt eine eigene Schrift als `FontFace`, damit Auswahl und Vorschau sie zeigen. */
export async function loadUpload(font: Font): Promise<void> {
  if (loaded.has(font.id) || mocked()) return
  const face = new FontFace(FAMILY(font.id), `url(${fontUrl(font.id)})`)
  document.fonts.add(await face.load())
  loaded.add(font.id)
}

/** Setzt die Schriftfamilie der Seite auf die gewählten eigenen Schriften (kern/tokens.ts kennt sie noch nicht). */
export function useUploadedFonts(c: SettingsApi, fonts: Font[]) {
  const { heading, body, code } = c.ui.fonts
  useEffect(() => {
    const root = document.documentElement
    for (const [value, variable] of [[heading, '--font-heading'], [body, '--font-body'], [code, '--font-code']] as const) {
      const id = value.startsWith('upload:') ? value.slice(7) : null
      const font = fonts.find((f) => f.id === id)
      if (font) void loadUpload(font).then(() => root.style.setProperty(variable, `'${FAMILY(font.id)}', sans-serif`), () => undefined)
    }
  }, [heading, body, code, fonts])
}

export function useFonts(): Fonts {
  const [fonts, setFonts] = useState<Font[]>([])
  const [missing, setMissing] = useState(false)
  const reload = async () => {
    try {
      setFonts(await listFonts())
    } catch {
      setFonts([])
    }
  }
  useEffect(() => {
    let active = true
    listFonts().then((l) => active && setFonts(l), (e: unknown) => active && setMissing(isMissing(e)))
    return () => {
      active = false
    }
  }, [])
  return [fonts, reload, missing]
}

/** Auswahl aus den gebündelten Schriften plus den eigenen. */
export function FontChoice({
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
  options: [string, TextKey][]
}) {
  const [fonts] = useContext(FontsContext)
  const value = String(current(c, id))
  const all: [string, string][] = [...options.map(([v, k]): [string, string] => [v, text(k)]), ...fonts.map((f): [string, string] => [f.value, f.name])]
  const missing = value.startsWith('upload:') && !fonts.some((f) => f.value === value)
  return (
    <Row c={c} id={id} label={label} hint={hint}>
      <div className="choice" role="radiogroup" aria-labelledby={`l-${id}`}>
        {all.map(([v, name]) => (
          <button key={v} type="button" role="radio" aria-checked={value === v} onClick={() => c.set(id, v)}>
            {name}
          </button>
        ))}
      </div>
      {missing && <p className="hint warn">{text('einstellungen.fonts.missing')}</p>}
    </Row>
  )
}

const REASONS: Record<string, TextKey> = {
  unsupported_type: 'einstellungen.fonts.err.type',
  too_large: 'einstellungen.fonts.err.large',
  conflict: 'einstellungen.fonts.err.name',
}

/** Eigene Schriften verwalten: Datei wählen, Vorschau, hochladen, löschen. */
export function FontManager() {
  const [fonts, reload, missing] = useContext(FontsContext)
  const input = useRef<HTMLInputElement>(null)
  const [file, setFile] = useState<File | null>(null)
  const [name, setName] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const pick = (f: File | null) => {
    setFile(f)
    setProblem(null)
    setName(f ? f.name.replace(/\.[^.]+$/, '').replace(/[^\w .-]/g, '').slice(0, 40) : '')
  }

  // Vorschau der gewählten Datei, bevor sie hochgeladen wird.
  const [previewFamily, setPreviewFamily] = useState<string | null>(null)
  useEffect(() => {
    if (!file) return
    let active = true
    const family = `Blossom Vorschau ${Date.now()}`
    file.arrayBuffer().then(async (buf) => {
      try {
        const face = await new FontFace(family, buf).load()
        document.fonts.add(face)
        if (active) setPreviewFamily(family)
      } catch {
        if (active) setPreviewFamily(null)
      }
    })
    return () => {
      active = false
      setPreviewFamily(null)
    }
  }, [file])

  const upload = async () => {
    if (!file) return
    setBusy(true)
    setProblem(null)
    try {
      await uploadFont(file, name.trim())
      pick(null)
      if (input.current) input.current.value = ''
      await reload()
    } catch (e) {
      const code = e instanceof ApiError ? e.body.error : undefined
      const key = code ? REASONS[code] : undefined
      setProblem(key ? text('kern.failed', { action: text('einstellungen.fonts.uploading'), reason: text(key) }) : errorText(text('einstellungen.fonts.uploading'), e))
    } finally {
      setBusy(false)
    }
  }

  if (missing) {
    return (
      <div className="fonts">
        <p className="label">{text('einstellungen.fonts.own')}</p>
        <p className="quiet">{text('einstellungen.fonts.unavailable')}</p>
      </div>
    )
  }
  return (
    <div className="fonts">
      <p className="label">{text('einstellungen.fonts.own')}</p>
      {fonts.length === 0 && <p className="quiet">{text('einstellungen.fonts.none')}</p>}
      <ul>
        {fonts.map((f) => (
          <li key={f.id}>
            <b>{f.name}</b> <span className="quiet">{text('einstellungen.fonts.size', { kb: Math.max(1, Math.round(f.size / 1024)) })}</span>{' '}
            <button type="button" className="link" onClick={() => removeFont(f.id).then(reload, () => undefined)}>{text('einstellungen.fonts.remove')}</button>
          </li>
        ))}
      </ul>
      <label className="upload">
        <span className="label">{text('einstellungen.fonts.file')}</span>
        <input ref={input} type="file" accept=".woff2,.woff,.ttf,.otf,font/*" onChange={(e) => pick(e.target.files?.[0] ?? null)} />
      </label>
      {file && (
        <>
          <label className="inline">
            <span className="label">{text('einstellungen.fonts.name')}</span>
            <input className="field-input" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <p className="sample" style={previewFamily ? { fontFamily: `'${previewFamily}', sans-serif` } : undefined}>
            {previewFamily ? text('einstellungen.fonts.sample') : text('einstellungen.fonts.no_preview')}
          </p>
          <div className="actions">
            <button type="button" className="link strong" disabled={busy} onClick={upload}>{text('einstellungen.fonts.upload')}</button>
            <button type="button" className="link" onClick={() => { pick(null); if (input.current) input.current.value = '' }}>{text('einstellungen.cancel')}</button>
          </div>
        </>
      )}
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      <p className="hint">{text('einstellungen.fonts.hint')}</p>
    </div>
  )
}
