import type { FsUi } from './useFsUi.ts'

export default function SelectionBar({ fsUi }: { fsUi: FsUi }) {
  if (!fsUi.selectionMode) return null
  const count = fsUi.selectedItems.length

  return (
    <div className="selection-bar" role="region" aria-label="Mehrfachauswahl">
      <span className="selection-count">
        {count === 0 ? 'Elemente antippen …' : `${count} ausgewählt`}
      </span>
      <div className="selection-actions">
        <button
          type="button"
          className="button small primary"
          disabled={count === 0}
          onClick={() => fsUi.openMovePicker(fsUi.selectedItems)}
        >
          Verschieben
        </button>
        <button
          type="button"
          className="button small danger"
          disabled={count === 0}
          onClick={() => void fsUi.requestDelete(fsUi.selectedItems)}
        >
          Löschen
        </button>
        <button type="button" className="button small" onClick={fsUi.clearSelection}>
          Abbrechen
        </button>
      </div>
    </div>
  )
}
