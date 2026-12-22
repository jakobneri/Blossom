// Speichern, zuordnen und zurücknehmen: ruft den Server und führt danach dorthin, wo der Eintrag liegt.
import { useCallback, useState } from 'react'
import type { AssignItem, AssignRequest, AssignResponse, Field, Suggestion, Target } from '../api-typen.ts'
import { START, type Movable, type Notice, type Route } from '../eintrag/route.ts'
import { ApiError, errorText, type NeuApi } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { splitNote, type Pick } from './ziele.ts'

interface Options {
  api: NeuApi
  fields: Field[]
  route: Route
  notice: Notice | null
  setNotice: (n: Notice | null) => void
  /** Neue Ansicht auf die jetzige. */
  open: (route: Route) => void
  /** Ersetzt die jetzige Ansicht und, wenn ein Ziel gewählt wurde, auch die davor. */
  finish: (route: Route) => void
  /** Die Zahlen der Felder haben sich geändert. */
  onChanged: () => void
}

const asTarget = (s: Suggestion): Target => (s.topic ? { topic: s.topic.id } : { field: s.field })

export function useSaving({ api, fields, route, notice, setNotice, open, finish, onChanged }: Options) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const run = useCallback(async (action: string, work: () => Promise<void>, fail: (message: string) => void) => {
    setBusy(true)
    setError(null)
    try {
      await work()
    } catch (e) {
      fail(errorText(action, e))
    } finally {
      setBusy(false)
    }
  }, [])

  /** Speichert den Text; ohne Ziel sortiert der Server ein. */
  const save = (draft: string, target?: Target) =>
    run(
      text('suche.save'),
      async () => {
        const { entry, alternatives } = await api.save({ ...splitNote(draft), target })
        onChanged()
        const place = entry.placement
        if (!place) return finish(START)
        finish({ field: place.field, topic: null, entry: null })
        setNotice({
          kind: 'saved',
          entry: { kind: entry.kind, id: entry.id, version: entry.version, title: entry.title, placement: place },
          others: alternatives,
        })
      },
      setError,
    )

  const arrived = (res: AssignResponse, leave: (route: Route) => void, next: Notice) => {
    onChanged()
    const place = res.items[0]?.placement
    const single = res.items.length === 1 ? { kind: res.items[0].kind, id: res.items[0].id } : null
    leave(place ? { field: place.field, topic: single ? null : (place.topic?.id ?? null), entry: single } : { ...START, loose: true, entry: single })
    setNotice(next)
  }

  const move = async (request: AssignRequest, leave: (route: Route) => void) => {
    const res = await api.assign(request)
    arrived(res, leave, { kind: 'moved', count: res.items.length, undo: res.undo, offer: res.rule_offer })
  }

  /** Ein Ziel ist gewählt: Entwurf speichern oder vorhandene Einträge zuordnen. */
  const choose = (pick: Pick, target: Target) => {
    if (pick.draft !== null) return save(pick.draft, target)
    return run(
      text('ziel.assign'),
      async () => {
        try {
          await move({ items: pick.items, target }, finish)
        } catch (e) {
          // Inzwischen geändert: mit dem neuen Stand genügt ein zweiter Tipp.
          if (e instanceof ApiError && e.status === 409) {
            const now = await Promise.all(pick.items.map((i) => api.entry(i.kind, i.id)))
            pick.items.forEach((item, n) => (item.version = now[n].version))
            onChanged()
          }
          throw e
        }
      },
      setError,
    )
  }

  /** In der Liste der nicht zugeordneten: Man bleibt dort und arbeitet weiter ab. */
  const assign = (items: AssignItem[]) =>
    void run(
      text('ziel.assign'),
      async () => {
        const res = await api.assign({ items })
        const places = new Set(res.items.map((i) => i.placement?.topic?.name ?? i.placement?.field))
        const next: Notice = { kind: 'moved', count: res.items.length, undo: res.undo, offer: res.rule_offer }
        if (route.entry) return arrived(res, finish, next)
        onChanged()
        setNotice({ ...next, place: places.size === 1 ? (res.items[0].placement?.topic?.name ?? fields.find((f) => f.id === res.items[0].placement?.field)?.name ?? null) : null })
      },
      failed,
    )

  const failed = (message: string) => setNotice({ kind: 'failed', message })
  const replace = (r: Route) => finish(r)

  return {
    busy,
    error,
    clearError: () => setError(null),
    save,
    choose,
    loose: {
      assign,
      choose: (entries: Movable[]) => open(pickRoute(entries, null, true)),
      move: (entries: Movable[], field: string | null) => open(pickRoute(entries, field)),
    },
    actions: {
      rather: (s: Suggestion) => {
        if (notice?.kind !== 'saved') return
        const { kind, id, version } = notice.entry
        const items = [{ kind, id, version }]
        void run(text('ziel.assign'), () => move({ items, target: asTarget(s) }, replace), failed)
      },
      elsewhere: () => {
        if (notice?.kind !== 'saved') return
        open(pickRoute([notice.entry], route.field))
      },
      undo: () => {
        if (notice?.kind !== 'moved') return
        const listed = !!route.loose && !route.entry
        void run(text('meldung.undo'), async () => arrived(await api.assign(notice.undo), listed ? () => {} : replace, { kind: 'undone' }), failed)
      },
      always: () => {
        if (notice?.kind !== 'moved' || !notice.offer) return
        const offer = notice.offer
        void run(
          text('suche.save'),
          async () => {
            await api.addRule(offer)
            onChanged()
            setNotice({ kind: 'rule', word: offer.words[0], place: notice.place })
          },
          failed,
        )
      },
    },
  }
}

/** Ansicht „Wohin mit …?“ für vorhandene Einträge. */
export function pickRoute(entries: Movable[], field: string | null, loose = false): Route {
  return {
    ...START,
    pick: {
      title: entries[0]?.title ?? '',
      draft: null,
      items: entries.map((e) => ({ kind: e.kind, id: e.id, version: e.version })),
      here: entries.flatMap((e) => (e.placement ? [{ field: e.placement.field, topic: e.placement.topic?.id ?? null }] : [])),
      field: field ?? null,
      loose,
    },
  }
}
