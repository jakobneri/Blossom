import assert from 'node:assert/strict'
import test from 'node:test'
import {
  CENTER_CLEARANCE_FACTOR,
  RING_OVERLAP_FACTOR,
  cloudLayout,
  ringAnchors,
} from '../node_modules/.tmp/cloudLayout.mjs'

const DEFAULT_TOPICS = {
  layout: 'connections',
  spacing: 1.0,
  attraction: 1.0,
  repulsion: 1.0,
  iterations: 300,
  cloud_size_base: 15.0,
  cloud_size_per_node: 10.0,
  stretch_x: 0.8,
  stretch_y: 1.25,
  ring_max: 6,
  root: '',
}

function makeClusterNodes(counts) {
  const nodes = []
  for (const [cluster, count] of counts) {
    for (let i = 0; i < count; i++) {
      nodes.push({ id: `c${cluster}-n${i}`, degree: 1, cluster })
    }
  }
  return nodes
}

function dist(a, b) {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}

function cloudRadius(count, topics) {
  return topics.cloud_size_base + topics.cloud_size_per_node * Math.sqrt(count)
}

test('connected clouds sit closer together than unconnected clouds and respect radii', () => {
  const counts = [
    [0, 10], // Root-Wolke
    [1, 6],
    [2, 6],
    [3, 6],
    [4, 6],
    [5, 6],
  ]
  const nodes = makeClusterNodes(counts)
  const links = []
  // Viele Kanten zwischen Wolke 1 und Wolke 2.
  for (let i = 0; i < 6; i++) {
    links.push({ source: `c1-n${i}`, target: `c2-n${i}`, weight: 1.0 })
  }
  // Eine Verbindung von Root (0) zu Wolke 3.
  links.push({ source: 'c0-n0', target: 'c3-n0', weight: 1.0 })

  const at = cloudLayout(nodes, links, 0, true, DEFAULT_TOPICS)

  // Root-Wolke bleibt fest im Ursprung.
  assert.deepEqual(at.get(0), [0, 0, 0])

  // Stark verbundene Wolken (1, 2) liegen deutlich näher als unverbundene (4, 5).
  const dConnected = dist(at.get(1), at.get(2))
  const dUnconnected = dist(at.get(4), at.get(5))
  assert.ok(
    dConnected < dUnconnected,
    `expected connected (${dConnected.toFixed(1)}) < unconnected (${dUnconnected.toFixed(1)})`,
  )

  // Keine Überlappung der Wolkenradien und Abstand zur Root-Wolke eingehalten.
  const rByCluster = new Map(counts.map(([id, c]) => [id, cloudRadius(c, DEFAULT_TOPICS)]))
  const rootR = rByCluster.get(0)
  for (const [id, pos] of at) {
    if (id !== 0) {
      const minOrigin = Math.max((rootR + rByCluster.get(id)) * RING_OVERLAP_FACTOR, rootR * CENTER_CLEARANCE_FACTOR)
      assert.ok(
        dist(pos, [0, 0, 0]) >= minOrigin * DEFAULT_TOPICS.spacing - 1e-6,
        `cluster ${id} too close to root: ${dist(pos, [0, 0, 0])} < ${minOrigin}`,
      )
    }
  }
  const ids = [...at.keys()]
  for (let i = 0; i < ids.length; i++) {
    for (let j = i + 1; j < ids.length; j++) {
      const a = ids[i]
      const b = ids[j]
      const minD = (rByCluster.get(a) + rByCluster.get(b)) * RING_OVERLAP_FACTOR * DEFAULT_TOPICS.spacing
      const actual = dist(at.get(a), at.get(b))
      assert.ok(actual >= minD - 1e-6, `overlap between ${a} and ${b}: ${actual} < ${minD}`)
    }
  }
})

test('result is deterministic regardless of input order', () => {
  const counts = [
    [0, 8],
    [1, 5],
    [2, 7],
    [3, 9],
    [4, 4],
  ]
  const nodes = makeClusterNodes(counts)
  const links = [
    { source: 'c1-n0', target: 'c2-n0', weight: 0.9 },
    { source: 'c1-n1', target: 'c2-n1', weight: 0.8 },
    { source: 'c0-n0', target: 'c3-n0', weight: 0.7 },
  ]

  const first = cloudLayout(nodes, links, 0, true, DEFAULT_TOPICS)
  const second = cloudLayout([...nodes].reverse(), [...links].reverse(), 0, true, DEFAULT_TOPICS)

  for (const [id, pos] of first) {
    assert.deepEqual(second.get(id), pos)
  }
})

test('falls back to ring anchors for ring setting, < 3 clouds, or no cross-cluster links', () => {
  const nodes5 = makeClusterNodes([
    [0, 4],
    [1, 4],
    [2, 4],
    [3, 4],
    [4, 4],
  ])
  const links = [{ source: 'c1-n0', target: 'c2-n0', weight: 1.0 }]

  // Expliziter Ring-Modus entspricht exakt ringAnchors.
  const ringTopics = { ...DEFAULT_TOPICS, layout: 'ring' }
  assert.deepEqual(
    [...cloudLayout(nodes5, links, 0, true, ringTopics).entries()],
    [...ringAnchors(nodes5, 0, true, ringTopics).entries()],
  )

  // Keine Kanten zwischen Wolken -> Rückfall auf Ring.
  assert.deepEqual(
    [...cloudLayout(nodes5, [], 0, true, DEFAULT_TOPICS).entries()],
    [...ringAnchors(nodes5, 0, true, DEFAULT_TOPICS).entries()],
  )

  // Weniger als 3 Wolken -> Rückfall auf Ring.
  const nodes2 = makeClusterNodes([
    [0, 4],
    [1, 4],
  ])
  assert.deepEqual(
    [...cloudLayout(nodes2, [{ source: 'c0-n0', target: 'c1-n0', weight: 1.0 }], 0, true, DEFAULT_TOPICS).entries()],
    [...ringAnchors(nodes2, 0, true, DEFAULT_TOPICS).entries()],
  )
})
