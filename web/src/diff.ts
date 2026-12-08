export type DiffKind = 'equal' | 'add' | 'remove'

export interface DiffLine {
  kind: DiffKind
  text: string
}

export interface DiffMetaField {
  label: string
  value: string
}

export interface DiffSource {
  text: string
  meta?: DiffMetaField[]
}

export type DiffBlock =
  | { type: 'line'; line: DiffLine; index: number }
  | { type: 'collapsed'; lines: DiffLine[]; startIndex: number }

export const COLLAPSE_THRESHOLD = 3

const ANCHOR_MIN_TOTAL_LINES = 128
const MYERS_MAX_D = 600

export function splitLines(text: string): string[] {
  if (text.length === 0) return []
  return text.replace(/\r\n?/g, '\n').split('\n')
}

/** Vergleicht zwei Metadaten-Listen und gibt nur geänderte Felder als Entfernt/Hinzugefügt-Zeilen zurück. */
export function diffMeta(
  oldMeta: readonly DiffMetaField[] = [],
  newMeta: readonly DiffMetaField[] = [],
): DiffLine[] {
  const oldMap = new Map(oldMeta.map((m) => [m.label, m.value]))
  const newMap = new Map(newMeta.map((m) => [m.label, m.value]))
  const labels: string[] = []
  for (const m of newMeta) {
    if (!labels.includes(m.label)) labels.push(m.label)
  }
  for (const m of oldMeta) {
    if (!labels.includes(m.label)) labels.push(m.label)
  }
  const out: DiffLine[] = []
  for (const label of labels) {
    const oldVal = oldMap.get(label) ?? ''
    const newVal = newMap.get(label) ?? ''
    if (oldVal === newVal) continue
    if (oldVal !== '') out.push({ kind: 'remove', text: `${label}: ${oldVal}` })
    if (newVal !== '') out.push({ kind: 'add', text: `${label}: ${newVal}` })
  }
  return out
}

/** Berechnet einen zeilenweisen Diff (Prefix/Suffix-Trimming + Patience-Anker + Myers O(ND)). */
export function diffLines(oldText: string, newText: string): DiffLine[] {
  if (oldText === newText) {
    return splitLines(newText).map((text) => ({ kind: 'equal', text }))
  }

  const aLines = splitLines(oldText)
  const bLines = splitLines(newText)
  if (aLines.length === 0) return bLines.map((text) => ({ kind: 'add', text }))
  if (bLines.length === 0) return aLines.map((text) => ({ kind: 'remove', text }))

  const lineToId = new Map<string, number>()
  let nextId = 0
  const intern = (lines: string[]): Int32Array => {
    const ids = new Int32Array(lines.length)
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i]
      let id = lineToId.get(line)
      if (id === undefined) {
        id = nextId++
        lineToId.set(line, id)
      }
      ids[i] = id
    }
    return ids
  }

  const aIds = intern(aLines)
  const bIds = intern(bLines)

  let prefix = 0
  const minLen = Math.min(aIds.length, bIds.length)
  while (prefix < minLen && aIds[prefix] === bIds[prefix]) {
    prefix++
  }

  let suffix = 0
  while (
    suffix < minLen - prefix &&
    aIds[aIds.length - 1 - suffix] === bIds[bIds.length - 1 - suffix]
  ) {
    suffix++
  }

  const out: DiffLine[] = []
  for (let i = 0; i < prefix; i++) {
    out.push({ kind: 'equal', text: aLines[i] })
  }

  diffSlice(
    aLines,
    bLines,
    aIds,
    bIds,
    prefix,
    aLines.length - suffix,
    prefix,
    bLines.length - suffix,
    nextId,
    out,
  )

  for (let i = aLines.length - suffix; i < aLines.length; i++) {
    out.push({ kind: 'equal', text: aLines[i] })
  }

  return out
}

