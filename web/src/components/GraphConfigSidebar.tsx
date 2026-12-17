import { useCallback, useMemo, useRef, useState } from 'react'
import { useI18n } from '../i18n.tsx'
import { GRAPH_MODES } from '../graph/graphMode.ts'
import { useSettings } from '../settings.tsx'
import GraphPresets from './GraphPresets.tsx'
import { CloseIcon, RotateResetIcon } from './Icons.tsx'
import { SettingsSectionsList, isGraphSectionKey } from './SettingsSections.tsx'
import type { GraphMode } from '../graph/graphMode.ts'

const MODE_LABEL = { graph: 'graph.modeGraph', garden: 'graph.modeGarden', map: 'graph.modeMap' } as const

const MIN_WIDTH = 280
const MAX_WIDTH = 720
const DEFAULT_WIDTH = 360

const DEFAULT_OPEN_SECTIONS: Record<string, boolean> = { 'graph.physics': true }

export default function GraphConfigSidebar({
  open,
  onClose,
  defaultOpenSections = DEFAULT_OPEN_SECTIONS,
  viewMode,
}: {
  open: boolean
  onClose: () => void
  defaultOpenSections?: Record<string, boolean>
  /** Ansichtswechsel ganz oben (nur Hauptgraph). Außerhalb des 3D-Modus entfallen die Physik-Einstellungen. */
  viewMode?: { value: GraphMode; onChange: (m: GraphMode) => void }
}) {
  const { values, schema, changed, pendingKeys, errors, saving, preview, reset } = useSettings()
  const { t } = useI18n()
  const [width, setWidth] = useState(DEFAULT_WIDTH)
  const [filter, setFilter] = useState('')
  const [openSections, setOpenSections] = useState<Record<string, boolean>>(defaultOpenSections)
  const dragging = useRef(false)

  const dirtySet = useMemo(() => new Set([...changed, ...pendingKeys]), [changed, pendingKeys])
  const hasGraphDirty = useMemo(
    () => [...dirtySet].some((k) => isGraphSectionKey(k)),
    [dirtySet],
  )

  const startResize = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      e.preventDefault()
      dragging.current = true
      const startX = e.clientX
      const startW = width
      const onMove = (ev: PointerEvent) => {
        if (!dragging.current) return
        const next = Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, startW + (startX - ev.clientX)))
        setWidth(next)
      }
      const onUp = () => {
        dragging.current = false
        window.removeEventListener('pointermove', onMove)
        window.removeEventListener('pointerup', onUp)
      }
      window.addEventListener('pointermove', onMove)
      window.addEventListener('pointerup', onUp)
    },
    [width],
  )

  const resetGraphAll = () => {
    if (!confirm(t('graphConfig.resetAllConfirm'))) return
    const keys = schema ? schema.sections.map((s) => s.key).filter(isGraphSectionKey) : ['graph']
    void reset(keys)
  }

  if (!open) return null

  return (
    <aside className="graph-config-sidebar" style={{ width: `${width}px` }} aria-label={t('graphConfig.title')}>
      <div
        className="graph-config-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label={t('graphConfig.resizeTip')}
        title={t('graphConfig.resizeTip')}
        onPointerDown={startResize}
      />
      <header className="graph-config-head">
        <div className="graph-config-head-left">
          <span className="term-section-head">{t('graphConfig.title')}</span>
          <span className="save-state" aria-live="polite">
            {saving ? t('appearance.saving') : pendingKeys.length > 0 ? t('appearance.previewState') : t('appearance.savedState')}
          </span>
        </div>
        <div className="actions">
          <button
            type="button"
            className="icon-btn small danger"
            disabled={!hasGraphDirty}
            onClick={resetGraphAll}
            aria-label={t('graphConfig.resetAll')}
            data-tip={t('graphConfig.resetAll')}
            data-tip-pos="bottom-end"
          >
            <RotateResetIcon size={14} />
          </button>
          <button
            type="button"
            className="icon-btn small ghost"
            onClick={onClose}
            aria-label={t('graphConfig.closeTip')}
            data-tip={t('graphConfig.closeTip')}
            data-tip-pos="bottom-end"
          >
            <CloseIcon size={14} />
          </button>
        </div>
      </header>

      <div className="graph-config-body">
        {viewMode && (
          <div className="graph-mode" role="group" aria-label={t('graph.modeAria')}>
            {GRAPH_MODES.map((m) => (
              <button
                key={m}
                type="button"
                className={viewMode.value === m ? 'active' : ''}
                aria-pressed={viewMode.value === m}
                onClick={() => viewMode.onChange(m)}
              >
                {t(MODE_LABEL[m])}
              </button>
            ))}
          </div>
        )}
        {viewMode && viewMode.value !== 'graph' ? (
          <p className="muted">{t('graphConfig.modeOnly')}</p>
        ) : (
          <>
        <GraphPresets />

        <div className="graph-config-filter">
          <input
            type="search"
            placeholder={t('graphConfig.filterPlaceholder')}
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            aria-label={t('graphConfig.filterPlaceholder')}
          />
        </div>

        {errors._global && (
          <p className="banner warn" role="alert">
            {t('appearance.invalidSetting', { error: errors._global })}
          </p>
        )}

        {!schema ? (
          <p className="muted">{t('appearance.schemaLoading')}</p>
        ) : (
          <div className="appearance-sections">
            <SettingsSectionsList
              schema={schema}
              values={values}
              filter={filter}
              sectionFilter={isGraphSectionKey}
              dirtySet={dirtySet}
              errors={errors}
              openSections={openSections}
              onToggleSection={(key, isOpen) => setOpenSections((prev) => ({ ...prev, [key]: isOpen }))}
              onPreview={preview}
              onReset={(keys) => void reset(keys)}
            />
          </div>
        )}
          </>
        )}
      </div>
    </aside>
  )
}
