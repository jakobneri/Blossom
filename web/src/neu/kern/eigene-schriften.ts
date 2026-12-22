// Eigene Schriften (`upload:<id>`): Name der Familie und Laden. Ohne Vite-Importe, damit Tests es laden können.

/** `ui.fonts.*` = `upload:<id>`: die eigene Schrift. Die ID kommt vom Server, nur Zeichen einer UUID gelten (die Familie landet in CSS). */
export function uploadId(value: string): string | null {
  const id = value.startsWith('upload:') ? value.slice(7) : null
  return id !== null && /^[0-9a-f-]{8,40}$/i.test(id) ? id : null
}

/** Name der `font-family` für eine eigene Schrift. Der Anzeigename geht nie in CSS ein. */
export const uploadFamily = (id: string) => `blossom-upload-${id}`

const requested = new Map<string, Promise<void>>()

/** Lädt eine eigene Schrift (einmal je ID) und trägt sie unter `uploadFamily` ein. Schlägt es fehl, gilt die Ersatzschrift. */
export function loadUploadedFont(id: string): Promise<void> {
  let pending = requested.get(id)
  if (!pending) {
    pending = new FontFace(uploadFamily(id), `url(/api/v1/fonts/${id}/file)`).load().then(
      (face) => void document.fonts.add(face),
      () => {
        requested.delete(id)
      },
    )
    requested.set(id, pending)
  }
  return pending
}

/** Stößt das Laden aller gewählten eigenen Schriften an. */
export function loadUploadedFonts(fonts: { heading: string; body: string; code: string }): void {
  for (const value of [fonts.heading, fonts.body, fonts.code]) {
    const id = uploadId(value)
    if (id) void loadUploadedFont(id)
  }
}
