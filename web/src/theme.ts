// Mods und Bots–inspired terminal theme presets for Blossom desktop/web UI.

export type ThemePresetId =
  | 'synth_terminal'
  | 'blossom_rose'
  | 'gruvbox_pixel'
  | 'tokyo_night'
  | 'drafting_paper'

export interface ThemePalette {
  id: ThemePresetId
  name: string
  subtitle: string
  isLight: boolean

  // Surfaces & structural lines
  bg: string
  panel: string
  surface: string
  raised: string
  hover: string
  border: string
  borderHi: string
  dot: string

  // Ink / typography
  ink: string
  inkDim: string
  inkMuted: string

  // Semantic roles (+ *_bg alpha tints)
  focus: string
  focusBg: string
  onFocus: string
  onSolid: string

  ctaBg: string
  ctaFg: string

  knowledge: string
  knowledgeBg: string

  note: string
  noteBg: string

  ok: string
  okBg: string

  code: string
  codeBg: string

  warn: string
  warnBg: string

  meta: string
  metaBg: string

  danger: string
  dangerBg: string
}

export const THEME_PRESETS: readonly ThemePalette[] = [
  {
    id: 'synth_terminal',
    name: 'SYNTH TERMINAL',
    subtitle: 'Signature Multi-Hue',
    isLight: false,
    bg: '#0c0e14',
    panel: '#11141d',
    surface: '#161b26',
    raised: '#1d2433',
    hover: '#252e42',
    border: '#273043',
    borderHi: '#3b4863',
    dot: 'rgba(165, 180, 210, 0.085)',
    ink: '#edf1f8',
    inkDim: '#a8b3c7',
    inkMuted: '#7d8aa1',
    focus: '#818cf8',
    focusBg: 'rgba(129, 140, 248, 0.13)',
    onFocus: '#0b0e17',
    onSolid: '#090b0e',
    ctaBg: '#edf1f8',
    ctaFg: '#0c0e14',
    knowledge: '#c084fc',
    knowledgeBg: 'rgba(192, 132, 252, 0.13)',
    note: '#38bdf8',
    noteBg: 'rgba(56, 189, 248, 0.13)',
    ok: '#22d37e',
    okBg: 'rgba(34, 211, 126, 0.12)',
    code: '#f97316',
    codeBg: 'rgba(249, 115, 22, 0.13)',
    warn: '#f5b731',
    warnBg: 'rgba(245, 183, 49, 0.13)',
    meta: '#e2bc7a',
    metaBg: 'rgba(226, 188, 122, 0.12)',
    danger: '#f45b69',
    dangerBg: 'rgba(244, 91, 105, 0.13)',
  },
  {
    id: 'blossom_rose',
    name: 'BLOSSOM ROSE',
    subtitle: 'Signature Rose Terminal',
    isLight: false,
    bg: '#0d0f15',
    panel: '#121520',
    surface: '#161925',
    raised: '#1e2231',
    hover: '#272c3f',
    border: '#2c3144',
    borderHi: '#424965',
    dot: 'rgba(242, 141, 178, 0.09)',
    ink: '#e8e9f0',
    inkDim: '#b4b8cb',
    inkMuted: '#888ea6',
    focus: '#f28db2',
    focusBg: 'rgba(242, 141, 178, 0.14)',
    onFocus: '#1a0b12',
    onSolid: '#0d0f15',
    ctaBg: '#f28db2',
    ctaFg: '#1a0b12',
    knowledge: '#c084fc',
    knowledgeBg: 'rgba(192, 132, 252, 0.13)',
    note: '#8fc8ff',
    noteBg: 'rgba(143, 200, 255, 0.13)',
    ok: '#8fe3b0',
    okBg: 'rgba(143, 227, 176, 0.12)',
    code: '#f2b880',
    codeBg: 'rgba(242, 184, 128, 0.13)',
    warn: '#ffd27a',
    warnBg: 'rgba(255, 210, 122, 0.13)',
    meta: '#fbd3e0',
    metaBg: 'rgba(251, 211, 224, 0.12)',
    danger: '#ff7a85',
    dangerBg: 'rgba(255, 122, 133, 0.13)',
  },
  {
    id: 'gruvbox_pixel',
    name: 'GRUVBOX PIXEL',
    subtitle: 'Warm Retro Arcade',
    isLight: false,
    bg: '#161412',
    panel: '#1d1b18',
    surface: '#25221e',
    raised: '#302b26',
    hover: '#3c3630',
    border: '#3c352e',
    borderHi: '#574d43',
    dot: 'rgba(235, 219, 178, 0.075)',
    ink: '#f2e5bc',
    inkDim: '#c7b899',
    inkMuted: '#9b8d76',
    focus: '#83a598',
    focusBg: 'rgba(131, 165, 152, 0.14)',
    onFocus: '#161412',
    onSolid: '#161412',
    ctaBg: '#f2e5bc',
    ctaFg: '#161412',
    knowledge: '#d3869b',
    knowledgeBg: 'rgba(211, 134, 155, 0.14)',
    note: '#6cb6c8',
    noteBg: 'rgba(108, 182, 200, 0.14)',
    ok: '#a9b665',
    okBg: 'rgba(169, 182, 101, 0.14)',
    code: '#fe8019',
    codeBg: 'rgba(254, 128, 25, 0.14)',
    warn: '#fabd2f',
    warnBg: 'rgba(250, 189, 47, 0.14)',
    meta: '#d8a657',
    metaBg: 'rgba(216, 166, 87, 0.13)',
    danger: '#fb4934',
    dangerBg: 'rgba(251, 73, 52, 0.14)',
  },
  {
    id: 'tokyo_night',
    name: 'TOKYO NIGHT',
    subtitle: 'Crisp Neon Dusk',
    isLight: false,
    bg: '#0e111b',
    panel: '#131724',
    surface: '#181d2e',
    raised: '#20273d',
    hover: '#29324e',
    border: '#29314a',
    borderHi: '#3e4a6e',
    dot: 'rgba(122, 162, 247, 0.085)',
    ink: '#e4ecfa',
    inkDim: '#a4b1d0',
    inkMuted: '#7a88a8',
    focus: '#7aa2f7',
    focusBg: 'rgba(122, 162, 247, 0.14)',
    onFocus: '#0b0f1a',
    onSolid: '#0b0f1a',
    ctaBg: '#7aa2f7',
    ctaFg: '#0b0f1a',
    knowledge: '#bb9af7',
    knowledgeBg: 'rgba(187, 154, 247, 0.14)',
    note: '#7dcfff',
    noteBg: 'rgba(125, 207, 255, 0.13)',
    ok: '#4fd6be',
    okBg: 'rgba(79, 214, 190, 0.13)',
    code: '#ff9e64',
    codeBg: 'rgba(255, 158, 100, 0.14)',
    warn: '#e0af68',
    warnBg: 'rgba(224, 175, 104, 0.14)',
    meta: '#cfc9c2',
    metaBg: 'rgba(207, 201, 194, 0.11)',
    danger: '#f7768e',
    dangerBg: 'rgba(247, 118, 142, 0.14)',
  },
  {
    id: 'drafting_paper',
    name: 'DRAFTING PAPER',
    subtitle: 'Clean Light Studio',
    isLight: true,
    bg: '#f3f1ea',
    panel: '#eae6dc',
    surface: '#faf8f3',
    raised: '#e4dfd3',
    hover: '#dad4c5',
    border: '#cec7b7',
    borderHi: '#aba28e',
    dot: 'rgba(23, 26, 33, 0.085)',
    ink: '#171a21',
    inkDim: '#444d5c',
    inkMuted: '#626b7b',
    focus: '#3b5bdb',
    focusBg: 'rgba(59, 91, 219, 0.11)',
    onFocus: '#faf8f3',
    onSolid: '#faf8f3',
    ctaBg: '#171a21',
    ctaFg: '#faf8f3',
    knowledge: '#8e3ce0',
    knowledgeBg: 'rgba(142, 60, 224, 0.11)',
    note: '#0284c7',
    noteBg: 'rgba(2, 132, 199, 0.11)',
    ok: '#0f8c58',
    okBg: 'rgba(15, 140, 88, 0.11)',
    code: '#d9531e',
    codeBg: 'rgba(217, 83, 30, 0.11)',
    warn: '#b06d00',
    warnBg: 'rgba(176, 109, 0, 0.12)',
    meta: '#8a6526',
    metaBg: 'rgba(138, 101, 38, 0.11)',
    danger: '#c92a38',
    dangerBg: 'rgba(201, 42, 56, 0.11)',
  },
]

