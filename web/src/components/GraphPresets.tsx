import { GRAPH_PRESETS, detectActiveGraphPreset, type GraphPreset } from '../graphPresets.ts'
import { useI18n } from '../i18n.tsx'
import { useSettings } from '../settings.tsx'
import { CheckIcon } from './Icons.tsx'

export default function GraphPresets() {
  const { values, preview } = useSettings()
  const { t } = useI18n()
  const activeId = detectActiveGraphPreset(values)

  const applyPreset = (preset: GraphPreset) => {
    for (const [key, val] of Object.entries(preset.settings)) {
      preview(key, val)
    }
  }

  return (
    <div className="theme-swatches-section">
      <div className="theme-swatches-head">
        <span className="term-section-head">{t('graphPreset.title')}</span>
        <span className="muted">{t('graphPreset.sub')}</span>
      </div>
      <div className="swatch-grid" role="radiogroup" aria-label={t('graphPreset.aria')}>
        {GRAPH_PRESETS.map((preset) => {
          const selected = preset.id === activeId
          return (
            <button
              key={preset.id}
              type="button"
              role="radio"
              aria-checked={selected}
              className={`swatch-card${selected ? ' selected' : ''}`}
              data-tip={t('graphPreset.tip', { name: preset.name })}
              onClick={() => applyPreset(preset)}
            >
              <div className="swatch-bars" aria-hidden="true">
                {preset.swatch.map((col, idx) => (
                  <span
                    key={idx}
                    className={idx === 0 ? 'swatch-bar-bg' : 'swatch-bar-dot'}
                    style={{ backgroundColor: col }}
                  />
                ))}
              </div>
              <div className="swatch-title-row">
                <span className="swatch-name">{preset.name}</span>
                {selected && <span className="swatch-mark"><CheckIcon size={14} /></span>}
              </div>
              <span className="swatch-sub">{t(preset.subtitleKey)}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
}
