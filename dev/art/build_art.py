#!/usr/bin/env python3
"""Draws the README's illustrations into assets/. Run: python3 dev/art/build_art.py  (add --check to compare only).

Every file is one self-contained SVG: system fonts, no script, no outside reference. Motion is CSS inside the
file and stops under prefers-reduced-motion; without motion each file shows its complete, final frame.
The logo's shapes are read from assets/logo.svg, so the mark is drawn in one place only.
"""
import math, pathlib, sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'assets'
N = 960  # the canvas: no text under 19 on it, so a phone shows 7 px or more
BG, PANEL, CARD, LINE = '#05071A', '#0B1130', '#101A3E', '#25315F'
BLUE, DEEP, CYAN, TEXT, MUTE, OFF = '#6FA0FF', '#3D6BE0', '#5ED0E6', '#E6ECFF', '#8FA3D6', '#5A6690'
GREEN, RED, VIOLET, AMBER = '#5EC28F', '#F0635B', '#A78BFA', '#E6B450'
SANS = "-apple-system, 'Segoe UI', Helvetica, Arial, sans-serif"
MONO = "ui-monospace, 'SF Mono', Menlo, Consolas, monospace"

EASE, SPRING = 'cubic-bezier(.16,1,.3,1)', 'cubic-bezier(.34,1.45,.55,1)'
CSS = '''
.f{stroke-linecap:round;stroke-dasharray:4 96;animation:e-flow 5s linear infinite}
@keyframes e-flow{from{stroke-dashoffset:100}to{stroke-dashoffset:0}}
'''
STILL = '@media (prefers-reduced-motion:reduce){*{animation:none!important}.f{visibility:hidden}}'

DEFS = f'''<linearGradient id="mRed" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5E0E0D"/><stop offset="0.22" stop-color="#A31C1B"/><stop offset="0.42" stop-color="#F0635B"/><stop offset="0.5" stop-color="#FFD2CC"/><stop offset="0.58" stop-color="#E0423F"/><stop offset="0.8" stop-color="#8E1716"/><stop offset="1" stop-color="#4A0B0A"/></linearGradient>
<linearGradient id="mGreen" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0E2419"/><stop offset="0.25" stop-color="#1E3A2C"/><stop offset="0.45" stop-color="#5E947A"/><stop offset="0.52" stop-color="#CFE6DA"/><stop offset="0.6" stop-color="#4F8068"/><stop offset="0.82" stop-color="#1C3528"/><stop offset="1" stop-color="#0A1A12"/></linearGradient>
<linearGradient id="mSteel" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#4B4944"/><stop offset="0.22" stop-color="#8A8780"/><stop offset="0.44" stop-color="#DAD6CD"/><stop offset="0.5" stop-color="#FFFFFF"/><stop offset="0.58" stop-color="#C9C4B9"/><stop offset="0.8" stop-color="#77736B"/><stop offset="1" stop-color="#3A3835"/></linearGradient>'''


def esc(s):
    return s.replace('&', '&amp;').replace('<', '&lt;').replace('"', '&quot;')


def t(x, y, s, size=15, w=500, fill=TEXT, anchor='start', font=SANS, sp=None, cls=None, style=None):
    extra = (f' letter-spacing="{sp}"' if sp else '') + (f' class="{cls}"' if cls else '') + (f' style="{style}"' if style else '')
    return f'<text x="{x}" y="{y}" font-family="{font}" font-size="{size}" font-weight="{w}" fill="{fill}" text-anchor="{anchor}"{extra}>{esc(s)}</text>'


def box(x, y, w, h, r=12, fill=CARD, stroke=LINE, sw=1.2, cls=None, style=None, extra=''):
    a = (f' class="{cls}"' if cls else '') + (f' style="{style}"' if style else '')
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{a}{extra}/>'


def wire(d, col=BLUE, dim=.32, flow=True, delay=0.0, sw=1.6):
    """A quiet line, and on top of it a short bright stroke that travels its length."""
    out = f'<path d="{d}" fill="none" stroke="{col}" stroke-width="{sw}" opacity="{dim}"/>'
    if flow:
        out += f'<path d="{d}" fill="none" stroke="{col}" stroke-width="{sw + .8}" pathLength="100" class="f" style="animation-delay:-{delay:.2f}s" opacity="0"><set attributeName="opacity" to="1" begin="0s"/></path>'
    return out


