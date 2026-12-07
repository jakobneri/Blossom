import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// Im Dev-Modus laufen API/MCP/OAuth auf blossomd (127.0.0.1:8081).
const backend = 'http://127.0.0.1:8081'

export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      '/api': backend,
      '/oauth': backend,
      '/.well-known': backend,
    },
  },
  build: {
    outDir: 'dist',
    sourcemap: false,
    // three.js (Graph) und CodeMirror (Editor) sind groß, werden aber erst bei Bedarf geladen.
    chunkSizeWarningLimit: 1600,
  },
})
