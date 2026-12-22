import { api } from '../../api.ts'
import { ansichtVon } from './modell.ts'
import { beispielAnsicht } from './beispiel.ts'
import type { CodeAnsicht } from './typen.ts'

/** Woher die Code-Seite ihre Daten holt. Live liest den Code-Graphen, Mock die Beispieldaten. */
export interface CodeQuelle {
  /** Die Ansicht eines Graphen. Ohne `graphId` der erste, falls es nur einen gibt. */
  ansicht(graphId?: string): Promise<CodeAnsicht | null>
}

export const codeQuelleLive: CodeQuelle = {
  async ansicht(graphId) {
    const id = graphId ?? (await api.codeGraphs())[0]?.id
    if (!id) return null
    return ansichtVon(await api.codeGraph(id))
  },
}

export const codeQuelleMock: CodeQuelle = {
  ansicht: async () => beispielAnsicht,
}