def logo(cx, cy, size, turn=''):
    """The mark. With turn, the class that makes its three arcs step round like a rotor."""
    s = (ASSETS / 'logo.svg').read_text(encoding='utf-8')
    body = s[s.index('<path fill="var(--signal)"'):s.rindex('</svg>')].strip()
    ring_at = body.index('<circle cx="128" cy="128" r="67.2"')
    arcs, rest = body[:ring_at], body[ring_at:]
    ring, rest = rest[:rest.index('/>') + 2], rest[rest.index('/>') + 2:]
    arcs = arcs.replace('fill="var(--signal)"', 'fill="url(#mRed)"').replace('fill="var(--forest)"', 'fill="url(#mGreen)"').replace('fill="var(--ink)"', 'fill="url(#mSteel)"')
    ring = ring.replace('var(--steel)', MUTE)
    rest = rest.replace('var(--ink)', '#F2F5FF').replace('var(--signal)', 'url(#mRed)')
    k = size / 256
    return f'<g transform="translate({cx - size / 2:.1f} {cy - size / 2:.1f}) scale({k:.4f})"><g class="{turn}" style="transform-origin:128px 128px">{arcs}</g>{ring}{rest}</g>'


def svg(name, h, body, title, desc, w=N, css=''):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" aria-labelledby="{name}-title {name}-desc">'
            f'<title id="{name}-title">{esc(title)}</title><desc id="{name}-desc">{esc(desc)}</desc>'
            f'<defs><style>{css}{STILL}</style>{DEFS if "url(#m" in body else ""}<clipPath id="clip"><rect width="{w}" height="{h}" rx="20"/></clipPath></defs>'
            f'<g clip-path="url(#clip)"><rect width="{w}" height="{h}" fill="{BG}"/>{body}</g></svg>\n')


def anim(cls, secs, *frames, ease=EASE):
    """One looping class. frames: (percent, css). A figure's plain attributes are its final frame."""
    keys = ''.join(f'{p}%{{{css}}}' for p, css in frames)
    return f'.{cls}{{animation:k-{cls} {secs}s {ease} infinite}}@keyframes k-{cls}{{{keys}}}'


def shows(cls, secs, at, dy=10, gone=6):
    """Hidden from `gone` percent, back at `at` percent, then it stays to the end of the loop."""
    off = f'opacity:0;transform:translateY({dy}px)'
    return anim(cls, secs, (0, 'opacity:1;transform:none'), (gone, 'opacity:1;transform:none'), (gone + 2, off), (at, off), (at + 4, 'opacity:1;transform:none'), (100, 'opacity:1;transform:none'), ease=SPRING)


def para(x, y, lines, size=22, w=400, fill=TEXT, lead=1.32, **kw):
    return ''.join(t(x, round(y + i * size * lead, 1), s, size, w, fill, **kw) for i, s in enumerate(lines))


def node(x, y, w, h, name, sub=None, col=LINE, mono=False, size=23):
    out = box(x, y, w, h, 12, CARD, col, 1.6) + t(x + w / 2, y + (h / 2 + 8 if not sub else h / 2 - 5), name, size, 600, anchor='middle', font=MONO if mono else SANS)
    return out + (t(x + w / 2, y + h / 2 + 23, sub, 20, 400, MUTE, 'middle') if sub else '')


def zone(x, y, w, h, label, col):
    return box(x, y, w, h, 18, PANEL, col, 1.8) + t(x + 22, y + 38, label, 24, 700, col)


