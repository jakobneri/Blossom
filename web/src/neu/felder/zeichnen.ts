// Zeilen der Bühne als DOM. Ein Tipp wird an der Bühne abgefangen: `data-act` nennt, was er tut.
import type { Act, Row, Word } from './fluss.ts'
import type { Line } from './satz.ts'

const node = <K extends keyof HTMLElementTagNameMap>(tag: K, className = ''): HTMLElementTagNameMap[K] => {
  const el = document.createElement(tag)
  if (className) el.className = className
  return el
}

function appendParts(el: HTMLElement, parts: { t: string; hit: boolean }[]) {
  for (const part of parts) {
    if (!part.hit) {
      el.append(part.t)
      continue
    }
    const mark = node('mark')
    mark.textContent = part.t
    el.append(mark)
  }
}

function tap(act: Act): HTMLButtonElement {
  const button = node('button')
  button.type = 'button'
  button.dataset.act = JSON.stringify(act)
  return button
}

/** Zeile aus dem alten Satz (Startseite). */
export function lineNode(l: Line, width: number): HTMLElement {
  const el = l.ref ? tap({ open: l.ref }) : node('p')
  el.textContent = l.text
  el.className = l.kind === 'new' ? 'neu' : 'themen-zeile'
  place(el, l.x, l.y, !!l.right, width, l.fs, l.lh)
  return el
}

function place(el: HTMLElement, x: number, y: number, right: boolean, width: number, fs: number, lh: number) {
  if (right) el.style.right = `${(width - x).toFixed(1)}px`
  else el.style.left = `${x.toFixed(1)}px`
  el.style.top = `${y.toFixed(1)}px`
  el.style.fontSize = `${fs.toFixed(1)}px`
  el.style.lineHeight = `${lh.toFixed(1)}px`
  el.style.height = `${lh.toFixed(1)}px`
}

/** Zeile aus dem Fluss: Wörter mit derselben Wirkung stehen in einem Knopf. */
export function rowNode(row: Row, width: number): HTMLElement {
  const el = node('div', `zeile${row.p.bold ? ' fett' : ''}`)
  place(el, row.x, row.y, row.right, width, row.p.fs, row.p.lh)
  if (row.number !== undefined) {
    const number = node('b', 'nr')
    number.style.width = `${(row.p.indent ?? 0).toFixed(1)}px`
    number.textContent = String(row.number)
    el.append(number)
  }
  let run: HTMLElement | null = null
  row.words.forEach((word, i) => {
    if (i) (run && !word.act && !word.look ? run : el).append(' ')
    const last = row.cut && i === row.words.length - 1
    if (!word.act && !word.look) {
      if (!run) {
        run = row.p.act ? tap(row.p.act) : node('span')
        el.append(run)
      }
      fill(run, word)
      if (word.after && !last) run.append(word.after)
    } else {
      run = null
      const act = word.act ?? row.p.act
      const own = act ? tap(act) : node('span')
      if (word.look) own.classList.add(word.look)
      fill(own, word)
      el.append(own)
      if (word.after && !last) el.append(word.after)
    }
    if (last) (run ?? el).append(' …')
  })
  return el
}

const fill = (el: HTMLElement, word: Word) => (word.parts ? appendParts(el, word.parts) : el.append(word.t))
