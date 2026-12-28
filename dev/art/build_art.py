#!/usr/bin/env python3
"""Draws the README's illustrations into assets/. Run: python3 dev/art/build_art.py  (add --check to compare only).

Every file is one self-contained SVG: system fonts, no script, no outside reference. Motion is CSS inside the
file and stops under prefers-reduced-motion; without motion each file shows its complete, final frame.
The logo's shapes are read from assets/logo.svg, so the mark is drawn in one place only.
"""
import pathlib, sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'assets'
W = 1280
BG, PANEL, CARD, LINE = '#05071A', '#0B1130', '#101A3E', '#25315F'
BLUE, DEEP, CYAN, TEXT, MUTE, OFF = '#6FA0FF', '#3D6BE0', '#5ED0E6', '#E6ECFF', '#8FA3D6', '#5A6690'
GREEN, RED, VIOLET = '#5EC28F', '#F0635B', '#A78BFA'
SANS = "-apple-system, 'Segoe UI', Helvetica, Arial, sans-serif"
MONO = "ui-monospace, 'SF Mono', Menlo, Consolas, monospace"

CSS = '''
.r{animation:e-rise 1s cubic-bezier(.16,1,.3,1) both}
@keyframes e-rise{from{transform:translateY(10px)}to{transform:none}}
.f{stroke-linecap:round;stroke-dasharray:4 96;animation:e-flow 5s linear infinite}
@keyframes e-flow{from{stroke-dashoffset:100}to{stroke-dashoffset:0}}
.m{animation:e-march 1.4s linear infinite}
@keyframes e-march{to{stroke-dashoffset:-16}}
.p{animation:e-pulse 7s ease-in-out infinite}
@keyframes e-pulse{0%,100%{opacity:1}50%{opacity:.8}}
.s{transform-box:fill-box;transform-origin:center;animation:e-spin 70s linear infinite}
@keyframes e-spin{to{transform:rotate(360deg)}}
.q{animation:e-step 8s infinite}
@keyframes e-step{0%,2%{opacity:0}6%,22%{opacity:1}28%,100%{opacity:0}}
.x1{animation:e-scan1 9s infinite}.x2{animation:e-scan2 9s infinite}.x3{animation:e-hit 9s infinite}
@keyframes e-scan1{0%,63%{opacity:0}66%,71%{opacity:1}74%,100%{opacity:0}}
@keyframes e-scan2{0%,72%{opacity:0}75%,80%{opacity:1}83%,100%{opacity:0}}
@keyframes e-hit{0%,58%{opacity:1}62%,90%{opacity:0}94%,100%{opacity:1}}
.b{animation:e-beam 9s infinite}
@keyframes e-beam{0%,58%{stroke-dasharray:100;stroke-dashoffset:0;opacity:1}62%{stroke-dasharray:100;stroke-dashoffset:100;opacity:0}63%,84%{stroke-dasharray:100;stroke-dashoffset:100;opacity:1}92%,100%{stroke-dasharray:100;stroke-dashoffset:0;opacity:1}}
.c{animation:e-card 9s infinite}
@keyframes e-card{0%,58%{opacity:1;transform:none}62%,93%{opacity:0;transform:translateY(8px);animation-timing-function:cubic-bezier(.16,1,.3,1)}99%,100%{opacity:1;transform:none}}
@media (prefers-reduced-motion:reduce){*{animation:none!important}.f{visibility:hidden}}
'''