def architecture():
    """One map of the whole system: who calls, the two programs, where truth lives, what is derived, which models."""
    g = [wire('M176 108 V 150', BLUE, .7, sw=2.4), wire('M480 108 V 150', BLUE, .7, delay=1.2, sw=2.4), wire('M784 108 V 150', CYAN, .7, delay=2, sw=2.4),
         wire('M240 336 V 380', BLUE, .7, delay=.8, sw=2.4), wire('M540 336 V 380', BLUE, .7, delay=2.2, sw=2.4), wire('M784 336 V 380', CYAN, .7, delay=3, sw=2.4)]
    g.append(node(36, 36, 280, 72, 'Your agents', 'over MCP') + node(340, 36, 280, 72, 'You', 'at a terminal') + node(644, 36, 280, 72, 'A scheduler', 'once a night'))
    g.append(zone(36, 150, 584, 186, 'enigma-mcp', BLUE))
    g.append(node(58, 210, 170, 100, 'Server', '27 tools') + node(243, 210, 170, 100, 'Commands', '25 of them') + node(428, 210, 170, 100, 'Librarian', 'the sweep'))
    g.append(zone(644, 150, 280, 186, 'enigma-night', CYAN) + node(666, 210, 236, 100, 'The night', 'and its steps', CYAN))
    g.append(zone(36, 380, 400, 290, 'The vault: the truth', GREEN))
    g.append(node(58, 444, 356, 90, 'Markdown notes', 'yours to edit and move', GREEN) + node(58, 554, 356, 90, 'Claude/Graph/', 'one note per entity', GREEN, True))
    g.append(zone(460, 380, 464, 290, 'State folder', CYAN) + t(902, 418, 'rebuilt from the notes', 20, 400, MUTE, 'end'))
    for i, name in enumerate(['graph.db', 'passages.db', 'manifest.json']):
        g.append(node(482, 436 + i * 54, 420, 44, name, None, CYAN, True, 21))
    g.append(box(482, 606, 420, 46, 12, CARD, MUTE, 1.6) + t(502, 636, 'switches.json', 21, 600, font=MONO) + t(884, 636, 'your settings, kept', 20, 400, MUTE, 'end'))
    g.append(zone(36, 702, 888, 164, 'Models', VIOLET))
    g.append(node(58, 758, 412, 84, 'EmbeddingGemma 2', 'on your machine, for search', VIOLET) + node(490, 758, 412, 84, 'claude or codex', 'reads new notes, if you say so', VIOLET, True, 22))
    return svg('architecture', 902, ''.join(g), 'Enigma 2.1 architecture',
               'Your agents call the server over MCP, you run commands at a terminal, and a scheduler starts the night. Two programs do the work: enigma-mcp with its server, commands and Librarian, and enigma-night with the night and its steps. The vault of Markdown notes and entity notes is the source of truth. The state folder holds what is rebuilt from it (graph.db, passages.db, manifest.json) and switches.json, your settings, which is kept and not derived. A local EmbeddingGemma 2 model embeds passages and questions; a claude or codex command reads new notes for the graph if you name one.', N, CSS)


def pulse(cls, secs, a, b, dx, dy):
    """A light that crosses from its place by (dx, dy) between a and b percent, on an arc, and is gone again."""
    mid = (a + b) / 2
    return anim(cls, secs, (0, 'opacity:0;transform:none'), (a, 'opacity:0;transform:none'), (a + .5, 'opacity:1;transform:none'),
                (b, f'opacity:1;transform:translate({dx}px,{dy}px)'), (b + 1, f'opacity:0;transform:translate({dx}px,{dy}px)'), (100, 'opacity:0'), ease='cubic-bezier(.65,0,.35,1)')


def dot(x, y, cls, col=CYAN):
    return f'<circle cx="{x}" cy="{y}" r="8" fill="{col}" class="{cls}" opacity="0"/>'


def tag(x, y, s, col=CYAN, cls=None, size=19):
    w = round(len(s) * size * .56 + 30)
    return f'<g class="{cls or ""}">' + box(x, y, w, 36, 18, BG, col, 1.4) + t(x + w / 2, y + 25, s, size, 600, col, 'middle') + '</g>', w


