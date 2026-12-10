import { useEffect, useState } from 'react'
import { api, isKnowledgeExpired, type EntityDetail, type NodeRef } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { linkProps, type Route } from '../router.ts'

function routeOf(n: NodeRef): Route {
  if (n.kind === 'note') return { page: 'note', id: n.id }
  if (n.kind === 'entity') return { page: 'entity', id: n.id }
  if (n.kind === 'code') return { page: 'code', id: n.id }
  return { page: 'knowledge', focus: n.id }
}

export default function EntityView({ id }: { id: string }) {
  const { t } = useI18n()
  const [d, setD] = useState<EntityDetail | null>(null)
  const [error, setError] = useState('')
  const [showExpired, setShowExpired] = useState(false)
  useEffect(() => {
    api
      .entity(id)
      .then(setD)
      .catch((e: Error) => setError(e.message))
  }, [id])
  if (error) return <p className="error pad">{error}</p>
  if (!d) return <p className="muted pad">{t('common.loading')}</p>
  const { entity } = d
  const visibleKnowledge = d.knowledge.filter((k) => showExpired || !isKnowledgeExpired(k))
  return (
    <section className="page">
      <header className="page-head">
        <div>
          <span className="kind kind-entity">{entity.type}</span>
          <h2>{entity.name}</h2>
          {entity.aliases.length > 0 && <p className="muted">{t('entity.also', { aliases: entity.aliases.join(', ') })}</p>}
          {entity.summary && <p>{entity.summary}</p>}
        </div>
        <label className="check">
          <input type="checkbox" checked={showExpired} onChange={(e) => setShowExpired(e.target.checked)} /> {t('common.showExpired')}
        </label>
      </header>
      <div className="columns">
        <RefList title={t('entity.notes')} items={d.notes} />
        <section>
          <h4>{t('entity.knowledge')}</h4>
          {visibleKnowledge.length === 0 && <p className="muted">{t('common.none')}</p>}
          <ul className="plain">
            {visibleKnowledge.map((k) => {
              const expired = isKnowledgeExpired(k)
              return (
                <li key={k.id} className={expired ? 'entity-k-item expired' : 'entity-k-item'}>
                  <a
                    className={expired ? 'entity-k-link expired' : 'entity-k-link'}
                    {...linkProps({ page: 'knowledge', focus: k.id })}
                  >
                    {k.content}
                  </a>
                  {k.supersedes && (
                    <small className="k-supersede">
                      {t('entity.supersedes')}{' '}
                      <a {...linkProps({ page: 'knowledge', focus: k.supersedes.id })}>
                        {k.supersedes.preview}
                      </a>
                    </small>
                  )}
                  {k.superseded_by && (
                    <small className="k-supersede">
                      {t('entity.supersededBy')}{' '}
                      <a {...linkProps({ page: 'knowledge', focus: k.superseded_by.id })}>
                        {k.superseded_by.preview}
                      </a>
                    </small>
                  )}
                </li>
              )
            })}
          </ul>
        </section>
        <section>
          <h4>{t('entity.relations')}</h4>
          {d.relations.length === 0 && <p className="muted">{t('common.none')}</p>}
          <ul className="plain">
            {d.relations.map((r, i) => (
              <li key={i}>
                <small className="muted">{r.direction === 'out' ? `${r.relation} →` : `← ${r.relation}`}</small>{' '}
                <a {...linkProps(routeOf(r.node))}>{r.node.label}</a>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </section>
  )
}

function RefList({ title, items }: { title: string; items: NodeRef[] }) {
  const { t } = useI18n()
  return (
    <section>
      <h4>{title}</h4>
      {items.length === 0 && <p className="muted">{t('common.none')}</p>}
      <ul className="plain">
        {items.map((n) => (
          <li key={n.id}>
            <a {...linkProps(routeOf(n))}>{n.label}</a>
          </li>
        ))}
      </ul>
    </section>
  )
}