DEFS = f'''<radialGradient id="glow" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="{BLUE}" stop-opacity=".36"/><stop offset=".55" stop-color="{DEEP}" stop-opacity=".10"/><stop offset="1" stop-color="{DEEP}" stop-opacity="0"/></radialGradient>
<pattern id="dots" width="28" height="28" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r="1.1" fill="{LINE}" opacity=".7"/></pattern>
<linearGradient id="mRed" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5E0E0D"/><stop offset="0.22" stop-color="#A31C1B"/><stop offset="0.42" stop-color="#F0635B"/><stop offset="0.5" stop-color="#FFD2CC"/><stop offset="0.58" stop-color="#E0423F"/><stop offset="0.8" stop-color="#8E1716"/><stop offset="1" stop-color="#4A0B0A"/></linearGradient>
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


def dashed(d, col=CYAN, delay=0.0, sw=1.6):
    return f'<path d="{d}" fill="none" stroke="{col}" stroke-width="{sw}" stroke-dasharray="3 5" opacity=".75" class="m" style="animation-delay:{delay:.2f}s"/>'


def logo(cx, cy, size):
    s = (ASSETS / 'logo.svg').read_text(encoding='utf-8')
    body = s[s.index('<path fill="var(--signal)"'):s.rindex('</svg>')].strip()
    ring_at = body.index('<circle cx="128" cy="128" r="67.2"')
    arcs, rest = body[:ring_at], body[ring_at:]
    ring, rest = rest[:rest.index('/>') + 2], rest[rest.index('/>') + 2:]
    arcs = arcs.replace('fill="var(--signal)"', 'fill="url(#mRed)"').replace('fill="var(--forest)"', 'fill="url(#mGreen)"').replace('fill="var(--ink)"', 'fill="url(#mSteel)"')
    ring = ring.replace('var(--steel)', MUTE).replace('/>', ' class="s"/>')
    rest = rest.replace('var(--ink)', '#F2F5FF').replace('var(--signal)', 'url(#mRed)')
    k = size / 256
    return f'<g transform="translate({cx - size / 2:.1f} {cy - size / 2:.1f}) scale({k:.4f})">{arcs}{ring}{rest}</g>'


def svg(name, h, body, title, desc):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {h}" width="{W}" height="{h}" role="img" aria-labelledby="{name}-title {name}-desc">'
            f'<title id="{name}-title">{esc(title)}</title><desc id="{name}-desc">{esc(desc)}</desc>'
            f'<defs><style>{CSS}</style>{DEFS}<clipPath id="clip"><rect width="{W}" height="{h}" rx="20"/></clipPath></defs>'
            f'<g clip-path="url(#clip)"><rect width="{W}" height="{h}" fill="{BG}"/><rect width="{W}" height="{h}" fill="url(#dots)"/>{body}</g></svg>\n')


def rows(x, y, w, names, mono=False, delay0=0.0):
    out = []
    for i, name in enumerate(names):
        out.append(f'<g class="r" style="animation-delay:{delay0 + i * .06:.2f}s">' + box(x, y + i * 42, w, 34, 10) + t(x + 18, y + i * 42 + 22, name, 14.5, 500, font=MONO if mono else SANS) + '</g>')
    return ''.join(out)


def hero():
    """Agents on one side, one memory on the other, and the parts of Full running below, Lite's marked."""
    agents = ['Claude Code', 'Codex', 'OpenClaw', 'Hermes', 'Any MCP client']
    memory = ['Notes in Markdown', 'Knowledge graph', 'Tasks and decisions', 'Session logs', 'Passage store']
    g = [f'<circle cx="640" cy="170" r="210" fill="url(#glow)" class="p"/>']
    for i in range(5):
        y = 101 + i * 42
        g.append(wire(f'M324 {y} C 440 {y}, 430 170, 564 170', BLUE, delay=i * .9))
        g.append(wire(f'M716 170 C 850 170, 840 {y}, 956 {y}', CYAN, delay=2.4 + i * .9))
    g.append(box(48, 36, 276, 268, 16, PANEL, LINE) + t(70, 68, 'Your agents', 18, 600) + rows(66, 84, 240, agents))
    g.append(box(956, 36, 276, 268, 16, PANEL, LINE) + t(978, 68, 'One shared memory', 18, 600) + rows(974, 84, 240, memory, delay0=.2))
    g.append(logo(640, 170, 172))
    g.append(box(566, 270, 148, 34, 17, PANEL, BLUE, 1) + t(640, 292, 'enigma-mcp', 15, 600, anchor='middle', font=MONO))
    g.append(box(48, 328, 1184, 112, 16, PANEL, LINE))
    g.append(t(72, 358, 'FULL, THE DEFAULT', 12.5, 700, BLUE, sp=2.4) + t(1208, 358, 'every part below runs in Full; the ones marked Lite also run in Lite', 13.5, 400, MUTE, 'end'))
    parts = [('Word search', 1), ('Passage search', 0), ('Night embedding', 0), ('Documents', 0), ('The graph', 1), ('Librarian', 1), ('Guards', 1)]
    widths = [round(len(n) * 7.8 + 46 + 36 * lite) for n, lite in parts]
    gap = (1208 - 72 - sum(widths)) / (len(parts) - 1)
    x = 72
    for i, ((name, lite), w) in enumerate(zip(parts, widths)):
        g.append(box(x, 376, w, 36, 18, CARD, CYAN, 1.2) + f'<circle cx="{x + 18}" cy="394" r="4" fill="{CYAN}" class="p" style="animation-delay:-{i * .9:.1f}s"/>' + t(x + 30, 399, name, 14, 500, TEXT))
        if lite:
            g.append(t(x + w - 16, 398, 'Lite', 11.5, 600, MUTE, 'end', sp=.4))
        x += w + gap
    return svg('hero', 470, ''.join(g), 'Enigma MCP: one memory for every agent, with the parts of Full running',
               'Claude Code, Codex, OpenClaw, Hermes and any other MCP client connect through enigma-mcp to one shared memory: notes in Markdown, a knowledge graph, tasks and decisions, session logs and a passage store. Below, the parts of Full, the default mode, are shown running: word search, passage search, night embedding, documents, the graph, the Librarian and guards. Word search, the graph, the Librarian and guards also run in Lite.')


def shifts():
    """Two shifts: what every call does by day, and what the night does once, on the same machine."""
    g = [f'<circle cx="640" cy="212" r="230" fill="url(#glow)" class="p"/>']
    g.append(f'<path d="M640 104 A108 108 0 0 0 640 320" fill="none" stroke="{BLUE}" stroke-width="2.4" stroke-linecap="round"/>')
    g.append(f'<path d="M640 104 A108 108 0 0 1 640 320" fill="none" stroke="{CYAN}" stroke-width="2.4" stroke-linecap="round" stroke-dasharray="2 9"/>')
    g.append(t(64, 66, 'BY DAY', 12.5, 700, BLUE, sp=2.4) + t(64, 96, 'Every agent asks one memory', 23, 600))
    for i, name in enumerate(['Claude Code', 'Codex', 'OpenClaw', 'Hermes']):
        y = 122 + i * 46
        g.append(wire(f'M240 {y + 18} C 330 {y + 18}, 330 212, 396 212', BLUE, delay=i * 1.1))
        g.append(f'<g class="r" style="animation-delay:{i * .06:.2f}s">' + box(64, y, 176, 36, 10) + t(84, y + 23, name, 14.5) + '</g>')
    g.append(wire('M520 212 H 564', BLUE, dim=.6, flow=False))
    g.append(box(396, 176, 124, 72, 12, PANEL, BLUE, 1.4) + t(458, 206, 'search', 15, 600, anchor='middle') + t(458, 229, 'in milliseconds', 13.5, 500, MUTE, 'middle'))
    g.append(t(64, 330, 'Words, meaning and the exact passage,', 14, 400, MUTE) + t(64, 350, 'with the reason each hit matched.', 14, 400, MUTE))
    g.append(t(1216, 66, 'BY NIGHT', 12.5, 700, CYAN, 'end', sp=2.4) + t(1216, 96, 'The vault reads itself', 23, 600, anchor='end'))
    for i, name in enumerate(['Snapshot', 'Librarian sweep', 'Night stages', 'Embed passages']):
        y = 122 + i * 46
        g.append(dashed(f'M1040 {y + 18} C 950 {y + 18}, 950 212, 884 212', CYAN, delay=i * .2))
        g.append(f'<g class="r" style="animation-delay:{.2 + i * .06:.2f}s">' + box(1040, y, 176, 36, 10) + t(1060, y + 23, name, 14.5) + t(1202, y + 23, str(i + 1), 12.5, 600, CYAN, 'end', MONO) + '</g>')
        g.append(box(1040, y, 176, 36, 10, 'none', CYAN, 1.6, cls='q', style=f'animation-delay:{i * 2}s', extra=' opacity="0"'))
    g.append(dashed('M760 212 H 716', CYAN))
    g.append(box(760, 176, 124, 72, 12, PANEL, CYAN, 1.4) + t(822, 206, 'passages.db', 13.5, 600, anchor='middle', font=MONO) + t(822, 229, 'rebuildable', 13.5, 500, MUTE, 'middle'))
    g.append(t(1216, 330, 'On your machine, with a local model.', 14, 400, MUTE, 'end') + t(1216, 350, 'No note is uploaded to be embedded.', 14, 400, MUTE, 'end'))
    g.append(logo(640, 212, 176))
    g.append(box(512, 376, 256, 36, 18, PANEL, BLUE, 1) + t(640, 399, 'enigma-mcp · enigma-night', 14, 600, anchor='middle', font=MONO))
    return svg('shifts', 440, ''.join(g), 'How Enigma 2.0 works: a day shift and a night shift',
               'By day every agent searches one memory through enigma-mcp and gets an answer in milliseconds. By night, on the same machine, the vault is snapshotted, swept by the Librarian, run through the night stages and embedded into the passage store by enigma-night with a local model.')


def passage():
    """The passage: a search lands on the paragraph, and the hit says which one and why."""
    g = [f'<circle cx="300" cy="220" r="260" fill="url(#glow)" class="p"/>']
    g.append(t(64, 74, 'PASSAGE SEARCH', 12.5, 700, BLUE, sp=2.4) + t(64, 108, 'The paragraph, not just the file', 23, 600))
    g.append(box(64, 150, 416, 44, 22, PANEL, BLUE, 1.4) + t(86, 177, 'search_brain("what did we decide on backups?")', 13, 500, TEXT, font=MONO))
    for i, name in enumerate(['words', 'meaning', 'passages']):
        g.append(box(64 + i * 112, 218, 104, 34, 17, PANEL, BLUE if i < 2 else CYAN, 1.2) + t(116 + i * 112, 240, name, 13.5, 500, anchor='middle'))
    g.append(t(64, 300, 'Three rankings are merged by position.', 15, 500) + t(64, 326, 'The passage ranking reads vectors the night stored.', 14, 400, MUTE) + t(64, 346, 'By day only the question itself is embedded.', 14, 400, MUTE))
    g.append(box(560, 44, 412, 352, 16, PANEL, LINE) + t(584, 76, 'Projects/Backups.md', 13, 500, MUTE, font=MONO))
    slots, y = [], 96
    for k, h in enumerate([52, 52, 84, 52]):
        slots.append((y, h))
        g.append(box(576, y, 380, h, 10, CARD, LINE, 1))
        for r in range((h - 20) // 16):
            g.append(f'<rect x="596" y="{y + 14 + r * 16}" width="{[330, 300, 344, 250][(k + r) % 4]}" height="6" rx="3" fill="{MUTE}" opacity=".28"/>')
        y += h + 10
    for k, cls, base in ((0, 'x1', 0), (1, 'x2', 0), (2, 'x3', 1)):
        sy, sh = slots[k]
        lines = ''.join(f'<rect x="596" y="{sy + 14 + r * 16}" width="{[330, 300, 344, 250][(k + r) % 4]}" height="6" rx="3" fill="{TEXT}" opacity=".85"/>' for r in range((sh - 20) // 16))
        g.append(f'<g class="{cls}" opacity="{base}">' + box(576, sy, 380, sh, 10, '#12224F', CYAN, 1.6) + f'<rect x="576" y="{sy}" width="5" height="{sh}" rx="2" fill="{CYAN}"/>' + lines + '</g>')
    ly = slots[2][0] + slots[2][1] / 2
    g.append(f'<path d="M480 172 C 536 172, 520 {ly}, 576 {ly}" fill="none" stroke="{CYAN}" stroke-width="2.2" pathLength="100" class="b"/>')
    g.append(f'<path d="M956 {ly} C 986 {ly}, 976 220, 1004 220" fill="none" stroke="{CYAN}" stroke-width="1.8" class="x3"/>')
    card = box(1004, 132, 236, 176, 16, PANEL, CYAN, 1.2) + t(1026, 162, 'THE HIT', 12.5, 700, CYAN, sp=2.4)
    for i, (a, b) in enumerate([('note', 'Backups.md'), ('anchor', 'that passage'), ('why', 'words, passages'), ('read', 'only that part')]):
        card += t(1026, 192 + i * 28, a, 13.5, 500, MUTE, font=MONO) + t(1104, 192 + i * 28, b, 14, 500, TEXT)
    g.append(f'<g class="c">{card}</g>')
    return svg('passage', 440, ''.join(g), 'Passage search: the hit names the passage and why it matched',
               'A search from an agent is ranked by words, by meaning and by passages. It lands on one passage of a note, and the hit carries the note, an anchor to that passage, the rankings that matched, and lets the agent read only that part.')


def glance():
    """What 2.0 adds, in five tiles."""
    tiles = [('Passage search', 'Finds the paragraph and', 'says why it matched', BLUE),
             ('A night that reads', 'Embeds the vault on your', 'machine, with a local model', CYAN),
             ('Documents and pictures', 'PDFs and the text inside', 'pictures are found too', VIOLET),
             ('A current profile', 'Checked edits each night;', 'your own lines stay yours', GREEN),
             ('Guard rails', 'Sealed, counted cloud calls;', 'the night deletes no note', RED)]
    g, x, w = [], 40, 228
    for i, (name, a, b, col) in enumerate(tiles):
        g.append(f'<g class="r" style="animation-delay:{i * .08:.2f}s">' + box(x, 32, w, 136, 16, PANEL, LINE)
                 + f'<rect x="{x + 20}" y="52" width="28" height="4" rx="2" fill="{col}"/><circle cx="{x + w - 26}" cy="54" r="4" fill="{col}" class="p" style="animation-delay:{i * .5:.1f}s"/>'
                 + t(x + 20, 88, name, 16, 600) + t(x + 20, 116, a, 13.5, 400, MUTE) + t(x + 20, 136, b, 13.5, 400, MUTE) + '</g>')
        x += w + 15
    return svg('glance', 200, ''.join(g), 'What Enigma 2.0 adds',
               'Passage search that finds the paragraph and says why it matched; a night that embeds the vault on your machine with a local model; documents and the text inside pictures found by search; a profile that stays current through checked edits; and guard rails: sealed, counted cloud calls, and a night that deletes no note.')


def node(x, y, w, h, name, sub=None, col=LINE, fill=CARD, mono=False, size=14.5):
    out = box(x, y, w, h, 10, fill, col, 1.3) + t(x + w / 2, y + (h / 2 + 5 if not sub else h / 2 - 3), name, size, 600, anchor='middle', font=MONO if mono else SANS)
    if sub:
        out += t(x + w / 2, y + h / 2 + 16, sub, 13.5, 400, MUTE, 'middle')
    return out


def zone(x, y, w, h, label, col):
    return box(x, y, w, h, 16, PANEL, col, 1.2) + t(x + 20, y + 28, label, 12.5, 700, col, sp=2.4)


def architecture():
    """One map of the whole system: who calls, the two programs, where truth lives, what is derived, which models."""
    g = []
    # connectors first, so they sit behind the boxes
    g.append(wire('M320 104 V 128 H 162 V 150', BLUE, dim=.6) + wire('M540 104 V 128 H 378 V 150', BLUE, dim=.6, delay=1.2))
    # the scheduler starts the night: the Librarian in one program, then the other program
    g.append(wire('M900 104 V 150', CYAN, dim=.6, delay=1.5) + wire('M900 128 H 596 V 150', CYAN, dim=.6, delay=2.1))
    g.append(wire('M280 338 V 392', BLUE, dim=.6, delay=.8) + wire('M640 338 V 392', BLUE, dim=.6, delay=2.2))
    g.append(wire('M900 338 V 392', CYAN, dim=.6, delay=3))
    g.append(dashed('M1040 212 H 1068', VIOLET) + dashed('M720 292 H 740 V 366 H 1048 V 468 H 1068', VIOLET, delay=.4))
    g.append(zone(40, 28, 1000, 76, 'WHO CALLS IT', MUTE))
    g.append(node(220, 44, 200, 44, 'Agents', 'MCP over stdio') + node(440, 44, 200, 44, 'You', 'at a terminal') + node(780, 44, 240, 44, 'A scheduler', 'once a night'))
    g.append(zone(40, 150, 680, 188, 'enigma-mcp', BLUE))
    g.append(node(64, 194, 196, 56, 'MCP server', '27 tools') + node(280, 194, 196, 56, 'Operator commands', '25 of them') + node(496, 194, 200, 56, 'Librarian', 'the nightly sweep'))
    g.append(node(64, 266, 632, 52, 'Write rules · search · graph · organizer · profile', 'one library, shared by both programs'))
    g.append(zone(760, 150, 280, 188, 'enigma-night', CYAN))
    g.append(node(784, 194, 232, 36, 'run', None, CYAN, mono=True) + node(784, 238, 232, 36, 'stages, embed', None, CYAN, mono=True) + node(784, 282, 232, 36, 'transcribe, look', None, CYAN, mono=True))
    g.append(zone(40, 392, 480, 196, 'THE VAULT: SOURCE OF TRUTH', GREEN))
    g.append(node(64, 436, 432, 56, 'Markdown notes', 'yours to read, edit, move and back up', GREEN) + node(64, 508, 432, 56, 'Claude/Graph/', 'one note per entity', GREEN))
    g.append(zone(560, 392, 480, 196, 'STATE FOLDER: REBUILT FROM THE NOTES', CYAN))
    for i, (name, sub) in enumerate([('graph.db', 'the graph, cached'), ('passages.db', 'passage vectors'), ('manifest.json', 'what was indexed'), ('switches.json', 'yours, not derived')]):
        g.append(node(584 + (i % 2) * 224, 436 + (i // 2) * 72, 208, 56, name, sub, CYAN if i < 3 else MUTE, mono=True))
    g.append(zone(1056, 150, 184, 438, 'MODELS', VIOLET))
    g.append(node(1068, 194, 160, 76, 'EmbeddingGemma 2', 'local, loopback', VIOLET, size=14) + node(1068, 430, 160, 76, 'claude or codex', 'tools limited, sealed', VIOLET, size=14))
    g.append(t(1148, 298, 'embeds passages', 13.5, 400, MUTE, 'middle') + t(1148, 316, 'and questions', 13.5, 400, MUTE, 'middle') + t(1148, 534, 'reads new notes,', 13.5, 400, MUTE, 'middle') + t(1148, 552, 'under a daily limit', 13.5, 400, MUTE, 'middle'))
    return svg('architecture', 616, ''.join(g), 'Enigma 2.1 architecture',
               'Agents call the MCP server over stdio, you run operator commands at a terminal, and a scheduler starts the night. Two programs share one library: enigma-mcp with its MCP server, operator commands and Librarian, and enigma-night with its run, stages, embed, transcribe and look commands. The vault of Markdown notes and entity notes is the source of truth; the state folder holds what is rebuilt from it (graph.db, passages.db, manifest.json) plus switches.json. A local EmbeddingGemma 2 model embeds passages and queries on loopback; a claude or codex command reads new notes with its tools limited, sealed and under a daily limit.')


def night():
    """The night, step by step, and what its exit code means."""
    g = []
    steps = [('Snapshot', 'vault and state, 14 kept'), ('Librarian', 'index, file, check, report'), ('Night stages', 'focus, self-test, facts'), ('Embed passages', 'local model, with a deadline'), ('Exit code', 'one number for the night')]
    x, w = 40, 216
    g.append(wire(f'M{x + w} 110 H {x + 4 * (w + 30)}', CYAN, dim=.5, flow=False, sw=1.8))
    for i, (name, sub) in enumerate(steps):
        last = i == len(steps) - 1
        g.append(f'<g class="r" style="animation-delay:{i * .07:.2f}s">' + node(x, 78, w, 64, name, sub, BLUE if last else CYAN, PANEL) + t(x + 14, 98, str(i + 1), 12, 700, BLUE if last else CYAN, font=MONO) + '</g>')
        g.append(box(x, 78, w, 64, 10, 'none', TEXT, 1.6, cls='q', style=f'animation-delay:{i * 1.6:.1f}s', extra=' opacity="0"'))
        x += w + 30
    g.append(t(40, 52, 'THE NIGHT', 12.5, 700, CYAN, sp=2.4) + t(1240, 52, 'a failed step is recorded and the next still runs', 13.5, 400, MUTE, 'end'))
    codes = [('0', 'clean', GREEN), ('1', 'the sweep reported an error', RED), ('2', 'vault or settings unreadable', RED), ('3', 'skipped: another run holds the lock', MUTE), ('4', 'every note failed: an outage', RED), ('5', 'snapshot failed, so no sweep', RED), ('6', 'ran, but a step needs attention', '#E6B450')]
    g.append(box(40, 176, 1200, 108, 16, PANEL, LINE))
    for i, (code, meaning, col) in enumerate(codes):
        cx, cy = 64 + (i % 4) * 296, 212 + (i // 4) * 40
        g.append(box(cx, cy - 17, 30, 26, 8, CARD, col, 1.3) + t(cx + 15, cy + 1, code, 13.5, 700, col, 'middle', MONO) + t(cx + 42, cy + 1, meaning, 13.5, 400, TEXT))
    g.append(t(952 + 42, 253, 'next morning: a check reports a night', 13, 400, MUTE) + t(952 + 42, 271, 'that did not finish', 13, 400, MUTE))
    return svg('night', 312, ''.join(g), 'The night run and its exit codes',
               'The night takes a snapshot of the vault and the state folder, runs the Librarian, runs the night stages, embeds passages with the local model under a deadline, and ends with one exit code: 0 clean, 1 the sweep reported an error, 2 the vault or settings could not be read, 3 skipped because another run holds the lock, 4 every note failed, 5 the snapshot failed so the sweep did not run, 6 the night ran but a step needs attention. A morning check reports a night that did not finish.')


ART = {'hero.svg': hero, 'shifts.svg': shifts, 'passage.svg': passage, 'glance.svg': glance, 'architecture.svg': architecture, 'night.svg': night}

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