def hero():
    """One agent writes, another asks a week later. The words are a real run on a made-up vault."""
    L = 16
    G = 14  # the finished frame stands until here, and again from 56 percent
    turn = lambda n: f'transform:rotate({n * 120}deg)'
    css = (shows('a', L, 17, gone=G) + shows('b', L, 27, 14, G) + shows('c', L, 32, gone=G) + shows('d', L, 52, gone=G)
           + shows('w1', L, 42, 6, G) + shows('w2', L, 43, 6, G) + shows('w3', L, 44, 6, G)
           + pulse('p1', L, 19, 21.5, 44, 0) + pulse('p2', L, 24, 26.5, 0, 64) + pulse('p3', L, 35, 37, -44, 0) + pulse('p4', L, 40, 42, 0, 64)
           + pulse('p5', L, 45.5, 47.5, 0, -64) + pulse('p6', L, 50, 52, 44, 0)
           + anim('o', L, (0, turn(0)), (21.5, turn(0)), (25, turn(1)), (37, turn(1)), (40.5, turn(2)), (47.5, turn(2)), (51, turn(3)), (100, turn(3)), ease=SPRING)
           + anim('l', L, (0, 'opacity:1'), (G, 'opacity:1'), (G + 2, 'opacity:0'), (41, 'opacity:0'), (43, 'opacity:1'), (100, 'opacity:1')))
    g = [f'<path d="M346 154 H382 M578 154 H614 M480 252 V330" stroke="{LINE}" stroke-width="3"/>']
    g.append(box(36, 36, 310, 262, 18, PANEL, LINE, 1.5) + t(62, 82, 'Claude Code', 28, 700) + t(62, 112, 'on Tuesday', 20, 400, MUTE))
    g.append('<g class="a">' + para(62, 164, ['Backups go to the', 'NAS every Sunday.'], 25, 500) + '</g>' + t(62, 268, 'log_session', 19, 500, BLUE, font=MONO))
    g.append(box(614, 36, 310, 262, 18, PANEL, LINE, 1.5) + t(640, 82, 'Codex', 28, 700) + t(640, 112, 'the Monday after', 20, 400, MUTE))
    g.append('<g class="c">' + para(640, 158, ['What did we decide', 'on backups last week?'], 23, 400, MUTE) + '</g>')
    g.append('<g class="d">' + f'<rect x="640" y="214" width="5" height="60" rx="2.5" fill="{CYAN}"/>' + para(658, 236, ['Backups go to the', 'NAS every Sunday.'], 23, 600) + '</g>')
    g.append(logo(480, 154, 196, 'o'))
    g.append(box(36, 330, 888, 224, 18, PANEL, LINE, 1.5) + t(62, 372, 'Your Obsidian vault', 24, 700) + t(898, 372, 'plain Markdown files', 20, 400, MUTE, 'end'))
    g.append(box(54, 392, 852, 92, 12, CARD, 'none', 0) + '<g class="b">' + t(74, 424, 'Claude/Sessions/2026-12-22 Backups for the photo archive.md', 19.5, 500, font=MONO) + '</g>' + t(74, 463, 'found by', 20, 400, MUTE, cls='w1'))
    g.append(box(54, 392, 852, 92, 12, 'none', CYAN, 2.4, cls='l'))
    x = 164
    for cls, s in (('w1', 'words'), ('w2', 'passages'), ('w3', 'time')):
        pill, w = tag(x, 438, s, cls=cls)
        g.append(pill)
        x += w + 10
    g.append(t(74, 526, 'Projects/Photo archive.md', 19.5, 400, MUTE, font=MONO) + t(886, 526, 'Projects/Backup hardware.md', 19.5, 400, MUTE, 'end', MONO))
    g += [dot(342, 154, 'p1', BLUE), dot(480, 262, 'p2', BLUE), dot(618, 154, 'p3', BLUE), dot(480, 262, 'p4', BLUE), dot(480, 326, 'p5'), dot(574, 154, 'p6')]
    g.append(t(480, 598, 'Works with Claude Code, Codex, OpenClaw, Hermes and any other MCP client', 21, 500, MUTE, 'middle'))
    return svg('hero', 630, ''.join(g), 'One memory for all your agents',
               'On Tuesday Claude Code logs a session: backups go to the NAS every Sunday. Enigma keeps it as a Markdown note in the Obsidian vault. The Monday after, Codex asks what we decided on backups last week, and Enigma finds that note by words, passages and time. Claude Code, Codex, OpenClaw, Hermes and any other MCP client can share the vault.', N, css)


def time_search():
    """2.1: a question that names a time. The counts are the README's table, 66 questions."""
    L = 12
    cell, gap = 26, 4
    week = 7 * cell + 6 * gap
    xs = [36 + i * (week + 19) for i in range(4)]
    css = (anim('v', L, (0, 'transform:none'), (6, 'transform:none'), (9, f'transform:translateX({-2 * (week + 19)}px);opacity:0'), (14, f'transform:translateX({-2 * (week + 19)}px);opacity:1'), (22, f'transform:translateX({-(week + 19)}px)'), (30, 'transform:none'), (100, 'transform:none'), ease=SPRING)
           + shows('n', L, 32, 0))
    g = [t(36, 74, 'What did we decide on backups @?', 31, 600).replace('@', f'<tspan fill="{CYAN}" font-weight="700">last week</tspan>')]
    marks = {(0, 3), (1, 1), (1, 4), (2, 1), (2, 2)}
    for wk, x in enumerate(xs):
        for d in range(7):
            future = wk == 3 and d > 0
            cx = x + d * (cell + gap)
            g.append(box(cx, 134, cell, 46, 6, 'none' if future else CARD, LINE, 1.4))
            if (wk, d) in marks:
                g.append(f'<circle cx="{cx + cell / 2}" cy="157" r="6" fill="{MUTE}"/>')
        g.append(t(x, 212, ['7 December', '14 December', '21 December', 'today'][wk], 20, 600 if wk == 2 else 400, TEXT if wk == 2 else MUTE))
    g.append(box(xs[2] - 9, 124, week + 18, 66, 12, 'none', CYAN, 3, cls='v'))
    g.append(f'<g class="n"><circle cx="{xs[2] + 30 + 13}" cy="157" r="9" fill="{CYAN}"/><circle cx="{xs[2] + 60 + 13}" cy="157" r="9" fill="{CYAN}"/></g>')
    g.append(t(36, 278, 'Right note first, of 66 questions that name a time', 23, 600))
    for i, (name, v, col) in enumerate([('2.0.3', 30, OFF), ('2.1', 52, CYAN)]):
        y = 302 + i * 52
        g.append(t(36, y + 27, name, 22, 600, MUTE if i == 0 else TEXT))
        g.append(box(116, y, 730, 38, 8, PANEL, 'none', 0) + f'<rect x="116" y="{y}" width="{730 * v / 66:.0f}" height="38" rx="8" fill="{col}"/>')
        g.append(t(864, y + 28, str(v), 27, 700, MUTE if i == 0 else TEXT))
    return svg('time', 424, ''.join(g), 'A question that names a time',
               'The words last week in a question pick out the seven days of that week, and notes dated in it rank higher. Of 66 questions that name a time, the right note came first for 30 in version 2.0.3 and for 52 in version 2.1.', N, css)


