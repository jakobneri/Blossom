import math
cx, cy, R, ROT = 276, 226, 146, 8
def pt(a, x, y, c=None):
    c = c or (cx, cy); ca, sa = math.cos(a), math.sin(a)
    return (c[0] + x*ca - y*sa, c[1] + x*sa + y*ca)
def f(p): return f"{p[0]:.1f} {p[1]:.1f}"

# Hauptlinie: Stiel mit Blatt-Schleife, dann alle Blütenblätter in einem Zug
d = ["M 186 492 C 206 478, 222 462, 236 440"]
S = (210, 398)
# Blatt als Schleife nach links
d.append("C 206 444, 170 432, 150 404")          # Blattoberseite zur Spitze
d.append("C 186 400, 220 412, 236 440")          # Blattunterseite zurück
d.append(f"C 254 400, {cx-6} {cy+120}, {cx} {cy}")       # weiter zur Mitte
for k in range(5):
    a = math.radians(-90 + ROT + k*72)
    d.append(f"C {f(pt(a,0.30*R,-0.24*R))}, {f(pt(a,1.00*R,-0.44*R))}, {f(pt(a,0.99*R,-0.07*R))}")
    d.append(f"L {f(pt(a,0.91*R,0))}")
    d.append(f"L {f(pt(a,0.99*R,0.07*R))}")
    d.append(f"C {f(pt(a,1.00*R,0.44*R))}, {f(pt(a,0.30*R,0.24*R))}, {cx} {cy}")
main = " ".join(d)

# Blattader
leaf_vein = "M 230 436 C 208 428, 180 418, 158 406"

# Zweig mit Knospe
bud_c = (118, 462)
twig = f"M 210 474 C 184 474, 156 474, {bud_c[0]+10} {bud_c[1]+8}"
bud = (f"M {bud_c[0]+10} {bud_c[1]+8} C {bud_c[0]-14} {bud_c[1]+10}, {bud_c[0]-28} {bud_c[1]-14}, {bud_c[0]-30} {bud_c[1]-34} "
       f"C {bud_c[0]-8} {bud_c[1]-30}, {bud_c[0]+12} {bud_c[1]-12}, {bud_c[0]+10} {bud_c[1]+8} "
       f"M {bud_c[0]+4} {bud_c[1]+2} C {bud_c[0]-6} {bud_c[1]-6}, {bud_c[0]-14} {bud_c[1]-16}, {bud_c[0]-22} {bud_c[1]-28}")

# Adern in den Blütenblättern
veins = []
for k in range(5):
    a = math.radians(-90 + ROT + k*72)
    veins.append(f"M {f(pt(a,0.42*R,0))} Q {f(pt(a,0.58*R,0.04*R))}, {f(pt(a,0.70*R,0))}")
veins = " ".join(veins)

# Staubgefäße: feine Linien mit Punkten
stam, dots = [], []
for i in range(10):
    a = math.radians(-90 + ROT + 18 + i*36)
    r = (0.36 if i % 2 == 0 else 0.28) * R
    bend = 0.05*R if i % 2 else -0.05*R
    e = pt(a, r, 0); m = pt(a, r*0.55, bend)
    stam.append(f"M {cx} {cy} Q {f(m)}, {f(e)}")
    dots.append((e, 4.6 if i % 2 == 0 else 3.6))
dots.append(((cx, cy), 6.5))
# Pollen, die davonschweben
for p, s in [((388, 96), 3.2), ((412, 128), 2.2), ((430, 84), 1.8)]:
    dots.append((p, s))
stam = " ".join(stam)

def svg(mode):
    defs, bg, stroke, dotfill, glow = "", "", "#FFFFFF", "#FFFFFF", ""
    if mode in ("rose", "rose-dark"):
        defs += ('<linearGradient id="g" gradientUnits="userSpaceOnUse" x1="120" y1="490" x2="420" y2="80">'
                 '<stop offset="0" stop-color="#FFFFFF"/><stop offset="0.55" stop-color="#FBD3E0"/>'
                 '<stop offset="1" stop-color="#F28DB2"/></linearGradient>')
        stroke = dotfill = "url(#g)"
    if mode in ("dark", "rose-dark"):
        defs += ('<radialGradient id="bg" cx="0.55" cy="0.42" r="0.75"><stop offset="0" stop-color="#232634"/>'
                 '<stop offset="1" stop-color="#0D0F15"/></radialGradient>'
                 '<filter id="glow" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="5" result="b"/>'
                 '<feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter>')
        bg = '<rect width="512" height="512" rx="112" fill="url(#bg)"/>'
        glow = ' filter="url(#glow)"'
    if mode == "light":
        bg = '<rect width="512" height="512" rx="112" fill="#FFFFFF"/>'
        stroke = dotfill = "#14161C"
    circles = "".join(f'<circle cx="{p[0]:.1f}" cy="{p[1]:.1f}" r="{s}"/>' for p, s in dots)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <defs>{defs}</defs>
  {bg}
  <g{glow} fill="none" stroke="{stroke}" stroke-linecap="round" stroke-linejoin="round">
    <path d="{main}" stroke-width="6"/>
    <path d="{twig} {bud}" stroke-width="4.5"/>
    <path d="{leaf_vein}" stroke-width="2.5" opacity="0.7"/>
    <path d="{veins}" stroke-width="2.5" opacity="0.55"/>
    <path d="{stam}" stroke-width="2.2"/>
    <g fill="{dotfill}" stroke="none">{circles}</g>
  </g>
</svg>
'''
for name, mode in [("blossom-logo.svg","white"),("blossom-logo-dark.svg","dark"),("blossom-logo-light.svg","light"),
                   ("blossom-logo-rose.svg","rose"),("blossom-logo-rose-dark.svg","rose-dark")]:
    open(name,"w").write(svg(mode))
