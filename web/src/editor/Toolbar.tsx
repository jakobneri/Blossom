import { useEffect, useState } from 'react'
import type { FormatCommand } from './commands.ts'

interface ToolbarButton {
  id: FormatCommand
  label: string
  ariaLabel: string
  shortcut?: string
}

const BUTTONS: ToolbarButton[] = [
  { id: 'bold', label: 'B', ariaLabel: 'Fett', shortcut: 'Strg+B' },
  { id: 'italic', label: 'I', ariaLabel: 'Kursiv', shortcut: 'Strg+I' },
  { id: 'link', label: 'Link', ariaLabel: 'Link einfügen', shortcut: 'Strg+K' },
  { id: 'list', label: 'Liste', ariaLabel: 'Liste' },
  { id: 'task', label: 'Aufgabe', ariaLabel: 'Aufgabe', shortcut: 'Strg+Umschalt+X' },
  { id: 'heading', label: 'H', ariaLabel: 'Überschrift' },
  { id: 'indent', label: '→|', ariaLabel: 'Einrücken', shortcut: 'Tab' },
  { id: 'outdent', label: '|←', ariaLabel: 'Ausrücken', shortcut: 'Umschalt+Tab' },
  { id: 'undo', label: '↶', ariaLabel: 'Rückgängig', shortcut: 'Strg+Z' },
  { id: 'redo', label: '↷', ariaLabel: 'Wiederholen', shortcut: 'Strg+Y' },
]

/**
 * Mobile Formatierungsleiste über der Bildschirmtastatur (`visualViewport`).
 */
export default function EditorToolbar({
  preview,
  disabled,
  onCommand,
  onTogglePreview,
}: {
  preview: boolean
  disabled?: boolean
  onCommand: (cmd: FormatCommand) => void
  onTogglePreview: () => void
}) {
  const [kbOffset, setKbOffset] = useState(0)

  useEffect(() => {
    const vv = window.visualViewport
    if (!vv) return
    const update = () => {
      const offset = Math.max(0, Math.round(window.innerHeight - (vv.height + vv.offsetTop)))
      setKbOffset(offset)
    }
    update()
    vv.addEventListener('resize', update)
    vv.addEventListener('scroll', update)
    addEventListener('resize', update)
    return () => {
      vv.removeEventListener('resize', update)
      vv.removeEventListener('scroll', update)
      removeEventListener('resize', update)
    }
  }, [])

  return (
    <div
      className={`editor-toolbar${kbOffset > 0 ? ' kb-open' : ''}`}
      role="toolbar"
      aria-label="Formatierung"
      style={kbOffset > 0 ? { bottom: `${kbOffset}px` } : undefined}
    >
      {BUTTONS.map((btn) => (
        <button
          key={btn.id}
          type="button"
          className="editor-tb-btn"
          aria-label={btn.ariaLabel}
          title={btn.shortcut ? `${btn.ariaLabel} (${btn.shortcut})` : btn.ariaLabel}
          disabled={disabled || preview}
          onPointerDown={(e) => e.preventDefault()}
          onClick={() => onCommand(btn.id)}
        >
          {btn.label}
        </button>
      ))}
      <button
        type="button"
        className={`editor-tb-btn editor-tb-preview${preview ? ' active' : ''}`}
        aria-label="Vorschau"
        aria-pressed={preview}
        title="Schreiben / Vorschau (Strg+E)"
        onPointerDown={(e) => e.preventDefault()}
        onClick={onTogglePreview}
      >
        {preview ? 'Schreiben' : 'Vorschau'}
      </button>
    </div>
  )
}