def voice():
    """2.1: a clip written out on the machine. The sentence is made up."""
    L = 12
    words = 'So the backups go to the NAS, every Sunday.'.split()
    css = anim('h', L, (0, 'transform:translateX(888px);opacity:0'), (8, 'transform:none;opacity:0'), (10, 'transform:none;opacity:1'), (52, 'transform:translateX(888px);opacity:1'), (55, 'transform:translateX(888px);opacity:0'), (100, 'transform:translateX(888px);opacity:0'), ease='linear')
    css += anim('y', L, (0, 'clip-path:inset(0 0 0 0)'), (6, 'clip-path:inset(0 0 0 0)'), (8, 'clip-path:inset(0 100% 0 0)'), (10, 'clip-path:inset(0 100% 0 0)'), (52, 'clip-path:inset(0 0 0 0)'), (100, 'clip-path:inset(0 0 0 0)'), ease='linear')
    g, bars = [t(36, 72, 'A voice clip becomes text you can search', 31, 700)], []
    for i in range(74):
        env = .25 + .75 * abs(((i * 7) % 23) / 11.5 - 1)
        hush = .18 if i % 13 in (0, 1) else 1
        h = round(10 + 74 * env * hush)
        bars.append((36 + i * 12, 152 - h / 2, h))
    draw = lambda col: ''.join(f'<rect x="{x}" y="{y}" width="6" height="{h}" rx="3" fill="{col}"/>' for x, y, h in bars)
    g.append(draw(LINE) + f'<g class="y">{draw(CYAN)}</g>' + f'<rect x="34" y="98" width="4" height="108" rx="2" fill="{TEXT}" class="h" opacity="0"/>')
    for i in range(len(words)):
        css += anim(f'z{i}', L, (0, 'fill-opacity:1'), (6, 'fill-opacity:1'), (8, 'fill-opacity:0'), (12 + i * 4.6, 'fill-opacity:0'), (15 + i * 4.6, 'fill-opacity:1'), (100, 'fill-opacity:1'))
    g.append(t(36, 262, '@', 29, 500).replace('@', ' '.join(f'<tspan class="z{i}">{s}</tspan>' for i, s in enumerate(words))))
    g.append(t(36, 312, 'Heard by a model on your machine. No clip is sent for it.', 22, 400, MUTE) + t(924, 312, 'Off until you turn it on', 20, 400, MUTE, 'end'))
    return svg('voice', 344, ''.join(g), 'Voice clips as text',
               'A speech model on your machine listens to a voice clip and writes down what was said, so that search can find the clip as its conversation. No clip is sent anywhere for it. The part is off until you turn it on.', N, css)


def thumb(kind):
    """A small picture, 88 by 66, drawn from 0,0."""
    f = f'<rect width="88" height="66" rx="8" fill="#1A2757" stroke="{MUTE}" stroke-width="1.6"/>'
    line = lambda x, y, w, c=MUTE: f'<rect x="{x}" y="{y}" width="{w}" height="5" rx="2.5" fill="{c}"/>'
    art = {
        'card': f'<rect x="14" y="15" width="60" height="36" rx="5" fill="{DEEP}"/><rect x="14" y="22" width="60" height="7" fill="{BG}"/>' + line(20, 40, 28, TEXT),
        'login': f'<rect x="14" y="24" width="60" height="18" rx="5" fill="{BG}"/>' + ''.join(f'<circle cx="{24 + i * 10}" cy="33" r="3" fill="{TEXT}"/>' for i in range(5)),
        'hills': f'<circle cx="64" cy="20" r="7" fill="{AMBER}"/><path d="M8 58 L32 28 L48 46 L58 36 L80 58 Z" fill="{GREEN}"/>',
        'chart': ''.join(f'<rect x="{18 + i * 14}" y="{52 - h}" width="9" height="{h}" rx="2" fill="{BLUE}"/>' for i, h in enumerate([14, 22, 18, 32])),
        'house': f'<path d="M22 54 V32 L44 14 L66 32 V54 Z" fill="{VIOLET}"/><rect x="38" y="38" width="12" height="16" fill="{BG}"/>',
        'cup': f'<path d="M26 22 H56 V42 A10 10 0 0 1 46 52 H36 A10 10 0 0 1 26 42 Z" fill="{TEXT}"/><path d="M56 27 H62 A7 7 0 0 1 62 41 H56" fill="none" stroke="{TEXT}" stroke-width="4"/>',
    }
    return f + art[kind]


