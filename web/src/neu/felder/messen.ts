// Schriftbreiten für den Satz (satz.ts). Auch für Vorschauen in anderen Bereichen gedacht.
import { useMemo } from 'react'
import type { Bearings, Measure } from './satz.ts'

/** Heading, Body und Code sind `font-family`-Werte, z. B. aus `HEADING_FONTS`, `BODY_FONTS` und `CODE_FONTS`. Ergebnis ist je Schriftwahl zwischengespeichert. */
export function useMeasure(heading: string, body: string, code = 'monospace'): Measure {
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
    const canvas = document.createElement('canvas').getContext('2d')
    const sides = new Map<string, Bearings>()
    const bearings = (value: string): Bearings => {
      if (!canvas || !value) return { left: 0, right: 0 }
      const id = `${value[0]}${value.at(-1)}`
      let found = sides.get(id)
      if (!found) {
        probe.style.cssText += `;${headingCss}`
        const css = getComputedStyle(probe)
        canvas.font = `${css.fontWeight} 100px ${heading}`
        const last = canvas.measureText(value.at(-1)!)
        found = {
          left: -canvas.measureText(value[0]).actualBoundingBoxLeft,
          right: last.width - last.actualBoundingBoxRight + (parseFloat(css.letterSpacing) || 0),
        }
        sides.set(id, found)
      }
      return found
    }
    const bodyCss = `font-family:${body};letter-spacing:normal;font-stretch:100%`
    return {
      name: (value) => measure('h', headingCss, value),
      body: (value, bold) => measure(bold ? 'b' : 'r', `${bodyCss};font-weight:${bold ? 700 : 500}`, value),
      bearings,
      code: (value) => measure('c', `font-family:${code};font-weight:500;letter-spacing:-0.03em;font-stretch:100%`, value),
    }
    // Der Cache gilt je Schriftwahl; neue Schrift = neues Messgerät.
  }, [heading, body, code])
}