export const TERMINAL_MONO_STACK =
  "'JetBrains Mono', 'Cascadia Mono', 'Fira Code', Consolas, ui-monospace, SFMono-Regular, Menlo, monospace"

const STORAGE_KEY = 'blossom.theme_preset'

export function getPalette(id: ThemePresetId): ThemePalette {
  return THEME_PRESETS.find((p) => p.id === id) ?? THEME_PRESETS[0]
}

export function loadStoredThemePreset(): ThemePresetId {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (raw && THEME_PRESETS.some((p) => p.id === raw)) {
      return raw as ThemePresetId
    }
  } catch {
    // Ignore storage access errors in private contexts.
  }
  return 'synth_terminal'
}

export function storeThemePreset(id: ThemePresetId) {
  try {
    localStorage.setItem(STORAGE_KEY, id)
  } catch {
    // Ignore storage access errors in private contexts.
  }
}

export function nextThemePreset(id: ThemePresetId): ThemePresetId {
  const idx = THEME_PRESETS.findIndex((p) => p.id === id)
  return THEME_PRESETS[(idx + 1) % THEME_PRESETS.length].id
}

export function swatchColors(p: ThemePalette): [string, string, string, string, string, string] {
  return [p.bg, p.focus, p.knowledge, p.note, p.ok, p.code]
}
