import { useEffect, useRef, useState } from 'react'

export default function InlineRowInput({
  initialValue,
  placeholder,
  ariaLabel,
  onCommit,
  onCancel,
}: {
  initialValue: string
  placeholder?: string
  ariaLabel: string
  onCommit: (value: string) => Promise<void> | void
  onCancel: () => void
}) {
  const [value, setValue] = useState(initialValue)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const wrapRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const submittedRef = useRef(false)

  useEffect(() => {
    const el = inputRef.current
    if (!el) return
    el.focus()
    const end = initialValue.toLowerCase().endsWith('.md') ? initialValue.length - 3 : initialValue.length
    el.setSelectionRange(0, Math.max(0, end))
  }, [initialValue])

  const submit = async () => {
    if (busy || submittedRef.current) return
    const trimmed = value.trim()
    if (!trimmed) {
      setError('Darf nicht leer sein.')
      inputRef.current?.focus()
      return
    }
    setBusy(true)
    setError('')
    try {
      await onCommit(trimmed)
      submittedRef.current = true
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setBusy(false)
      requestAnimationFrame(() => inputRef.current?.focus())
    }
  }

  return (
    <div ref={wrapRef} className="inline-edit-wrap" onClick={(e) => e.stopPropagation()}>
      <div className="inline-edit-row">
        <input
          ref={inputRef}
          type="text"
          className="inline-edit-input"
          value={value}
          placeholder={placeholder}
          aria-label={ariaLabel}
          disabled={busy}
          onChange={(e) => {
            setValue(e.target.value)
            if (error) setError('')
          }}
          onKeyDown={(e) => {
            e.stopPropagation()
            if (e.key === 'Enter') {
              e.preventDefault()
              void submit()
            } else if (e.key === 'Escape') {
              e.preventDefault()
              onCancel()
            }
          }}
          onBlur={(e) => {
            if (busy || submittedRef.current) return
            const next = e.relatedTarget as Node | null
            if (next && wrapRef.current?.contains(next)) return
            onCancel()
          }}
        />
        <button
          type="button"
          className="icon inline-edit-ok"
          aria-label="Bestätigen"
          title="Bestätigen"
          disabled={busy}
          onPointerDown={(e) => e.preventDefault()}
          onClick={() => void submit()}
        >
          ✓
        </button>
      </div>
      {error && (
        <p className="inline-edit-error" role="alert">
          {error}
        </p>
      )}
    </div>
  )
}
