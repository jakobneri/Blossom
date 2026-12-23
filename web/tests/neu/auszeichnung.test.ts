import assert from 'node:assert/strict'
import test from 'node:test'
import { blocksOf, plain, prefixLines, spansOf, wrapSelection } from '../../src/neu/eintrag/auszeichnung.ts'

test('blocks: headings, lists, steps and paragraphs', () => {
  const blocks = blocksOf('# Titel\nEinleitung\n## Unter\n- eins\n* zwei\n1. a\n2. b\n\n### Noch tiefer')
  assert.deepEqual(blocks, [
    { kind: 'heading', level: 1, text: 'Titel' },
    { kind: 'paragraph', text: 'Einleitung' },
    { kind: 'heading', level: 2, text: 'Unter' },
    { kind: 'bullets', items: ['eins', 'zwei'] },
    { kind: 'steps', items: ['a', 'b'] },
    { kind: 'heading', level: 2, text: 'Noch tiefer' },
  ])
})

test('spans: bold, italic, underline, code, link and nesting', () => {
  assert.deepEqual(spansOf('a **b** *c* ++d++ `e` [[f]]').map((s) => s.kind), ['text', 'bold', 'text', 'italic', 'text', 'underline', 'text', 'code', 'text', 'link'])
  assert.deepEqual(spansOf('++fett **und** unterstrichen++'), [
    { kind: 'underline', children: [{ kind: 'text', text: 'fett ' }, { kind: 'bold', children: [{ kind: 'text', text: 'und' }] }, { kind: 'text', text: ' unterstrichen' }] },
  ])
  assert.deepEqual(spansOf('2 * 3 * 4'), [{ kind: 'text', text: '2 * 3 * 4' }])
})

test('plain drops the marks', () => {
  assert.equal(plain('## Titel\n- **a** ++b++ *c* [[d]]'), 'Titel\na b c d')
})

test('wrapSelection wraps and unwraps', () => {
  const on = wrapSelection('ein Wort hier', 4, 8, '**')
  assert.equal(on.value, 'ein **Wort** hier')
  assert.deepEqual([on.start, on.end], [6, 10])
  assert.equal(wrapSelection(on.value, on.start, on.end, '**').value, 'ein Wort hier')
  const empty = wrapSelection('ab', 1, 1, '*')
  assert.equal(empty.value, 'a**b')
  assert.equal(empty.start, 2)
})

test('prefixLines toggles headings, bullets and numbers', () => {
  const h = prefixLines('Titel\nText', 2, 2, '# ')
  assert.equal(h.value, '# Titel\nText')
  assert.equal(prefixLines(h.value, 0, 0, '# ').value, 'Titel\nText')
  assert.equal(prefixLines('# Titel', 0, 0, '## ').value, '## Titel')
  const list = prefixLines('a\nb\nc', 0, 5, '- ')
  assert.equal(list.value, '- a\n- b\n- c')
  assert.equal(prefixLines(list.value, 0, list.value.length, '1. ').value, '1. a\n2. b\n3. c')
  assert.equal(prefixLines('a\nb', 0, 3, '- ').value, '- a\n- b')
})
