// Schriftbreiten für den Satz (satz.ts). Auch für Vorschauen in anderen Bereichen gedacht.
import { useMemo } from 'react'
import type { Measure } from './satz.ts'

/** Heading und Body sind `font-family`-Werte, z. B. aus `HEADING_FONTS` und `BODY_FONTS`. Ergebnis ist je Schriftpaar zwischengespeichert. */
export function useMeasure(heading: string, body: string): Measure {
  return useMemo(() => {
    const probe = document.createElement('span')
    probe.setAttribute('aria-hidden', 'true')
    probe.style.cssText =
      'position:absolute;visibility:hidden;white-space:pre;left:-9999px;top:0;font-size:100px;line-height:1;pointer-events:none'
    document.body.append(probe)
    const cache = new Map<string, number>()
    const measure = (key: string, css: string, value: string) => {
      const id = `${key}|${value}`
      let width = cache.get(id)
      if (width === undefined) {
        probe.style.cssText += `;${css}`
        probe.textContent = value
        width = probe.getBoundingClientRect().width
        cache.set(id, width)
      }
      return width
    }
    const headingCss = `font-family:${heading};font-weight:var(--heading-weight);font-stretch:var(--heading-stretch);letter-spacing:var(--heading-spacing)`
    const bodyCss = `font-family:${body};letter-spacing:normal;font-stretch:100%`
    return {
      name: (value) => measure('h', headingCss, value),
      body: (value, bold) => measure(bold ? 'b' : 'r', `${bodyCss};font-weight:${bold ? 700 : 500}`, value),
    }
    // Der Cache gilt je Schriftpaar; neue Schrift = neues Messgerät.
  }, [heading, body])
}