/** Fasst unveränderte Blöcke mit mehr als `threshold` Zeilen zu einem einklappbaren Block zusammen. */
export function groupDiffBlocks(lines: DiffLine[], threshold = COLLAPSE_THRESHOLD): DiffBlock[] {
  const blocks: DiffBlock[] = []
  let i = 0
  while (i < lines.length) {
    if (lines[i].kind !== 'equal') {
      blocks.push({ type: 'line', line: lines[i], index: i })
      i++
      continue
    }
    const start = i
    while (i < lines.length && lines[i].kind === 'equal') {
      i++
    }
    const count = i - start
    if (count > threshold) {
      blocks.push({
        type: 'collapsed',
        lines: lines.slice(start, i),
        startIndex: start,
      })
    } else {
      for (let j = start; j < i; j++) {
        blocks.push({ type: 'line', line: lines[j], index: j })
      }
    }
  }
  return blocks
}

function diffSlice(
  aLines: string[],
  bLines: string[],
  aIds: Int32Array,
  bIds: Int32Array,
  aStart: number,
  aEnd: number,
  bStart: number,
  bEnd: number,
  vocabSize: number,
  out: DiffLine[],
): void {
  const n = aEnd - aStart
  const m = bEnd - bStart
  if (n === 0) {
    for (let j = bStart; j < bEnd; j++) out.push({ kind: 'add', text: bLines[j] })
    return
  }
  if (m === 0) {
    for (let i = aStart; i < aEnd; i++) out.push({ kind: 'remove', text: aLines[i] })
    return
  }

  if (n + m > ANCHOR_MIN_TOTAL_LINES) {
    const anchors = findPatienceAnchors(aIds, bIds, aStart, aEnd, bStart, bEnd, vocabSize)
    if (anchors.length > 0) {
      let curA = aStart
      let curB = bStart
      for (let idx = 0; idx < anchors.length; idx++) {
        const [anchorA, anchorB] = anchors[idx]
        diffTrimmedGap(aLines, bLines, aIds, bIds, curA, anchorA, curB, anchorB, out)
        out.push({ kind: 'equal', text: aLines[anchorA] })
        curA = anchorA + 1
        curB = anchorB + 1
      }
      diffTrimmedGap(aLines, bLines, aIds, bIds, curA, aEnd, curB, bEnd, out)
      return
    }
  }

  myersRange(aLines, bLines, aIds, bIds, aStart, aEnd, bStart, bEnd, out)
}

function diffTrimmedGap(
  aLines: string[],
  bLines: string[],
  aIds: Int32Array,
  bIds: Int32Array,
  aStart: number,
  aEnd: number,
  bStart: number,
  bEnd: number,
  out: DiffLine[],
): void {
  const minLen = Math.min(aEnd - aStart, bEnd - bStart)
  let prefix = 0
  while (prefix < minLen && aIds[aStart + prefix] === bIds[bStart + prefix]) {
    out.push({ kind: 'equal', text: aLines[aStart + prefix] })
    prefix++
  }

  let suffix = 0
  while (
    suffix < minLen - prefix &&
    aIds[aEnd - 1 - suffix] === bIds[bEnd - 1 - suffix]
  ) {
    suffix++
  }

  myersRange(
    aLines,
    bLines,
    aIds,
    bIds,
    aStart + prefix,
    aEnd - suffix,
    bStart + prefix,
    bEnd - suffix,
    out,
  )

  for (let i = aEnd - suffix; i < aEnd; i++) {
    out.push({ kind: 'equal', text: aLines[i] })
  }
}

