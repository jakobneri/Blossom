import { Suspense, useCallback, useEffect, useMemo, useState, useSyncExternalStore } from 'react'
import type { UiConfig } from './api-typen.ts'
import { ApiError, createApi, errorText, type NeuApi } from './kern/api.ts'
import { Context } from './kern/kontext.ts'
import { BASE, usePath } from './kern/router.ts'
import { loadUploadedFonts } from './kern/eigene-schriften.ts'
import { applyTokens, cssTokens } from './kern/tokens.ts'
import { isDark, isEvening } from './kern/zeit.ts'
import { findPage } from './registry.ts'
import { text } from './texte/index.ts'
import { useBereich } from './kern/bereich.ts'
import Bereichsanzeige from './teams/Bereichsanzeige.tsx'
import ThreadsPille from './threads/Pille.tsx'

type State = { status: 'loading' } | { status: 'error'; error: unknown } | { status: 'ready'; api: NeuApi; ui: UiConfig }

export default function App() {
  const [state, setState] = useState<State>({ status: 'loading' })

  useEffect(() => {
    let active = true
    const load = async () => {
      const api = await createApi()
      await api.session()
      return { api, ui: await api.ui() }
    }
    load().then(
      (loaded) => active && setState({ status: 'ready', ...loaded }),
      (error: unknown) => active && setState({ status: 'error', error }),
    )
    return () => {
      active = false
    }
  }, [])

  if (state.status === 'loading') return <p className="message">{text('kern.loading')}</p>
  if (state.status === 'error') return <LoadError error={state.error} />
  return <Shell api={state.api} ui={state.ui} />
}

function Shell({ api, ui }: { api: NeuApi; ui: UiConfig }) {
  const now = useMinute()
  const systemDark = useMedia('(prefers-color-scheme: dark)')
  const systemReduced = useMedia('(prefers-reduced-motion: reduce)')
  const evening = isEvening(now, ui.time)
  const dark = isDark(now, ui.time, systemDark)
  const context = useMemo(() => ({ api, ui, evening, dark }), [api, ui, evening, dark])

  useEffect(() => {
    applyTokens(document.documentElement, cssTokens(ui, dark, systemReduced), dark)
    loadUploadedFonts(ui.fonts)
  }, [ui, dark, systemReduced])

  const page = findPage(usePath())
  const { id: bereich } = useBereich()
  // Beim Wechsel zurück zum Start; die Seiten werden neu aufgebaut, offene Entwürfe verfallen.
  const wechsel = useCallback(() => {
    history.replaceState(null, '', BASE)
    dispatchEvent(new PopStateEvent('popstate'))
  }, [])
  if (!page) return <NotFound />
  return (
    <Context value={context}>
      <Bereichsanzeige onWechsel={wechsel} />
      <ThreadsPille />
      <Suspense fallback={<p className="message">{text('kern.loading')}</p>}>
        <page.component key={bereich ?? 'persoenlich'} />
      </Suspense>
    </Context>
  )
}

function LoadError({ error }: { error: unknown }) {
  const signedOut = error instanceof ApiError && error.status === 401
  return (
    <main className="message" role="alert">
      <p>{errorText(text('kern.load'), error)}</p>
      <p>{signedOut ? <a href="/">{text('kern.sign_in')}</a> : <a href={location.href}>{text('kern.retry')}</a>}</p>
    </main>
  )
}

function NotFound() {
  return (
    <main className="message">
      <h1>{text('kern.not_found.title')}</h1>
      <p>{text('kern.not_found.text')}</p>
    </main>
  )
}

/** Aktuelle Zeit, jede Minute neu, damit Tag und Abend von selbst wechseln. */
function useMinute(): Date {
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 60_000)
    return () => clearInterval(timer)
  }, [])
  return now
}

function useMedia(query: string): boolean {
  const list = useMemo(() => matchMedia(query), [query])
  return useSyncExternalStore(
    (onChange) => {
      list.addEventListener('change', onChange)
      return () => list.removeEventListener('change', onChange)
    },
    () => list.matches,
  )
}
