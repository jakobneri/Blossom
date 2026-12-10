import type { SettingsValues } from './api.ts'
import type { TranslationKey } from './i18n.tsx'

export type GraphPresetId =
  | 'blossom_nebula'
  | 'synth_constellation'
  | 'solar_ring'
  | 'dense_archive'
  | 'drafting_light'

export interface GraphPreset {
  id: GraphPresetId
  name: string
  subtitleKey: TranslationKey
  swatch: [string, string, string, string]
  settings: Record<string, unknown>
}

export const GRAPH_PRESETS: readonly GraphPreset[] = [
  {
    id: 'blossom_nebula',
    name: 'BLOSSOM NEBULA',
    subtitleKey: 'graphPreset.blossom_nebula.sub',
    swatch: ['#0d0f15', '#fbd3e0', '#f28db2', '#7fd6a4'],
    settings: {
      'graph.physics.gravity': 0.06,
      'graph.physics.repulsion': 25.0,
      'graph.topics.layout': 'connections',
      'graph.topics.spacing': 1.0,
      'graph.nodes.size_base': 1.6,
      'graph.nodes.size_per_degree': 0.7,
      'graph.nodes.color': '#fbd3e0',
      'graph.nodes.color_selected': '#ffffff',
      'graph.nodes.glow': 0.25,
      'graph.links.opacity': 0.18,
      'graph.links.width': 0.0,
      'graph.links.highlight_color': '#ffffff',
      'graph.clouds.enabled': true,
      'graph.clouds.puff_opacity': 0.08,
      'graph.clouds.threads': true,
      'graph.labels.enabled': true,
      'graph.labels.text_color': '#f5f7fc',
      'graph.labels.background': '#0d0f15e0',
      'graph.colors.topics': ['#f28db2', '#9d8cf2', '#5ec8d8', '#f2b880', '#7fd6a4', '#e86f8f', '#8fb8f2', '#d9a0e8'],
      'graph.colors.background': '#0d0f15',
    },
  },
  {
    id: 'synth_constellation',
    name: 'SYNTH CONSTELLATION',
    subtitleKey: 'graphPreset.synth_constellation.sub',
    swatch: ['#0c0e14', '#818cf8', '#38bdf8', '#22d37e'],
    settings: {
      'graph.physics.gravity': 0.09,
      'graph.physics.repulsion': 32.0,
      'graph.topics.layout': 'connections',
      'graph.topics.spacing': 1.15,
      'graph.nodes.size_base': 1.9,
      'graph.nodes.size_per_degree': 0.75,
      'graph.nodes.color': '#edf1f8',
      'graph.nodes.color_selected': '#38bdf8',
      'graph.nodes.glow': 0.55,
      'graph.links.opacity': 0.34,
      'graph.links.width': 0.6,
      'graph.links.highlight_color': '#38bdf8',
      'graph.clouds.enabled': false,
      'graph.clouds.puff_opacity': 0.0,
      'graph.clouds.threads': true,
      'graph.labels.enabled': true,
      'graph.labels.text_color': '#edf1f8',
      'graph.labels.background': '#0c0e14e6',
      'graph.colors.topics': ['#818cf8', '#38bdf8', '#c084fc', '#22d37e', '#f97316', '#f5b731', '#f45b69', '#e2bc7a'],
      'graph.colors.background': '#0c0e14',
    },
  },
  {
    id: 'solar_ring',
    name: 'SOLAR RING',
    subtitleKey: 'graphPreset.solar_ring.sub',
    swatch: ['#0d0f15', '#f2b880', '#5ec8d8', '#ffd9a8'],
    settings: {
      'graph.physics.gravity': 0.08,
      'graph.physics.repulsion': 22.0,
      'graph.topics.layout': 'ring',
      'graph.topics.spacing': 1.35,
      'graph.nodes.size_base': 1.8,
      'graph.nodes.size_per_degree': 0.7,
      'graph.nodes.color': '#fbd3e0',
      'graph.nodes.color_selected': '#ffffff',
      'graph.nodes.glow': 0.22,
      'graph.links.opacity': 0.15,
      'graph.links.width': 0.0,
      'graph.links.highlight_color': '#ffffff',
      'graph.clouds.enabled': true,
      'graph.clouds.puff_opacity': 0.09,
      'graph.clouds.threads': false,
      'graph.labels.enabled': true,
      'graph.labels.text_color': '#f5f7fc',
      'graph.labels.background': '#0d0f15e0',
      'graph.colors.background': '#0d0f15',
    },
  },
  {
    id: 'dense_archive',
    name: 'DENSE ARCHIVE',
    subtitleKey: 'graphPreset.dense_archive.sub',
    swatch: ['#10131c', '#8fb8f2', '#6f7387', '#7fd6a4'],
    settings: {
      'graph.physics.gravity': 0.12,
      'graph.physics.repulsion': 16.0,
      'graph.topics.layout': 'connections',
      'graph.topics.spacing': 0.85,
      'graph.nodes.size_base': 1.1,
      'graph.nodes.size_per_degree': 0.45,
      'graph.nodes.color': '#d8deec',
      'graph.nodes.color_selected': '#ffffff',
      'graph.nodes.glow': 0.14,
      'graph.links.opacity': 0.1,
      'graph.links.width': 0.0,
      'graph.links.highlight_color': '#ffffff',
      'graph.clouds.enabled': true,
      'graph.clouds.puff_opacity': 0.05,
      'graph.clouds.threads': false,
      'graph.labels.enabled': true,
      'graph.labels.text_color': '#e8ecf6',
      'graph.labels.background': '#10131ce0',
      'graph.colors.background': '#10131c',
    },
  },
  {
    id: 'drafting_light',
    name: 'DRAFTING LIGHT',
    subtitleKey: 'graphPreset.drafting_light.sub',
    swatch: ['#f4f1ea', '#1c2330', '#3b5bdb', '#1e8e5a'],
    settings: {
      'graph.physics.gravity': 0.07,
      'graph.physics.repulsion': 26.0,
      'graph.topics.layout': 'connections',
      'graph.topics.spacing': 1.05,
      'graph.nodes.size_base': 1.7,
      'graph.nodes.size_per_degree': 0.65,
      'graph.nodes.color': '#1c2330',
      'graph.nodes.color_selected': '#3b5bdb',
      'graph.nodes.glow': 0.0,
      'graph.links.opacity': 0.28,
      'graph.links.width': 0.4,
      'graph.links.highlight_color': '#3b5bdb',
      'graph.clouds.enabled': false,
      'graph.clouds.puff_opacity': 0.0,
      'graph.clouds.threads': false,
      'graph.labels.enabled': true,
      'graph.labels.text_color': '#141820',
      'graph.labels.background': '#f4f1eae6',
      'graph.colors.topics': ['#3b5bdb', '#1e8e5a', '#7048e8', '#c26b14', '#c92a2a', '#0c8599', '#5c7cfa', '#862e9c'],
      'graph.colors.background': '#f4f1ea',
    },
  },
]

export function detectActiveGraphPreset(values: SettingsValues): GraphPresetId | null {
  const g = values.graph
  for (const preset of GRAPH_PRESETS) {
    const s = preset.settings
    const matches =
      Math.abs(g.physics.gravity - Number(s['graph.physics.gravity'])) < 1e-4 &&
      g.topics.layout === s['graph.topics.layout'] &&
      Math.abs(g.topics.spacing - Number(s['graph.topics.spacing'])) < 1e-4 &&
      g.clouds.enabled === s['graph.clouds.enabled'] &&
      g.colors.background.toLowerCase() === String(s['graph.colors.background']).toLowerCase()
    if (matches) return preset.id
  }
  return null
}
