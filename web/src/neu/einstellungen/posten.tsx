// Alle Regler, die sich allein aus einem Schlüssel ergeben. Eine Zeile je Regler: der Bereich zeigt sie
// nach `group`, die Suche findet sie über `words`. W3b trägt hier Agenten, Sichern, Pflege und Team ein.
import type { ReactNode } from 'react'
import type { Curve } from '../api-typen.ts'
import { text, type TextKey } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'
import { Choice, Clock, Color, current, Row, Slider } from './Regler.tsx'
import CurveEditor from './Kurve.tsx'
import { FontChoice, FontManager } from './Schriften.tsx'
import { BackupSetup } from './Drive.tsx'
import { BackupSchedule } from './Sichern.tsx'
import Import from './Import.tsx'
import Protokoll from './Protokoll.tsx'
import Oberflaeche from './Oberflaeche.tsx'
import Sprache from './Sprache.tsx'
import Update from './Update.tsx'

export type AreaId =
  | 'aussehen'
  | 'felder'
  | 'speichern'
  | 'suchen'
  | 'agenten'
  | 'sichern'
  | 'pflege'
  | 'team'
  | 'server'
  | 'datei'

export interface Item {
  id: string
  area: AreaId
  group: TextKey
  label: TextKey
  /** Weitere Suchwörter, klein geschrieben. */
  words: string[]
  render(c: SettingsApi): ReactNode
}

const MOVES = ['open', 'close', 'search_morph', 'release', 'drag_follow', 'grow', 'text'] as const
type Move = (typeof MOVES)[number]

const moveItem = (move: Move): Item => ({
  id: `ui.motion.${move}`,
  area: 'aussehen',
  group: 'einstellungen.group.motion',
  label: `einstellungen.motion.${move}`,
  words: ['animation', 'kurve', 'dauer', 'bewegung', 'curve'],
  render: (c) => {
    const base = `ui.motion.${move}`
    const curve = current(c, `${base}.curve`) as Curve
    const duration = Number(current(c, `${base}.duration_ms`))
    const label = text(`einstellungen.motion.${move}`)
    return (
      <div className="move" key={base}>
        <Row c={c} id={`${base}.duration_ms`} label={`einstellungen.motion.${move}`}>
          <div className="slider">
            <input
              type="range"
              aria-labelledby={`l-${base}.duration_ms`}
              min={0}
              max={3000}
              step={20}
              value={duration}
              onChange={(e) => c.set(`${base}.duration_ms`, Number(e.target.value))}
            />
            <span className="value">{duration} ms</span>
          </div>
        </Row>
        <Row c={c} id={`${base}.curve`} label="einstellungen.motion.curve" wide>
          <CurveEditor curve={curve} duration={duration} label={label} onChange={(v) => c.set(`${base}.curve`, v)} />
        </Row>
        {move === 'grow' && (
          <Slider c={c} id="ui.motion.grow.amount" label="einstellungen.motion.grow_amount" min={0} max={60} unit="%" />
        )}
      </div>
    )
  },
})

const LIGHT: [string, TextKey][] = [
  ['evening', 'einstellungen.light.evening'],
  ['never', 'einstellungen.light.never'],
  ['always', 'einstellungen.light.always'],
  ['system', 'einstellungen.light.system'],
]