def pictures():
    """2.1: the check, the look, the yes. Six made-up pictures."""
    L = 14
    cols = [(36, 'Held for good', RED, ['a password, a card', 'number, some code'], ['card', 'login']),
            (339, 'Waits for you', AMBER, ['the check let it pass,', 'and it can be wrong'], ['chart', 'house']),
            (642, 'Released', GREEN, ['you looked at it', 'and said yes'], ['hills', 'cup'])]
    order = ['hills', 'card', 'cup', 'login', 'chart', 'house']
    css, g, movers = '', [t(36, 72, 'Only your yes releases a picture', 31, 700), t(36, 110, 'At night the words in each one are read, on your machine.', 22, 400, MUTE), t(924, 110, 'Off until you turn it on', 20, 400, MUTE, 'end')], []
    top = lambda k: (36 + order.index(k) * 160, 136)
    # the pictures themselves stay in the vault: what falls is each one's verdict
    g += [f'<g transform="translate({x} {y})" opacity=".32">{thumb(k)}</g>' for k in order for x, y in [top(k)]]
    for ci, (x, name, col, sub, kinds) in enumerate(cols):
        g.append(box(x, 232, 282, 222, 18, PANEL, col, 1.8) + t(x + 24, 274, name, 25, 700, col) + para(x + 24, 404, sub, 21, 400, MUTE))
        for i, k in enumerate(kinds):
            tx, ty = x + 24 + i * 108, 296
            fx, fy = top(k)
            start = f'transform:translate({fx - tx}px,{fy - ty}px)'
            cls, at = f't{ci}{i}', {'card': 23, 'login': 35, 'hills': 38, 'cup': 40, 'chart': 45, 'house': 50}[k]
            # what is released waited for the look first
            wait = [(17 + i * 12, start), (23 + i * 12, 'transform:translate(-303px,0)')] if ci == 2 else []
            rest = 'transform:translate(-303px,0)' if ci == 2 else start
            css += anim(cls, L, (0, 'transform:none;opacity:1'), (6, 'transform:none;opacity:1'), (8, 'transform:none;opacity:0'), (8.5, start + ';opacity:0'), (11, start + ';opacity:1'), *wait, (at, rest), (at + 6, 'transform:none'), (100, 'transform:none;opacity:1'), ease=SPRING)
            movers.append(f'<g transform="translate({tx} {ty})"><g class="{cls}">{thumb(k)}</g></g>')
    css += anim('k', L, (0, 'opacity:0'), (12, 'opacity:0;transform:none'), (13, 'opacity:1;transform:none'), (48, 'opacity:1;transform:translateX(904px)'), (50, 'opacity:0;transform:translateX(904px)'), (100, 'opacity:0'), ease='linear')
    g += movers + [f'<rect x="26" y="126" width="5" height="86" rx="2.5" fill="{CYAN}" class="k" opacity="0"/>']
    return svg('pictures', 486, ''.join(g), 'Pictures: held, waiting, or released by you',
               'At night Enigma reads the text in each picture on your machine. A picture with a password, a card number or code is held for good. One the check let pass waits for your look, because the check can be wrong. Only a picture you looked at and said yes to is released. The part is off until you turn it on.', N, css)


