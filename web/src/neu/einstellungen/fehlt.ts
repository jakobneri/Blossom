// Was der Server noch nicht kennt. Ältere Server haben manche Bereiche des Vertrags noch nicht (docs/neu/STATUS.md).
import { ApiError } from '../kern/api.ts'

/** Der Endpunkt fehlt: 404 ohne `error`. Ein gelöschter oder fremder Eintrag nennt dagegen `not_found`. */
export const isMissing = (error: unknown): boolean => error instanceof ApiError && error.status === 404 && !error.body.error

/** `PATCH /settings` nennt nur Schlüssel, die der Server noch nicht kennt. Andere Probleme gehen vor. */
export function onlyUnknownKeys(error: unknown): boolean {
  if (!(error instanceof ApiError) || error.status !== 422) return false
  const problems = (error.body.message ?? '').replace(/^invalid input: settings: /, '').split('; ')
  return problems.every((p) => p.endsWith(': unknown key'))
}
