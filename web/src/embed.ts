// Einbettung in die Android-App (ADR 0007): Die App lädt Graph und Statistik in einer
// WebView und stellt `window.BlossomApp` bereit. Dann gilt das Bearer-Token der App
// statt des Session-Cookies, und „Öffnen“ springt in die native Ansicht.

interface BlossomAppBridge {
  /** Aktuelles Access-Token der App. */
  token(): string
  /** Objekt in der App öffnen (note, knowledge, entity). */
  open(kind: string, id: string): void
  /** Token abgelaufen: App erneuert es und lädt neu. */
  expired(): void
}

declare global {
  interface Window {
    BlossomApp?: BlossomAppBridge
  }
}

export const appBridge: BlossomAppBridge | undefined = window.BlossomApp
export const embedded = appBridge !== undefined
