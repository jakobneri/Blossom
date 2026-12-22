# Logo „Blüte“

Fünf Blütenblätter in den Feldfarben um den schwarzen Punkt. Gilt für die neue Oberfläche. Die alte Oberfläche und die ausgelieferte Android-App behalten bis zum Umstieg das rosé Kirschblüten-Logo.

## Wo was liegt

- `web/public/marke/`: Zeichen und Wortmarke (hell, dunkel), Favicon (SVG mit Hell-/Dunkel-Punkt, PNG 32, 180, 192), App-Icon. `/neu` bindet Favicon und Apple-Touch-Icon ein.
- `docs/neu/logo/`: Vorlagen für den Umstieg, noch nicht eingebaut: Android adaptiv (108 dp, Blüte in der 66-dp-Sicherheitszone), App-Icon ohne Rundung für Stores, Vorschaubild fürs Repo (1280 × 640, dunkel und hell).

## Beim Umstieg

1. `web/public/favicon.svg` und `blossom-logo.svg` durch die Dateien aus `marke/` ersetzen, `web/index.html` und die Logo-Verweise in `App.tsx` und `SetupView.tsx` anpassen (oder die alte Oberfläche fällt ohnehin weg).
2. Android: `android-vordergrund.svg` und `android-hintergrund.svg` als Vector Drawables in `mipmap-anydpi-v26/ic_launcher*.xml` einsetzen, `android-einfarbig.svg` als Themed-Icon-Vorlage, PNG-Launcher für ältere Geräte aus `app-icon-vollflaeche-512.png` rendern.
3. Repo-Vorschaubild in den GitHub-Einstellungen (Social preview) hochladen; das ist keine Datei im Repo.
4. Schrift der Wortmarke ist TeX Gyre Heros Bold als Pfad gezeichnet, der Text selbst ist nicht ersetzbar. Neuer Text braucht neue Pfade.

Farben: Privat `#f7bccb`, Gaming `#b79fff`, Netzwerk `#1fa97c`, Projekte `#ff5a36`, Arbeit `#b4c3d0`; Punkt `#0a0a0a` hell, `#f4f1ea` dunkel.