/** Findet eindeutige Zeilenpaare in aufsteigender Reihenfolge (Patience-LIS) als Ankerpunkte. */
function findPatienceAnchors(
  aIds: Int32Array,
  bIds: Int32Array,
  aStart: number,
  aEnd: number,
  bStart: number,
  bEnd: number,
  vocabSize: number,
): [number, number][] {
  const countA = new Int32Array(vocabSize)
  const countB = new Int32Array(vocabSize)
  const posB = new Int32Array(vocabSize)

  for (let i = aStart; i < aEnd; i++) countA[aIds[i]]++
  for (let j = bStart; j < bEnd; j++) {
    const id = bIds[j]
    countB[id]++
    posB[id] = j
  }

  const candA: number[] = []
  const candB: number[] = []
  for (let i = aStart; i < aEnd; i++) {
    const id = aIds[i]
    if (countA[id] === 1 && countB[id] === 1) {
      candA.push(i)
      candB.push(posB[id])
    }
  }
  if (candA.length === 0) return []

  // Längste aufsteigende Teilfolge auf candB in O(K log K)
  const tailsIdx: number[] = []
  const prevCand = new Int32Array(candB.length).fill(-1)

  for (let i = 0; i < candB.length; i++) {
    const val = candB[i]
    let lo = 0
    let hi = tailsIdx.length
    while (lo < hi) {
      const mid = (lo + hi) >>> 1
      if (candB[tailsIdx[mid]] < val) lo = mid + 1
      else hi = mid
    }
    if (lo > 0) prevCand[i] = tailsIdx[lo - 1]
    if (lo === tailsIdx.length) tailsIdx.push(i)
    else tailsIdx[lo] = i
  }

  const anchors: [number, number][] = []
  let cur = tailsIdx[tailsIdx.length - 1]
  while (cur !== -1) {
    anchors.push([candA[cur], candB[cur]])
    cur = prevCand[cur]
  }
  anchors.reverse()
  return anchors
}

function myersRange(
  aLines: string[],
  bLines: string[],
  aIds: Int32Array,
  bIds: Int32Array,
  aStart: number,
  aEnd: number,
  bStart: number,
  bEnd: number,
  out: DiffLine[],
): void {
  const n = aEnd - aStart
  const m = bEnd - bStart
  if (n === 0) {
    for (let j = bStart; j < bEnd; j++) out.push({ kind: 'add', text: bLines[j] })
    return
  }
  if (m === 0) {
    for (let i = aStart; i < aEnd; i++) out.push({ kind: 'remove', text: aLines[i] })
    return
  }

  const maxD = Math.min(n + m, MYERS_MAX_D)
  const offset = maxD
  const v = new Int32Array(2 * maxD + 1)
  v[offset + 1] = 0
  const trace: Int32Array[] = []
  let solvedD = -1

  for (let d = 0; d <= maxD; d++) {
    let done = false
    for (let k = -d; k <= d; k += 2) {
      const down = k === -d || (k !== d && v[offset + k - 1] < v[offset + k + 1])
      let x = down ? v[offset + k + 1] : v[offset + k - 1] + 1
      let y = x - k
      while (x < n && y < m && aIds[aStart + x] === bIds[bStart + y]) {
        x++
        y++
      }
      v[offset + k] = x
      if (x >= n && y >= m) {
        done = true
        break
      }
    }
    trace.push(v.slice(offset - d, offset + d + 1))
    if (done) {
      solvedD = d
      break
    }
  }

  if (solvedD === -1) {
    for (let i = aStart; i < aEnd; i++) out.push({ kind: 'remove', text: aLines[i] })
    for (let j = bStart; j < bEnd; j++) out.push({ kind: 'add', text: bLines[j] })
    return
  }

  const rev: DiffLine[] = []
  let x = n
  let y = m
  for (let d = solvedD; d > 0; d--) {
    const k = x - y
    const vPrev = trace[d - 1]
    const prevOffset = d - 1
    const down = k === -d || (k !== d && vPrev[prevOffset + k - 1] < vPrev[prevOffset + k + 1])
    const prevK = down ? k + 1 : k - 1
    const prevX = vPrev[prevOffset + prevK]
    const prevY = prevX - prevK
    const xStart = down ? prevX : prevX + 1
    const yStart = down ? prevY + 1 : prevY

    while (x > xStart && y > yStart) {
      rev.push({ kind: 'equal', text: aLines[aStart + x - 1] })
      x--
      y--
    }
    if (down) {
      rev.push({ kind: 'add', text: bLines[bStart + prevY] })
    } else {
      rev.push({ kind: 'remove', text: aLines[aStart + prevX] })
    }
    x = prevX
    y = prevY
  }

  while (x > 0 && y > 0) {
    rev.push({ kind: 'equal', text: aLines[aStart + x - 1] })
    x--
    y--
  }

  for (let i = rev.length - 1; i >= 0; i--) {
    out.push(rev[i])
  }
}