def shifts():
    """The day as a dial: the night run is a short arc on it, everything else belongs to the agents. Default times."""
    L, cx, cy, r = 18, 256, 270, 196
    at = lambda h, rr: (cx + rr * math.sin(h / 24 * 2 * math.pi), cy - rr * math.cos(h / 24 * 2 * math.pi))
    a, b, m = 3.5, 3.5 + 55 / 60, 3.5 + 95 / 60
    css = (anim('hd', L, (0, 'transform:rotate(0)'), (100, 'transform:rotate(360deg)'), ease='linear'))
    g = [f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{DEEP}" stroke-width="10"/>']
    for h in range(24):
        (x1, y1), (x2, y2) = at(h, r - 14), at(h, r - (30 if h % 6 == 0 else 22))
        g.append(f'<path d="M{x1:.1f} {y1:.1f} L{x2:.1f} {y2:.1f}" stroke="{MUTE}" stroke-width="{3 if h % 6 == 0 else 2}" stroke-linecap="round"/>')
    for h in (0, 6, 12, 18):
        x, y = at(h, r - 48)
        g.append(t(round(x, 1), round(y + 8, 1), f'{h:02d}', 21, 600, MUTE, 'middle'))
    (x1, y1), (x2, y2) = at(a, r), at(b, r)
    g.append(f'<path d="M{x1:.1f} {y1:.1f} A{r} {r} 0 0 1 {x2:.1f} {y2:.1f}" fill="none" stroke="{CYAN}" stroke-width="22" stroke-linecap="round"/>')
    mx, my = at(m, r)
    g.append(f'<circle cx="{mx:.1f}" cy="{my:.1f}" r="11" fill="{BG}" stroke="{CYAN}" stroke-width="4"/>')
    g.append(f'<g class="hd" style="transform-origin:{cx}px {cy}px"><circle cx="{cx}" cy="{cy - r}" r="9" fill="{TEXT}"/></g>')
    g.append(logo(cx, cy, 196))
    g.append(f'<path d="M{at((a + b) / 2, r + 16)[0]:.1f} {at((a + b) / 2, r + 16)[1]:.1f} L504 128" stroke="{CYAN}" stroke-width="2.4" opacity=".8"/>')
    g.append(t(520, 108, 'Once a night, at 03:30', 31, 700, CYAN) + para(520, 148, ['Snapshot, Librarian, stages,', 'then local embedding.'], 24, 400))
    g.append(f'<circle cx="531" cy="207" r="9" fill="{BG}" stroke="{CYAN}" stroke-width="4"/>' + t(554, 215, 'a check in the morning', 24, 400))
    g.append(t(520, 264, 'enigma-night', 21, 500, MUTE, font=MONO))
    g.append(t(520, 350, 'All day long', 31, 700, BLUE) + para(520, 390, ['Every agent searches, reads and', 'writes in the same vault.'], 24, 400))
    g.append(t(520, 472, 'enigma-mcp', 21, 500, MUTE, font=MONO))
    return svg('shifts', 540, ''.join(g), 'One day of Enigma, on a 24-hour dial',
               'A 24-hour dial. Once a night, at 03:30 unless you set another time, enigma-night takes a snapshot, runs the Librarian and the stages, and then embeds what changed with a model on your machine. A check follows in the morning. All day long every agent searches, reads and writes in the same vault through enigma-mcp.', N, css)


def passage():
    """A search lands on one passage of a long note. The vault, the note and the question are made up."""
    L = 11
    css = (anim('q1', L, (0, 'opacity:0'), (12, 'opacity:0'), (14, 'opacity:1'), (21, 'opacity:1'), (23, 'opacity:0'), (100, 'opacity:0'))
           + anim('q2', L, (0, 'opacity:0'), (22, 'opacity:0'), (24, 'opacity:1'), (31, 'opacity:1'), (33, 'opacity:0'), (100, 'opacity:0'))
           + shows('q3', L, 33, 0) + shows('q4', L, 40, 12))
    g = [box(36, 36, 888, 68, 34, PANEL, BLUE, 2) + t(68, 79, 'Which port did we give the media server?', 27, 500)]
    g.append(box(36, 132, 520, 352, 18, PANEL, LINE, 1.5) + t(60, 172, 'Projects/Home server.md', 21, 500, MUTE, font=MONO))
    y, slots = 194, []
    for k, n in enumerate([2, 2, 3, 2]):
        h = 16 + n * 18 if k != 2 else 88
        slots.append((y, h))
        g.append(box(56, y, 480, h, 10, CARD, LINE, 1.2))
        if k != 2:
            g += [f'<rect x="78" y="{y + 13 + r * 18}" width="{[410, 330, 380, 290][(k + r) % 4]}" height="8" rx="4" fill="{MUTE}" opacity=".35"/>' for r in range(n)]
        y += h + 12
    g += [box(56, *[slots[i][0]], 480, slots[i][1], 10, 'none', CYAN, 2, cls=c, extra=' opacity="0"') for i, c in ((0, 'q1'), (1, 'q2'))]
    sy, sh = slots[2]
    g.append(para(78, sy + 36, ['The media server is on port 8096,', 'and the old one is closed.'], 23, 500))
    g.append(f'<g class="q3">' + box(56, sy, 480, sh, 10, 'none', CYAN, 2.6) + '</g>')
    ly = sy + sh / 2
    g.append(box(604, 188, 320, 240, 18, PANEL, LINE, 1.8) + t(630, 232, 'What the agent gets', 25, 700))
    card = f'<path d="M536 {ly} H604" stroke="{CYAN}" stroke-width="2.6"/>' + box(604, 188, 320, 240, 18, 'none', CYAN, 1.8)
    for i, (a, b) in enumerate([('note', 'Home server.md'), ('anchor', 's3'), ('why', 'words, passages')]):
        g.append(t(630, 280 + i * 38, a, 21, 400, MUTE))
        card += t(712, 280 + i * 38, b, 21, 600)
    card += t(630, 402, 'and reads only that part', 21, 400, MUTE)
    g.append(f'<g class="q4">{card}</g>')
    return svg('passage', 516, ''.join(g), 'Search finds the passage, not only the note',
               'A question is matched against every passage of the notes. It lands on one passage of a long note, and the hit names the note, an anchor to that passage and the rankings that found it, so the agent reads only that part.', N, css)


def night():
    """The steps of the night, in the order they run."""
    L = 12
    steps = [('Snapshot', ''), ('Librarian', ''), ('Stages', ''), ('Embedding', ''), ('Voice clips', 'if you turn it on')]
    xs = [104 + i * 188 for i in range(5)]
    css = anim('ru', L, (0, 'transform:translateX(752px);opacity:0'), (8, 'transform:none;opacity:0'), (9, 'transform:none;opacity:1'),
               *[(9 + i * 11 + d, f'transform:translateX({188 * i}px);opacity:1') for i in range(1, 5) for d in (0, 4)], (60, 'transform:translateX(752px);opacity:0'), (100, 'transform:translateX(752px);opacity:0'), ease='cubic-bezier(.65,0,.35,1)')
    g = [f'<path d="M{xs[0]} 92 H{xs[-1]}" stroke="{LINE}" stroke-width="5"/>']
    for i, ((name, sub), x) in enumerate(zip(steps, xs)):
        off = i == 4
        css += anim(f's{i}', L, (0, 'opacity:1;transform:none'), (6, 'opacity:1;transform:none'), (8, 'opacity:0;transform:scale(.6)'), (9 + i * 11, 'opacity:0;transform:scale(.6)'), (13 + i * 11, 'opacity:1;transform:none'), (100, 'opacity:1;transform:none'), ease=SPRING)
        g.append(f'<circle cx="{x}" cy="92" r="36" fill="{PANEL}" stroke="{LINE}" stroke-width="3"/>' + t(x, 102, str(i + 1), 28, 700, MUTE, 'middle'))
        g.append(f'<g class="s{i}" style="transform-origin:{x}px 92px"><circle cx="{x}" cy="92" r="36" fill="{PANEL if off else CYAN}" stroke="{CYAN}" stroke-width="3"{" stroke-dasharray=" + chr(34) + "7 6" + chr(34) if off else ""}/>' + t(x, 102, str(i + 1), 28, 700, CYAN if off else BG, 'middle') + '</g>')
        g.append(t(x, 166, name, 25, 600, anchor='middle') + (t(x, 194, sub, 19, 400, MUTE, 'middle') if sub else ''))
    g.append(f'<circle cx="{xs[0]}" cy="92" r="45" fill="none" stroke="{TEXT}" stroke-width="3" class="ru" opacity="0"/>')
    g.append(box(36, 222, 888, 72, 16, PANEL, LINE, 1.5) + box(56, 238, 44, 40, 10, BG, LINE, 2) + '<g class="ex">' + box(56, 238, 44, 40, 10, BG, GREEN, 2) + t(78, 267, '0', 25, 700, GREEN, 'middle', MONO) + '</g>')
    css += shows('ex', L, 61, 0)
    g.append(t(118, 266, 'One exit code for the night: 0 is clean, 1 to 6 say why it is not.', 23, 500))
    return svg('night', 326, ''.join(g), 'The night, step by step',
               'The night runs five steps in order: a snapshot, the Librarian, the night stages, the embedding, and voice clips if you turn them on. It ends with one exit code: 0 is clean, and 1 to 6 say why it is not.', N, css)


ART = {'hero.svg': hero, 'time.svg': time_search, 'voice.svg': voice, 'pictures.svg': pictures, 'shifts.svg': shifts, 'passage.svg': passage, 'night.svg': night, 'architecture.svg': architecture}

if __name__ == '__main__':
    check = '--check' in sys.argv
    stale = []
    for name, draw in ART.items():
        new = draw()
        assert '<script' not in new and 'http' not in new.replace('http://www.w3.org/2000/svg', ''), f'{name}: must be self-contained'
        path = ASSETS / name
        if check:
            if not path.exists() or path.read_text(encoding='utf-8') != new:
                stale.append(name)
        else:
            path.write_text(new, encoding='utf-8')
            print(f'wrote assets/{name} ({len(new) // 1024} KB)')
    if check:
        print('assets are up to date' if not stale else 'out of date, run dev/art/build_art.py: ' + ', '.join(stale))
        sys.exit(1 if stale else 0)
