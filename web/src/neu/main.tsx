import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './stil/schriften.css'
import './stil/tokens.css'
import './stil/basis.css'
import App from './App.tsx'
import { currentLocale } from './texte/index.ts'

document.documentElement.lang = currentLocale()

createRoot(document.getElementById('neu')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
