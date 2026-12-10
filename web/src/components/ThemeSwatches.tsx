import { useI18n } from '../i18n.tsx'
import { useSettings } from '../settings.tsx'
import { THEME_PRESETS, swatchColors, type ThemePresetId } from '../theme.ts'
import { CheckIcon } from './Icons.tsx'

export default function ThemeSwatches() {
  const { themePreset, setThemePreset } = useSettings()
  const { t } = useI18n()

  const select = (id: ThemePresetId) => {
    setThemePreset(id)
  }

  return (
    <div className="theme-swatches-section">
      <div className="theme-swatches-head">
        <span className="term-section-head">{t('appearance.swatchesTitle')}</span>
        <span className="muted">{t('appearance.swatchesSub')}</span>
      </div>
      <div className="swatch-grid" role="radiogroup" aria-label={t('appearance.swatchesAria')}>
        {THEME_PRESETS.map((preset) => {
          const selected = preset.id === themePreset
          const colors = swatchColors(preset)
          const modeLabel = preset.isLight ? t('theme.light') : t('theme.dark')
          return (
            <button
              key={preset.id}
              type="button"
              role="radio"
              aria-checked={selected}
              className={`swatch-card${selected ? ' selected' : ''}`}
              data-preset={preset.id}
              data-tip={t('appearance.swatchTip', { name: preset.name, mode: modeLabel })}
              onClick={() => select(preset.id)}
            >
              <div className="swatch-bars" aria-hidden="true">
                {colors.map((col, idx) => (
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
              <span className="swatch-sub">{t(`theme.${preset.id}.sub`)}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
}
