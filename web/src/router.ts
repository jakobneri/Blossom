// Minimaler History-Router: keine Abhängigkeit, Pfade wie /n/<id>, /f/<ordner>.
import { useEffect, useState } from 'react'
import { appBridge } from './embed.ts'

export type Route =
  | { page: 'folder'; path: string }
  | { page: 'note'; id: string }
  | { page: 'entity'; id: string }
  | { page: 'graph' }
  | { page: 'codes' }
  | { page: 'code'; id: string; symbol?: string }
  | { page: 'knowledge'; focus?: string }
  | { page: 'maintenance' }
  | { page: 'stats' }
  | { page: 'settings' }
  | { page: 'teams' }
  | { page: 'trash' }

export type NavState = { from?: 'codes' | 'graph' } | null

export function parse(pathname: string, search = ''): Route {
  const [, head = '', ...rest] = pathname.split('/')
  const tail = rest.map(decodeURIComponent).join('/')
  switch (head) {
    case 'n':
      return { page: 'note', id: tail }
    case 'e':
    case 'entities':
      return { page: 'entity', id: tail }
    case 'graph':
      return { page: 'graph' }
    case 'code': {
      if (!tail) return { page: 'codes' }
      const symbol = new URLSearchParams(search).get('symbol') ?? undefined
      return { page: 'code', id: tail, symbol }
    }
    case 'knowledge':
      return { page: 'knowledge', focus: new URLSearchParams(search).get('focus') ?? undefined }
    case 'maintenance':
      return { page: 'maintenance' }
    case 'stats':
      return { page: 'stats' }
    case 'settings':
      return tail === 'teams' ? { page: 'teams' } : { page: 'settings' }
    case 'trash':
      return { page: 'trash' }
    case 'f':
      return { page: 'folder', path: tail }
    default:
      return { page: 'folder', path: '' }
  }
}

export function href(r: Route): string {
  const seg = (s: string) => s.split('/').map(encodeURIComponent).join('/')
  switch (r.page) {
    case 'note':
      return `/n/${encodeURIComponent(r.id)}`
    case 'entity':
      return `/e/${encodeURIComponent(r.id)}`
    case 'graph':
      return '/graph'
    case 'codes':
      return '/code'
    case 'code':
      return r.symbol ? `/code/${encodeURIComponent(r.id)}?symbol=${encodeURIComponent(r.symbol)}` : `/code/${encodeURIComponent(r.id)}`
    case 'knowledge':
      return r.focus ? `/knowledge?focus=${encodeURIComponent(r.focus)}` : '/knowledge'
    case 'maintenance':
      return '/maintenance'
    case 'stats':
      return '/stats'
    case 'settings':
      return '/settings'
    case 'teams':
      return '/settings/teams'
    case 'trash':
      return '/trash'
    case 'folder':
      return r.path ? `/f/${seg(r.path)}` : '/'
  }
}

export function navigate(r: Route | string, state: NavState = null) {
  // In der Android-App öffnen Notiz, Wissen und Entität die native Ansicht.
  if (appBridge && typeof r !== 'string') {
    if (r.page === 'note' || r.page === 'entity') return appBridge.open(r.page, r.id)
    if (r.page === 'knowledge' && r.focus) return appBridge.open('knowledge', r.focus)
  }
  const target = typeof r === 'string' ? r : href(r)
  if (target === location.pathname + location.search) return
  history.pushState(state, '', target)
  dispatchEvent(new PopStateEvent('popstate'))
}

export function useRoute(): Route {
  const [route, setRoute] = useState(() => parse(location.pathname, location.search))
  useEffect(() => {
    const on = () => setRoute(parse(location.pathname, location.search))
    addEventListener('popstate', on)
    return () => removeEventListener('popstate', on)
  }, [])
  return route
}

export function openInNewWindow(r: Route | string) {
  const target = typeof r === 'string' ? r : href(r)
  const url = new URL(target, location.origin)
  url.searchParams.set('win', '1')
  window.open(url.toString(), '_blank', 'noopener,width=1280,height=860')
}

/** Link-Handler: normale Klicks im SPA, Strg/Cmd-Klick im neuen Tab, Shift-Klick im neuen Fenster. */
export function linkProps(r: Route, state: NavState = null) {
  const target = href(r)
  return {
    href: target,
    onClick: (e: React.MouseEvent) => {
      if (e.shiftKey && e.button === 0 && !e.metaKey && !e.ctrlKey && !e.altKey) {
        e.preventDefault()
        openInNewWindow(target)
        return
      }
      if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return
      e.preventDefault()
      navigate(target, state)
    },
  }
}
