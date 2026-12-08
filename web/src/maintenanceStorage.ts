import type { Id, MaintenanceReport } from './api.ts'

export const DISMISSED_DUPLICATES_KEY = 'blossom.maintenance.dismissed_duplicates'
export const DISMISSED_CONFLICTS_KEY = 'blossom.maintenance.dismissed_conflicts'

export function canonicalPairKey(a: Id, b: Id): string {
  return a <= b ? `${a}|${b}` : `${b}|${a}`
}

export function loadDismissedPairs(storageKey: string): Set<string> {
  try {
    const raw = localStorage.getItem(storageKey)
    if (!raw) return new Set()
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return new Set()
    return new Set(parsed.filter((x): x is string => typeof x === 'string'))
  } catch {
    return new Set()
  }
}

export function dismissPair(storageKey: string, a: Id, b: Id): Set<string> {
  const next = loadDismissedPairs(storageKey)
  next.add(canonicalPairKey(a, b))
  try {
    localStorage.setItem(storageKey, JSON.stringify([...next]))
  } catch {
    // Ignorieren, falls Storage voll oder gesperrt ist.
  }
  return next
}

export function computeMaintenanceBadgeCount(report: MaintenanceReport | null): number {
  if (!report) return 0
  const dupDismissed = loadDismissedPairs(DISMISSED_DUPLICATES_KEY)
  const conflictDismissed = loadDismissedPairs(DISMISSED_CONFLICTS_KEY)
  const hiddenDups = report.possible_duplicates.items.filter((p) =>
    dupDismissed.has(canonicalPairKey(p.a.id, p.b.id)),
  ).length
  const hiddenConflicts = report.possible_conflicts.items.filter((p) =>
    conflictDismissed.has(canonicalPairKey(p.a.id, p.b.id)),
  ).length
  return (
    Math.max(0, report.possible_duplicates.total - hiddenDups) +
    Math.max(0, report.possible_conflicts.total - hiddenConflicts)
  )
}
