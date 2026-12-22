import type { BodyFont, CodeFont, HeadingFont } from '../api-typen.ts'
import anybody from '../schriften/anybody-lizenz.txt?url&no-inline'
import archivo from '../schriften/archivo-lizenz.txt?url&no-inline'
import atkinsonMono from '../schriften/atkinson-mono-lizenz.txt?url&no-inline'
import atkinson from '../schriften/atkinson-lizenz.txt?url&no-inline'
import heros from '../schriften/blossom-heros-lizenz.txt?url&no-inline'
import jetbrains from '../schriften/jetbrains-mono-lizenz.txt?url&no-inline'
import literata from '../schriften/literata-lizenz.txt?url&no-inline'

interface FontFace {
  name: string
  /** Wert für `font-family`. */
  family: string
}

interface HeadingFace extends FontFace {
  weight: number
  /** Laufweite in em. */
  spacing: number
  stretch: string
}

const HEROS = "'Blossom Heros', Arial, sans-serif"

export const HEADING_FONTS: Record<HeadingFont, HeadingFace> = {
  heros: { name: 'Heros', family: HEROS, weight: 700, spacing: -0.036, stretch: '100%' },
  helvetica: {
    name: 'Helvetica',
    family: `'Helvetica Neue', Helvetica, ${HEROS}`,
    weight: 700,
    spacing: -0.036,
    stretch: '100%',
  },
  archivo: { name: 'Archivo', family: `'Blossom Archivo', ${HEROS}`, weight: 700, spacing: -0.03, stretch: '100%' },
  anybody: { name: 'Anybody', family: `'Blossom Anybody', ${HEROS}`, weight: 800, spacing: -0.005, stretch: '80%' },
  atkinson: { name: 'Atkinson', family: `'Blossom Atkinson', ${HEROS}`, weight: 800, spacing: -0.03, stretch: '100%' },
  literata: { name: 'Literata', family: `'Blossom Literata', ${HEROS}`, weight: 700, spacing: -0.035, stretch: '100%' },
}

export const BODY_FONTS: Record<BodyFont, FontFace> = {
  atkinson: { name: 'Atkinson', family: "'Blossom Atkinson', system-ui, sans-serif" },
  literata: { name: 'Literata', family: "'Blossom Literata', Georgia, serif" },
}

export const CODE_FONTS: Record<CodeFont, FontFace> = {
  'atkinson-mono': { name: 'Atkinson Mono', family: "'Blossom Atkinson Mono', ui-monospace, monospace" },
  'jetbrains-mono': { name: 'JetBrains Mono', family: "'Blossom JetBrains Mono', ui-monospace, monospace" },
}

/** Lizenztexte der mitgelieferten Schriften, verlinkt in den Einstellungen. */
export const FONT_LICENSES: { name: string; url: string }[] = [
  { name: 'Blossom Heros (TeX Gyre Heros)', url: heros },
  { name: 'Atkinson Hyperlegible Next', url: atkinson },
  { name: 'Atkinson Hyperlegible Mono', url: atkinsonMono },
  { name: 'Literata', url: literata },
  { name: 'Archivo', url: archivo },
  { name: 'Anybody', url: anybody },
  { name: 'JetBrains Mono', url: jetbrains },
]
