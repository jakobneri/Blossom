// Generische Einstellungsseite für Oberfläche & Editor aus `/settings/schema` sowie `blossom.toml`-Editor (ADR 0012).
import { Suspense, lazy, useMemo, useRef, useState } from 'react'
import { useI18n } from '../i18n.tsx'
import { useSettings } from '../settings.tsx'
import ThemeSwatches from '../components/ThemeSwatches.tsx'
import { DownloadIcon, RotateResetIcon, UploadIcon } from '../components/Icons.tsx'
import PreviewGraph from '../components/PreviewGraph.tsx'
import { SettingsSectionsList, isGraphSectionKey } from '../components/SettingsSections.tsx'

const TomlEditor = lazy(() => import('../editor/TomlEditor.tsx'))

export default function AppearanceSettings() {
  const {
    values,
    schema,
    version,
    toml,
    changed,
    warnings,
    pendingKeys,
    errors,
    saving,
    preview,
    reset,
    replaceToml,
  } = useSettings()

  const { t } = useI18n()
  const [tab, setTab] = useState<'controls' | 'file'>('controls')
  const [filter, setFilter] = useState('')
  const [openSections, setOpenSections] = useState<Record<string, boolean>>({ 'graph.physics': true, 'ui.colors': true, editor: true })

  const dirtySet = useMemo(() => new Set([...changed, ...pendingKeys]), [changed, pendingKeys])
  const hasNonGraphDirty = useMemo(
    () => [...dirtySet].some((k) => !isGraphSectionKey(k)),
    [dirtySet],
  )

  const resetAll = () => {
    if (!confirm(t('appearance.resetAllConfirm'))) return
    const keys = schema ? schema.sections.map((s) => s.key).filter((k) => !isGraphSectionKey(k)) : ['ui', 'editor']
    void reset(keys)
  }

  return (
    <section className="card appearance-card">
      <div className="appearance-head">
        <div>
          <h3>{t('appearance.title')}</h3>
          <p className="muted">{t('appearance.subtitle', { version })}</p>
        </div>
        <div className="tabs" role="tablist" aria-label={t('appearance.tabsAria')}>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'controls'}
            className={tab === 'controls' ? 'active' : ''}
            onClick={() => setTab('controls')}
          >
            {t('appearance.tabControls')}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'file'}
            className={tab === 'file' ? 'active' : ''}
            onClick={() => setTab('file')}
          >
            {t('appearance.tabFileFull')}
          </button>
        </div>
      </div>

      <ThemeSwatches />

      {warnings.length > 0 && (
        <div className="banner warn" role="status">
          <strong>{t('appearance.warningsHead')}</strong>
          <ul className="plain">
            {warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        </div>
      )}

      {tab === 'controls' ? (
        <div className="appearance-body">
          <div className="appearance-toolbar">
            <input
              type="search"
              placeholder={t('appearance.filterFullPlaceholder')}
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              aria-label={t('appearance.filterAria')}
            />
            <span className="save-state" aria-live="polite">
              {saving ? t('appearance.saving') : pendingKeys.length > 0 ? t('appearance.previewState') : t('appearance.savedState')}
            </span>
            <button
              type="button"
              className="icon-btn small danger"
              disabled={!hasNonGraphDirty}
              onClick={resetAll}
              aria-label={t('appearance.resetAll')}
              data-tip={t('appearance.resetAll')}
              data-tip-pos="bottom-end"
            >
              <RotateResetIcon size={14} />
            </button>
          </div>

          {errors._global && (
            <p className="banner warn" role="alert">
              {t('appearance.invalidSetting', { error: errors._global })}
            </p>
          )}

          {!schema ? (
            <p className="muted">{t('appearance.schemaLoading')}</p>
          ) : (
            <div className="appearance-layout">
              <div className="appearance-sections">
                <SettingsSectionsList
                  schema={schema}
                  values={values}
                  filter={filter}
                  sectionFilter={() => true}
                  dirtySet={dirtySet}
                  errors={errors}
                  openSections={openSections}
                  onToggleSection={(key, open) => setOpenSections((prev) => ({ ...prev, [key]: open }))}
                  onPreview={preview}
                  onReset={(keys) => void reset(keys)}
                />
              </div>
              <PreviewGraph values={values} />
            </div>
          )}
        </div>
      ) : (
        <TomlTab toml={toml} version={version} onReplace={replaceToml} />
      )}
    </section>
  )
}

function TomlTab({
  toml,
  version,
  onReplace,
}: {
  toml: string
  version: number
  onReplace: (text: string) => Promise<void>
}) {
  const { t } = useI18n()
  const [draft, setDraft] = useState(toml)
  const [syncedToml, setSyncedToml] = useState(toml)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [savedMsg, setSavedMsg] = useState('')
  const fileInputRef = useRef<HTMLInputElement>(null)

  if (toml !== syncedToml) {
    setSyncedToml(toml)
    setDraft(toml)
  }

  const saveText = async (text: string) => {
    setBusy(true)
    setError('')
    setSavedMsg('')
    try {
      await onReplace(text)
      setSavedMsg(t('appearance.savedDot'))
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  const download = () => {
    const blob = new Blob([draft], { type: 'text/plain;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = 'blossom.toml'
    a.click()
    URL.revokeObjectURL(url)
  }

  const onUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    e.target.value = ''
    if (!file) return
    const text = await file.text()
    setDraft(text)
    await saveText(text)
  }

  return (
    <div className="toml-tab">
      <div className="appearance-toolbar">
        <button
          type="button"
          className="button primary small"
          disabled={busy}
          onClick={() => void saveText(draft)}
        >
          {busy ? t('common.saving') : t('common.save')}
        </button>
        <button type="button" className="button small" onClick={download}>
          <DownloadIcon size={14} />
          <span>{t('appearance.download')}</span>
        </button>
        <button
          type="button"
          className="button small"
          disabled={busy}
          onClick={() => fileInputRef.current?.click()}
        >
          <UploadIcon size={14} />
          <span>{t('appearance.upload')}</span>
        </button>
        <input
          ref={fileInputRef}
          type="file"
          accept=".toml,text/plain"
          hidden
          onChange={(e) => void onUpload(e)}
        />
        <small className="muted">{t('appearance.versionLabel', { version })}</small>
        {savedMsg && <small className="ok">{savedMsg}</small>}
      </div>
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      <Suspense fallback={<p className="muted">{t('note.editorLoading')}</p>}>
        <TomlEditor value={draft} onChange={setDraft} />
      </Suspense>
    </div>
  )
}
