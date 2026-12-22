// Sprache der Oberfläche, je Browser. Die Wahl liegt wie in der alten Oberfläche unter `blossom_locale`.
import { currentLocale, text, type Locale } from '../texte/index.ts'

export default function Sprache() {
  const locale = currentLocale()
  const choose = (next: Locale) => {
    if (next === locale) return
    try {
      localStorage.setItem('blossom_locale', next)
    } catch {
      return
    }
    location.reload()
  }
  return (
    <div className="row" data-key="language">
      <div className="row-head"><span className="label" id="l-language">{text('einstellungen.language')}</span></div>
      <div className="choice" role="radiogroup" aria-labelledby="l-language">
        {(['de', 'en'] as const).map((l) => (
          <button key={l} type="button" role="radio" aria-checked={locale === l} onClick={() => choose(l)}>{text(`einstellungen.language.${l}`)}</button>
        ))}
      </div>
      <p className="hint">{text('einstellungen.language.hint')}</p>
    </div>
  )
}