export const ITEMS: Item[] = [
  {
    id: 'ui.filing.mode',
    area: 'speichern',
    group: 'einstellungen.group.filing',
    label: 'einstellungen.filing.mode',
    words: ['speichern', 'einsortieren', 'ziel', 'fragen', 'automatisch', 'zweifel'],
    render: (c) => (
      <Choice key="filing" c={c} id="ui.filing.mode" label="einstellungen.filing.mode" hint="einstellungen.filing.mode.hint"
        options={[['auto', 'einstellungen.filing.auto'], ['unsure', 'einstellungen.filing.unsure'], ['ask', 'einstellungen.filing.ask']]} />
    ),
  },
  {
    id: 'ui.filing.learn',
    area: 'speichern',
    group: 'einstellungen.group.filing',
    label: 'einstellungen.filing.learn',
    words: ['speichern', 'lernen', 'korrektur', 'regel'],
    render: (c) => (
      <Choice key="learn" c={c} id="ui.filing.learn" label="einstellungen.filing.learn" hint="einstellungen.filing.learn.hint"
        options={[[true, 'einstellungen.yes'], [false, 'einstellungen.no']]} />
    ),
  },
  {
    id: 'ui.time.dark',
    area: 'aussehen',
    group: 'einstellungen.group.light',
    label: 'einstellungen.light',
    words: ['dunkel', 'hell', 'nacht', 'dark', 'theme', 'modus'],
    render: (c) => <Choice key="dark" c={c} id="ui.time.dark" label="einstellungen.light" hint="einstellungen.light.hint" options={LIGHT as [string, TextKey][]} />,
  },
  {
    id: 'ui.time.day_from',
    area: 'aussehen',
    group: 'einstellungen.group.light',
    label: 'einstellungen.time.day_from',
    words: ['tag', 'uhrzeit', 'zeit', 'gewicht'],
    render: (c) => <Clock key="day" c={c} id="ui.time.day_from" label="einstellungen.time.day_from" />,
  },
  {
    id: 'ui.time.evening_from',
    area: 'aussehen',
    group: 'einstellungen.group.light',
    label: 'einstellungen.time.evening_from',
    words: ['abend', 'uhrzeit', 'zeit', 'gewicht'],
    render: (c) => <Clock key="evening" c={c} id="ui.time.evening_from" label="einstellungen.time.evening_from" />,
  },
  {
    id: 'ui.side',
    area: 'aussehen',
    group: 'einstellungen.group.light',
    label: 'einstellungen.side',
    words: ['punkt', 'links', 'rechts', 'handy', 'linkshänder'],
    render: (c) => (
      <Choice key="side" c={c} id="ui.side" label="einstellungen.side" hint="einstellungen.side.hint"
        options={[['right', 'einstellungen.side.right'], ['left', 'einstellungen.side.left']]} />
    ),
  },
  {
    id: 'ui.fonts.heading',
    area: 'aussehen',
    group: 'einstellungen.group.fonts',
    label: 'einstellungen.font.heading',
    words: ['schrift', 'font', 'überschrift', 'helvetica', 'heros'],
    render: (c) => (
      <FontChoice key="fh" c={c} id="ui.fonts.heading" label="einstellungen.font.heading" hint="einstellungen.font.heading.hint"
        options={[
          ['heros', 'einstellungen.font.heros'], ['helvetica', 'einstellungen.font.helvetica'], ['archivo', 'einstellungen.font.archivo'],
          ['anybody', 'einstellungen.font.anybody'], ['atkinson', 'einstellungen.font.atkinson'], ['literata', 'einstellungen.font.literata'],
        ]} />
    ),
  },
  {
    id: 'ui.fonts.body',
    area: 'aussehen',
    group: 'einstellungen.group.fonts',
    label: 'einstellungen.font.body',
    words: ['schrift', 'font', 'text', 'atkinson'],
    render: (c) => (
      <FontChoice key="fb" c={c} id="ui.fonts.body" label="einstellungen.font.body"
        options={[['atkinson', 'einstellungen.font.atkinson'], ['literata', 'einstellungen.font.literata']]} />
    ),
  },
  {
    id: 'ui.fonts.code',
    area: 'aussehen',
    group: 'einstellungen.group.fonts',
    label: 'einstellungen.font.code',
    words: ['schrift', 'font', 'code', 'befehl', 'mono'],
    render: (c) => (
      <FontChoice key="fc" c={c} id="ui.fonts.code" label="einstellungen.font.code"
        options={[['atkinson-mono', 'einstellungen.font.atkinson_mono'], ['jetbrains-mono', 'einstellungen.font.jetbrains']]} />
    ),
  },
  {
    id: 'ui.fonts.upload',
    area: 'aussehen',
    group: 'einstellungen.group.fonts',
    label: 'einstellungen.fonts.own',
    words: ['schrift', 'font', 'hochladen', 'upload', 'eigene', 'datei'],
    render: () => <FontManager key="upload" />,
  },
  {
    id: 'ui.fonts.size',
    area: 'aussehen',
    group: 'einstellungen.group.fonts',
    label: 'einstellungen.font.size',
    words: ['schrift', 'größe', 'groesse', 'size', 'zoom'],
    render: (c) => <Slider key="fs" c={c} id="ui.fonts.size" label="einstellungen.font.size" min={14} max={26} unit="px" />,
  },
  ...(['dot', 'dot_dark', 'new', 'new_dark', 'settings'] as const).map(
    (name): Item => ({
      id: `ui.colors.${name}`,
      area: 'aussehen',
      group: 'einstellungen.group.colors',
      label: `einstellungen.color.${name}`,
      words: ['farbe', 'color', 'punkt', 'neu', 'markierung'],
      render: (c) => <Color key={name} c={c} id={`ui.colors.${name}`} label={`einstellungen.color.${name}`} />,
    }),
  ),
  {
    id: 'ui.colors.calm',
    area: 'aussehen',
    group: 'einstellungen.group.colors',
    label: 'einstellungen.color.calm',
    words: ['farbe', 'ruhig', 'sättigung', 'fläche', 'calm'],
    render: (c) => <Slider key="calm" c={c} id="ui.colors.calm" label="einstellungen.color.calm" hint="einstellungen.color.calm.hint" min={0} max={100} unit="%" />,
  },
  {
    id: 'ui.motion.reduce',
    area: 'aussehen',
    group: 'einstellungen.group.motion',
    label: 'einstellungen.motion.reduce',
    words: ['bewegung', 'animation', 'reduzieren', 'barrierefrei', 'reduce'],
    render: (c) => (
      <Choice key="reduce" c={c} id="ui.motion.reduce" label="einstellungen.motion.reduce" hint="einstellungen.motion.reduce.hint"
        options={[['system', 'einstellungen.reduce.system'], ['on', 'einstellungen.reduce.on'], ['off', 'einstellungen.reduce.off']]} />
    ),
  },
  {
    id: 'ui.motion.speed',
    area: 'aussehen',
    group: 'einstellungen.group.motion',
    label: 'einstellungen.motion.speed',
    words: ['bewegung', 'animation', 'tempo', 'geschwindigkeit', 'speed'],
    render: (c) => <Slider key="speed" c={c} id="ui.motion.speed" label="einstellungen.motion.speed" hint="einstellungen.motion.speed.hint" min={25} max={400} step={5} unit="%" />,
  },
  ...MOVES.map(moveItem),
  {
    id: 'ui.motion.dot_pulse',
    area: 'aussehen',
    group: 'einstellungen.group.motion',
    label: 'einstellungen.motion.dot_pulse',
    words: ['bewegung', 'punkt', 'blinken', 'strich', 'cursor'],
    render: (c) => <Slider key="pulse" c={c} id="ui.motion.dot_pulse.duration_ms" label="einstellungen.motion.dot_pulse" hint="einstellungen.motion.dot_pulse.hint" min={0} max={3000} step={50} unit="ms" />,
  },
  {
    id: 'backup.schedule',
    area: 'sichern',
    group: 'einstellungen.backup.schedule',
    label: 'einstellungen.backup.schedule',
    words: ['backup', 'sichern', 'sicherung', 'zeitplan', 'täglich', 'wöchentlich'],
    render: (c) => <BackupSchedule key="backup" c={c} />,
  },
  {
    id: 'backup.setup',
    area: 'sichern',
    group: 'einstellungen.drive.title',
    label: 'einstellungen.drive.title',
    words: ['backup', 'sichern', 'sicherung', 'google', 'drive', 'passwort', 'password', 'verschlüsselung'],
    render: () => <BackupSetup key="setup" />,
  },
  {
    id: 'import',
    area: 'sichern',
    group: 'einstellungen.import.title',
    label: 'einstellungen.import.title',
    words: ['import', 'importieren', 'obsidian', 'markdown', 'zip', 'übernehmen', 'anderer server'],
    render: () => <Import key="import" />,
  },
  {
    id: 'update',
    area: 'server',
    group: 'einstellungen.update.title',
    label: 'einstellungen.update.title',
    words: ['update', 'aktualisieren', 'version', 'neu starten', 'upgrade'],
    render: () => <Update key="update" />,
  },
  {
    id: 'audit',
    area: 'agenten',
    group: 'einstellungen.audit.title',
    label: 'einstellungen.audit.title',
    words: ['protokoll', 'audit', 'log', 'änderungen', 'agenten', 'wer hat'],
    render: () => <Protokoll key="audit" />,
  },
  {
    id: 'language',
    area: 'aussehen',
    group: 'einstellungen.language',
    label: 'einstellungen.language',
    words: ['sprache', 'language', 'deutsch', 'english', 'englisch'],
    render: () => <Sprache key="language" />,
  },
  {
    id: 'ui.neu_enabled',
    area: 'aussehen',
    group: 'einstellungen.ui.label',
    label: 'einstellungen.ui.label',
    words: ['oberfläche', 'alt', 'alte', 'neu', 'neue', 'zurück', 'umstieg', 'interface'],
    render: (c) => <Oberflaeche key="neu_enabled" c={c} />,
  },
  {
    id: 'editor.autosave_ms',
    area: 'suchen',
    group: 'einstellungen.group.typing',
    label: 'einstellungen.editor.autosave',
    words: ['tippen', 'speichern', 'autosave', 'automatisch', 'verzögerung'],
    render: (c) => <Slider key="autosave" c={c} id="editor.autosave_ms" label="einstellungen.editor.autosave" hint="einstellungen.editor.autosave.hint" min={200} max={10000} step={100} unit="ms" />,
  },
  {
    id: 'editor.line_wrap',
    area: 'suchen',
    group: 'einstellungen.group.typing',
    label: 'einstellungen.editor.wrap',
    words: ['tippen', 'zeilenumbruch', 'umbruch', 'editor'],
    render: (c) => (
      <Choice key="wrap" c={c} id="editor.line_wrap" label="einstellungen.editor.wrap"
        options={[[true, 'einstellungen.yes'], [false, 'einstellungen.no']]} />
    ),
  },
  {
    id: 'editor.font_size',
    area: 'suchen',
    group: 'einstellungen.group.typing',
    label: 'einstellungen.editor.size',
    words: ['tippen', 'schrift', 'größe', 'editor'],
    render: (c) => <Slider key="esize" c={c} id="editor.font_size" label="einstellungen.editor.size" min={10} max={32} step={0.5} unit="px" />,
  },
]
