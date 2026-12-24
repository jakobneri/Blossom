import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'

// Im Dev-Modus laufen API/MCP/OAuth auf blossomd (127.0.0.1:8081).
const backend = 'http://127.0.0.1:8081'

/** Dev-Server: `/neu` und alles darunter liefert neu.html, wie blossomd. */
const neuPage: Plugin = {
  name: 'neu-page',
  configureServer(server) {
    server.middlewares.use((req, _res, next) => {
      if (/^\/neu(\/[^.]*)?(\?|$)/.test(req.url ?? '')) req.url = '/neu.html'
      next()
    })
  },
}

export default defineConfig({
  plugins: [react(), neuPage],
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
    // Zwei Seiten: Anmeldung und Einrichtung unter / und die Oberfläche unter /neu (ADR 0026).
    rolldownOptions: { input: ['index.html', 'neu.html'] },
  },
})
