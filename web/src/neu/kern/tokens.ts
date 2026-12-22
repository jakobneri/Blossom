import type { Motion, UiConfig } from '../api-typen.ts'
import { parseColor, readableText } from './farben.ts'
import { uploadFamily, uploadId } from './eigene-schriften.ts'
import { BODY_FONTS, CODE_FONTS, HEADING_FONTS } from './schriften.ts'

const MOVES = {
  open: '--motion-open',
  close: '--motion-close',
  search_morph: '--motion-search-morph',
  release: '--motion-release',
  drag_follow: '--motion-drag-follow',
  grow: '--motion-grow',
  text: '--motion-text',
} as const

export function reducesMotion(motion: UiConfig['motion'], system: boolean): boolean {
  return motion.reduce === 'on' || (motion.reduce === 'system' && system)
}

/** CSS-Variablen aus stil/tokens.css mit den Werten aus den Einstellungen. */
export function cssTokens(ui: UiConfig, dark: boolean, systemReduced: boolean): Record<string, string> {
  const color = (value: string, fallback: string) => parseColor(value) ?? fallback
  const dot = dark ? color(ui.colors.dot_dark, '#f4f1ea') : color(ui.colors.dot, '#0a0a0a')
  const fresh = dark ? color(ui.colors.new_dark, '#f4f1ea') : color(ui.colors.new, '#ffffff')
  const headingUpload = uploadId(ui.fonts.heading)
  const bodyUpload = uploadId(ui.fonts.body)
  const codeUpload = uploadId(ui.fonts.code)
  // Eine eigene Schrift bringt ihre Stärke und Laufweite selbst mit; bis sie geladen ist, gilt die Ersatzschrift.
  const heading = headingUpload
    ? { ...HEADING_FONTS.heros, family: `'${uploadFamily(headingUpload)}', ${HEADING_FONTS.heros.family}`, weight: 400, spacing: 0 }
    : (HEADING_FONTS[ui.fonts.heading as keyof typeof HEADING_FONTS] ?? HEADING_FONTS.heros)
  const body = bodyUpload
    ? { family: `'${uploadFamily(bodyUpload)}', ${BODY_FONTS.atkinson.family}` }
    : (BODY_FONTS[ui.fonts.body as keyof typeof BODY_FONTS] ?? BODY_FONTS.atkinson)
  const code = codeUpload
    ? { family: `'${uploadFamily(codeUpload)}', ${CODE_FONTS['atkinson-mono'].family}` }
    : (CODE_FONTS[ui.fonts.code as keyof typeof CODE_FONTS] ?? CODE_FONTS['atkinson-mono'])
  const still = reducesMotion(ui.motion, systemReduced)
  const ms = (duration: number) => `${still ? 0 : Math.round((duration * 100) / ui.motion.speed)}ms`

  const out: Record<string, string> = {
    '--dot': dot,
    '--dot-ink': readableText(dot),
    '--new': fresh,
    '--new-ink': readableText(fresh),
    '--settings': color(ui.colors.settings, '#0a0a0a'),
    '--font-heading': heading.family,
    '--heading-weight': String(heading.weight),
    '--heading-spacing': `${heading.spacing}em`,
    '--heading-stretch': heading.stretch,
    '--font-body': body.family,
    '--font-code': code.family,
    '--text-size': `${ui.fonts.size}px`,
    '--dot-pulse': ms(ui.motion.dot_pulse.duration_ms),
  }
  for (const [key, name] of Object.entries(MOVES)) {
    const move: Motion = ui.motion[key as keyof typeof MOVES]
    out[name] = `${ms(move.duration_ms)} cubic-bezier(${move.curve.join(', ')})`
  }
  return out
}

export function applyTokens(root: HTMLElement, tokens: Record<string, string>, dark: boolean) {
  for (const [name, value] of Object.entries(tokens)) root.style.setProperty(name, value)
  root.toggleAttribute('data-dark', dark)
}
