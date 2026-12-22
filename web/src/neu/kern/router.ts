import { useSyncExternalStore } from 'react'

export const BASE = '/neu'

/** Pfad unterhalb von `/neu`, ohne führenden und abschließenden Schrägstrich. */
export function subPath(pathname: string): string {
  return pathname.replace(/^\/neu(?=\/|$)/, '').replace(/^\/+|\/+$/g, '')
}

export function navigate(path: string) {
  const target = path ? `${BASE}/${path}` : BASE
  if (target === location.pathname) return
  history.pushState(null, '', target)
  dispatchEvent(new PopStateEvent('popstate'))
}

function subscribe(onChange: () => void) {
  addEventListener('popstate', onChange)
  return () => removeEventListener('popstate', onChange)
}

export function usePath(): string {
  return useSyncExternalStore(subscribe, () => subPath(location.pathname))
}
