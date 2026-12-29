#!/usr/bin/env python3
"""Draws the README's illustrations into assets/. Run: python3 dev/art/build_art.py  (add --check to compare only).

Every file is one self-contained SVG: system fonts, no script, no outside reference. Motion is CSS inside the
file and runs only when the reader has not asked for reduced motion; without it each file is a complete still.
The look: names in plain text at the ends of thin lines, and light that runs along the lines. No cards.
The logo's shapes are read from assets/logo.svg, so the mark is drawn in one place only.
"""
import pathlib, re, sys

ASSETS = pathlib.Path(__file__).resolve().parents[2] / 'assets'
BLUE, CYAN, TEXT, MUTE = '#6FA0FF', '#5ED0E6', '#E6ECFF', '#8FA3D6'
GREEN, RED, VIOLET = '#5EC28F', '#F0635B', '#A78BFA'
SANS = "-apple-system, 'Segoe UI', Helvetica, Arial, sans-serif"
MONO = "ui-monospace, 'SF Mono', Menlo, Consolas, monospace"
METAL = '''<linearGradient id="mRed" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5E0E0D"/><stop offset="0.22" stop-color="#A31C1B"/><stop offset="0.42" stop-color="#F0635B"/><stop offset="0.5" stop-color="#FFD2CC"/><stop offset="0.58" stop-color="#E0423F"/><stop offset="0.8" stop-color="#8E1716"/><stop offset="1" stop-color="#4A0B0A"/></linearGradient>
<linearGradient id="mGreen" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0E2419"/><stop offset="0.25" stop-color="#1E3A2C"/><stop offset="0.45" stop-color="#5E947A"/><stop offset="0.52" stop-color="#CFE6DA"/><stop offset="0.6" stop-color="#4F8068"/><stop offset="0.82" stop-color="#1C3528"/><stop offset="1" stop-color="#0A1A12"/></linearGradient>
<linearGradient id="mSteel" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#4B4944"/><stop offset="0.22" stop-color="#8A8780"/><stop offset="0.44" stop-color="#DAD6CD"/><stop offset="0.5" stop-color="#FFFFFF"/><stop offset="0.58" stop-color="#C9C4B9"/><stop offset="0.8" stop-color="#77736B"/><stop offset="1" stop-color="#3A3835"/></linearGradient>'''


def esc(s):
    return s.replace('&', '&amp;').replace('<', '&lt;').replace('"', '&quot;')


def flat_logo(cx, cy, size):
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


W, BG, SOFT, FAINT = 1120, '#05071A', '#AAB8E2', '#2A3767'


def t(x, y, s, size=24, w=500, fill=TEXT, a='start', font=SANS, cls=None):
    return f'<text x="{x:g}" y="{y:g}" font-family="{font}" font-size="{size}" font-weight="{w}" fill="{fill}" text-anchor="{a}"{f" class={chr(34)}{cls}{chr(34)}" if cls else ""}>{esc(s)}</text>'
# Light falls off in eased steps: a two-stop fade has a kink in the middle and an edge at the end
FALL = [(0, 1), (.25, .80), (.50, .42), (.75, .13), (.88, .035), (1, 0)]


def radial(i, col, peak): return f'<radialGradient id="{i}">' + ''.join(f'<stop offset="{o}" stop-color="{col}" stop-opacity="{peak * v:.3f}"/>' for o, v in FALL) + '</radialGradient>'


def cubic(x1, y1, x2, y2):
    def f(x):
        lo, hi = 0, 1
        for _ in range(40):
            m = (lo + hi) / 2; lo, hi = (m, hi) if 3 * (1 - m)**2 * m * x1 + 3 * (1 - m) * m * m * x2 + m**3 < x else (lo, m)
        return 3 * (1 - m)**2 * m * y1 + 3 * (1 - m) * m * m * y2 + m**3
    return f
EASE = (.38, .12, .55, .92); TAILS = [(34, .14), (27, .18), (20, .24), (13, .34), (7, .5)]; TAIL = TAILS[0][0] + 6
ARRIVE = next(x / 500 for x in range(500) if cubic(*EASE)(x / 500) >= 103 / (103 + TAIL))   # the part of a run after which the head is at the far end


class Film:
    def __init__(s, T): s.T, s.css, s.n = T, [], 0
    def lane(s, name, starts, dur):
        ks = {0.0: 'stroke-dashoffset:-103', 100.0: 'stroke-dashoffset:-103'}
        assert all(b - a > dur for a, b in zip(sorted(starts), sorted(starts)[1:])), (name, 'two runs overlap on one line')
        for x in starts:
            a, b = x / s.T * 100, (x + dur) / s.T * 100; assert 0 < a < b < 100, (name, x, dur, s.T)
            ks[a] = f'stroke-dashoffset:-103;animation-timing-function:cubic-bezier{EASE}'; ks[b] = f'stroke-dashoffset:{TAIL}'; ks[b + .01] = 'stroke-dashoffset:-103'
        s.css.append(f'@keyframes {name}{{' + ''.join(f'{k:.2f}%{{{v}}}' for k, v in sorted(ks.items())) + f'}}.{name}{{animation:{name} {s.T:.2f}s linear infinite}}')
    def flash(s, name, times, rise=.2, fall=1.3, lo=0, hi=1, hold=0):
        def v(x):
            r = 0
            for z in times:
                d = (x - z) % s.T
                r = max(r, d / rise if d < rise else 1 if d < rise + hold else (1 - (d - rise - hold) / fall)**2 if d < rise + hold + fall else 0)
            return r
        N = 90; s.css.append(f'@keyframes {name}{{' + ''.join(f'{100 * n / N:.2f}%{{opacity:{lo + (hi - lo) * v(n / N * s.T):.2f}}}' for n in range(N + 1)) + f'}}.{name}{{animation:{name} {s.T:.2f}s linear infinite}}')
    def run(s, path, starts, dur=1.7, col=BLUE, base=.32, w=1.8, head=None):
        """A faint line and, on it, light: nothing travels but the light. `path` is drawn from where the light arrives back to where it starts."""
        s.n += 1; name = f'z{s.n}'; head = head or {BLUE: '#86B4FF', CYAN: '#7CE4F6', GREEN: '#8FE6BC', VIOLET: '#C6B4FF'}[col]
        still = f'<path d="{path}" fill="none" stroke="{col}" stroke-width="{w}" opacity="{base}"/>'
        if not starts: return still, ''
        s.lane(name, starts, dur); p = f'<path d="{path}" pathLength="100"'; disc, below = '', 0
        for k in range(14, 0, -1): # discs stacked so that together they follow the eased falloff
            r = k / 14; goal = .62 * next(a + (b - a) * (r - x) / (y - x) for (x, a), (y, b) in zip(FALL, FALL[1:]) if x <= r <= y); o = max(0, 1 - (1 - goal) / (1 - below)); below = max(below, goal)
            if o > .004: disc += f'{p} stroke="{head}" stroke-width="{38 * r:.1f}" opacity="{o:.3f}" stroke-dasharray=".1 400"/>'
        body = ''.join(f'{p} stroke="{head}" stroke-width="{2 + .2 * n:.1f}" opacity="{o}" stroke-dasharray="{ln} 400"/>' for n, (ln, o) in enumerate(TAILS))
        return still, f'<g class="z {name}">{disc}{body}{p} stroke="#EAF6FF" stroke-width="2.8" opacity=".7" stroke-dasharray="3 400"/>{p} stroke="#FFFFFF" stroke-width="4.4" stroke-dasharray=".1 400"/></g>'
    def name(s, x, y, text, times, col, a='start', size=24, dot=None, w=500, fall=1.5, hold=0, font=SANS):
        """A name in plain text. It brightens when light leaves it or reaches it."""
        s.n += 1; c = f'n{s.n}'; out = t(x, y, text, size, w, SOFT, a, font)
        if times: s.flash(c, times, .2, fall, hold=hold); out += t(x, y, text, size, w, '#FFFFFF', a, font, c)
        if dot is not None:
            out += f'<circle cx="{dot:g}" cy="{y - size * .35:.1f}" r="3.6" fill="{col}" opacity=".75"/>'
            if times: out += f'<g class="{c}" opacity="0"><circle cx="{dot:g}" cy="{y - size * .35:.1f}" r="17" fill="url(#gdot)"/><circle cx="{dot:g}" cy="{y - size * .35:.1f}" r="3.8" fill="#fff"/></g>'
        return out.replace(f'class="{c}">', f'class="{c}" opacity="0">')
    def mark(s, cx, cy, size, hits):
        """The logo, lit in layers by role: a still halo, a tight core that answers each arrival, a shadow straight down, a rim on the metal."""
        g = flat_logo(cx, cy, size); a, b = g.index('>') + 1, g.index('<circle cx="128" cy="128" r="67.2"'); head, arcs, rest = g[:a], g[a:b], g[b:]; k = size / 262
        shape = re.sub(r'fill="[^"]*"', '', arcs)
        shade = ''.join(f'<g fill="#010310" opacity="{o}" transform="translate(0 {y})" filter="url(#b{n})">{shape}</g>' for n, (y, o) in enumerate(((2.5, .60), (9, .42), (22, .34))))
        rim = f'<g fill="none" stroke="url(#rim)" stroke-width="1.3">{shape}</g>'
        s.flash('hot', hits, .22, 1.2, lo=.35, hi=1)
        return (f'<circle cx="{cx}" cy="{cy}" r="{250 * k:.0f}" fill="url(#halo)"/><circle cx="{cx}" cy="{cy}" r="{150 * k:.0f}" fill="url(#mid)"/><circle class="hot" cx="{cx}" cy="{cy}" r="{86 * k:.0f}" fill="url(#core)" opacity=".5"/>'
                + head + shade + arcs + rim + rest)
    def svg(s, name, h, body, title, desc):
        blur = ''.join(f'<filter id="b{n}" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation="{d}"/></filter>' for n, d in enumerate((2, 7, 18)))
        rim = '<linearGradient id="rim" gradientUnits="userSpaceOnUse" x1="0" y1="18" x2="0" y2="230"><stop offset="0" stop-color="#fff" stop-opacity=".58"/><stop offset=".45" stop-color="#DDEBFF" stop-opacity=".22"/><stop offset="1" stop-color="#9FC0FF" stop-opacity=".06"/></linearGradient>'
        css = '\n.z{fill:none;stroke-linecap:round;stroke-dashoffset:-103}\n@media (prefers-reduced-motion:no-preference){' + '\n'.join(s.css) + '\n.s{transform-box:fill-box;transform-origin:center;animation:sp 70s linear infinite}@keyframes sp{to{transform:rotate(360deg)}}}\n'
        out = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {h}" width="{W}" height="{h}" role="img" aria-labelledby="{name}-t {name}-d"><title id="{name}-t">{esc(title)}</title><desc id="{name}-d">{esc(desc)}</desc><defs><style>{css}</style>'
               + METAL + rim + blur + radial('halo', '#4C7DFF', .26) + radial('mid', '#5B8CFF', .30) + radial('core', '#CFE6FF', .46) + radial('gdot', '#CFE6FF', .55) + radial('wash', CYAN, .16)
               + f'<clipPath id="clip"><rect width="{W}" height="{h}" rx="20"/></clipPath></defs><g clip-path="url(#clip)"><rect width="{W}" height="{h}" fill="{BG}"/>{body}</g></svg>\n')
        assert '<script' not in out and 'http' not in out.replace('http://www.w3.org/2000/svg', ''); return out


def pill(x, y, s, col=FAINT, tag='', size=20, font=SANS, cls=None):
    w = round((len(s) * .605 if font == MONO else sum(.28 if c in 'iljtfr ' else .56 for c in s)) * size + 42 + (len(tag) * 11 + 8 if tag else 0)); text = esc(s) + (f'<tspan dx="8" font-size="20" font-weight="600" fill="{CYAN}">{tag}</tspan>' if tag else '')
    return w, f'<g{f" class={chr(34)}{cls}{chr(34)} opacity={chr(34)}0{chr(34)}" if cls else ""}><rect x="{x:g}" y="{y:g}" width="{w}" height="40" rx="20" fill="#0C1435" stroke="{col}" stroke-width="1.3"/><text x="{x + w / 2:g}" y="{y + 27:g}" font-family="{font}" font-size="{size}" font-weight="500" fill="{TEXT}" text-anchor="middle">{text}</text></g>'


AGENTS = ['Claude Code', 'Codex', 'OpenClaw', 'Hermes', 'OpenCode', 'Any MCP client']


def hero():
    CX, CY, DUR, GAP = 540, 222, 1.7, .58
    order = [(0, 3), (3, 1), (1, 0), (5, 4), (2, 5), (4, 2), (0, 1), (3, 5), (1, 3), (4, 0), (2, 4), (5, 2), (0, 0), (1, 5), (3, 3), (4, 1), (5, 0), (2, 2), (0, 4), (3, 0), (1, 1), (4, 3)]
    T = len(order) * GAP + 2.6; f = Film(T); fire = [(.15 + n * GAP + (0, .12, -.08)[n % 3], a, m) for n, (a, m) in enumerate(order)]; hit = DUR * ARRIVE; back = hit + .05
    memory = ['Notes in Markdown', 'Knowledge graph', 'Tasks and decisions', 'Session logs', 'Documents', 'Passage store']; lines, runs, names = '', '', ''
    for i in range(6):
        y = 102 + i * 48; sa, sm = [s for s, a, _ in fire if a == i], [s + back for s, _, m in fire if m == i]
        a, b = f.run(f'M{CX - 125} {CY}C354 {CY} 354 {y} 270 {y}', sa, DUR); lines += a; runs += b; a, b = f.run(f'M810 {y}C728 {y} 728 {CY} {CX + 117} {CY}', sm, DUR, CYAN); lines += a; runs += b
        names += f.name(246, y + 8.4, AGENTS[i], [s - .1 for s in sa], BLUE, 'end', dot=266) + f.name(834, y + 8.4, memory[i], [s + hit - .06 for s in sm], CYAN, dot=814)
    g = lines + runs + f.mark(CX, CY, 300, [s + hit - .06 for s, _, _ in fire]) + names + t(246, 50, 'Your agents', 24, 650, a='end') + t(834, 50, 'One shared memory', 24, 650) + t(CX, 392, 'enigma-mcp', 21, 500, SOFT, 'middle', MONO)
    for r, (label, parts) in enumerate([('Full and Lite', [('Word and meaning search', ''), ('Knowledge graph', ''), ('Librarian', ''), ('Guards', '')]), ('Full adds', [('Passage search', ''), ('Time search', 'New'), ('Documents', ''), ('Night embedding', '')])]):
        x, y = 266, 436 + r * 54; g += t(246, y + 27, label, 20, 500, SOFT, 'end')
        for s, tag in parts: w, p = pill(x, y, s, CYAN if tag else FAINT, tag); g += p; x += w + 12
    return f.svg('hero', 552, g, 'Enigma MCP: one memory for every agent', 'Claude Code, Codex, OpenClaw, Hermes, OpenCode and any other MCP client connect through enigma-mcp to one shared memory: notes in Markdown, a knowledge graph, tasks and decisions, session logs, documents and a passage store. Signals of light run from the agents into Enigma and on to the memory. Full and Lite both have word and meaning search, the knowledge graph, the Librarian and guards. Full adds passage search, time search (new), documents and night embedding.')


def shifts():
    """Day on the left, night on the right, the same memory between them."""
    CX, CY, R, T, DUR = 540, 250, 152, 16.0, 1.7; f = Film(T); hit = DUR * ARRIVE; lines = runs = names = ''
    day = [(.2, 0), (.9, 3), (1.6, 1), (2.4, 4), (3.1, 2), (3.8, 5), (4.6, 0), (5.3, 3), (6.0, 1)]
    for i, a in enumerate(AGENTS):
        y = 142 + i * 44; st = [s for s, k in day if k == i]; p, q = f.run(f'M{CX - R} {CY}C330 {CY} 336 {y} 254 {y}', st, DUR); lines += p; runs += q
        names += f.name(230, y + 8, a, [s - .1 for s in st], BLUE, 'end', 23, dot=250)
    steps = ['Snapshot', 'Librarian', 'Stages', 'Embedding', 'Voice, optional']; go = [8.0 + n * 1.25 for n in range(5)]
    for i, a in enumerate(steps):
        y = 148 + i * 52; p, q = f.run(f'M826 {y}C744 {y} 750 {CY} {CX + R} {CY}', [go[i]], DUR, CYAN); lines += p; runs += q
        names += f.name(850, y + 8, f'{i + 1}', [go[i] + hit - .1], CYAN, size=21, font=MONO, dot=830, hold=.5) + f.name(878, y + 8, a, [go[i] + hit - .1], CYAN, size=23, hold=.5)
    f.flash('dn', [.1], .4, 1.0, lo=.45, hold=6.4); f.flash('nt', [7.9], .4, 1.0, lo=.45, hold=5.9)
    arcs = f'<path class="dn" d="M{CX} {CY - R}A{R} {R} 0 0 0 {CX} {CY + R}" fill="none" stroke="{BLUE}" stroke-width="2.4" stroke-linecap="round"/><path class="nt" d="M{CX} {CY - R}A{R} {R} 0 0 1 {CX} {CY + R}" fill="none" stroke="{CYAN}" stroke-width="2.6" stroke-linecap="round" stroke-dasharray="1 10"/>'
    g = '<g transform="translate(20 0)">' + lines + runs + f.mark(CX, CY, 262, [s + hit - .06 for s, _ in day] + [x - .1 for x in go]) + arcs + names + '</g>'
    mono = lambda s, n: s.replace(n + '</text>', f'<tspan font-family="{MONO}">{n}</tspan></text>')
    g += mono(t(56, 46, 'By day, enigma-mcp', 20, 500, '#8FB4FF'), 'enigma-mcp') + t(56, 82, 'Every agent asks one memory', 28, 650) + mono(t(1064, 46, 'By night, enigma-night', 20, 500, CYAN, 'end'), 'enigma-night') + t(1064, 82, 'The vault reads itself', 28, 650, a='end')
    g += t(56, 450, 'Words, meaning and the exact passage,', 20, 400, SOFT) + t(56, 478, 'with the reason each hit matched.', 20, 400, SOFT) + t(1064, 450, 'Embedded on your machine, by a local model.', 20, 400, SOFT, 'end') + t(1064, 478, 'No note is uploaded to be embedded.', 20, 400, SOFT, 'end')
    return f.svg('shifts', 512, g, 'How Enigma works: a day shift and a night shift', 'By day every agent searches, reads and writes one memory through enigma-mcp. By night enigma-night takes a snapshot, runs the Librarian and the stages, embeds what changed with a model on your machine, and reads voice clips if you turned that on.')


def passage():
    """A question goes to one passage of one note. The words are real output from the README's example vault."""
    T, DUR = 9.0, 2.0; f = Film(T); hit = DUR * ARRIVE; f.flash('ask', [.1], .4, 1.4, lo=.35, hold=.4); f.flash('got', [.9 + hit], .3, 1.5, lo=0, hold=4.2)
    g = t(56, 50, 'Passage search', 20, 500, '#8FB4FF') + t(56, 88, 'The paragraph, not just the file', 28, 650)
    g += f'<rect x="56" y="122" width="526" height="52" rx="26" fill="#0C1435" stroke="{FAINT}" stroke-width="1.4"/><rect class="ask" x="56" y="122" width="526" height="52" rx="26" fill="none" stroke="{BLUE}" stroke-width="1.8"/>' + t(319, 155, 'what did we decide on backups last week', 20, 500, a='middle', font=MONO)
    g += t(56, 224, 'Found by', 20, 400, SOFT); x = 162
    for n, s in enumerate(['words', 'passages', 'time']): f.flash(f'w{n}', [.35 + n * .22], .25, 1.6, hold=4.4); w, p = pill(x, 197, s); _, q = pill(x, 197, s, CYAN, cls=f'w{n}'); g += p + q; x += w + 10
    g += t(56, 284, 'Each ranking keeps its best notes, and they are merged', 20, 400, SOFT) + t(56, 312, 'by position. The agent reads only the part that matched.', 20, 400, SOFT)
    a, b = f.run('M632 234C596 234 604 148 584 148', [.9], DUR, CYAN, .4); X = 660
    note = f'<ellipse class="got" cx="{X + 170}" cy="234" rx="250" ry="106" fill="url(#wash)"/>' + t(X, 50, '2026-12-22 Backups for the', 20, 500, TEXT, font=MONO) + t(X, 76, 'photo archive.md', 20, 500, TEXT, font=MONO)
    note += ''.join(t(X, 116 + n * 27, s, 20, 400, '#8494C6', font=MONO) for n, s in enumerate(['created: 2026-12-22 21:18', 'agent: claude-code', 'project: photo-archive']))
    para = lambda col, w: t(X, 222, 'Backups go to the NAS every Sunday.', 20, w, col) + t(X, 258, 'The old USB disk is kept as a second copy.', 20, w, col)
    note += f'<rect x="{X - 22}" y="198" width="4" height="72" rx="2" fill="{FAINT}"/>' + para(SOFT, 500) + f'<g class="got"><rect x="{X - 22}" y="198" width="4" height="72" rx="2" fill="{CYAN}"/>' + para('#FFFFFF', 500) + '</g>'
    return f.svg('passage', 344, g + a + b + note, 'Passage search: the paragraph, not just the file', 'The question "what did we decide on backups last week" is ranked by words, by passages and by time. It lands on one passage of one note: Backups go to the NAS every Sunday. The old USB disk is kept as a second copy.')


def night():
    """Five steps on one line, one exit code at the end."""
    T, DUR = 10.5, 1.5; f = Film(T); hit = DUR * ARRIVE; xs = [152 + n * 204 for n in range(5)]; steps = [('Snapshot', 'the last 14 dates', 'are kept'), ('Librarian', 'indexes, checks', 'and reports'), ('Stages', 'focus, self-test', 'and facts'), ('Embedding', 'on your machine,', 'with a deadline'), ('Voice clips', 'only if you', 'turn them on')]
    g = t(56, 50, 'enigma-night run', 20, 500, CYAN, font=MONO) + t(56, 88, 'One command does the night', 28, 650); on = [.2 + n * 1.75 for n in range(5)]
    for n in range(4): a, b = f.run(f'M{xs[n + 1] - 16} 146H{xs[n] + 16}', [on[n] + .35], DUR, CYAN, .4, 2); g += a + b
    for n, (a, b, c) in enumerate(steps): g += f'<circle cx="{xs[n]}" cy="146" r="7" fill="{BG}" stroke="{CYAN}" stroke-width="2"/>'; f.flash(f'd{n}', [on[n] if n == 0 else on[n - 1] + .35 + hit - .06], .2, 1.2, hold=.7); g += f'<g class="d{n}" opacity="0"><circle cx="{xs[n]}" cy="146" r="26" fill="url(#gdot)"/><circle cx="{xs[n]}" cy="146" r="6" fill="#fff"/></g>' + f.name(xs[n], 194, a, [on[n] if n == 0 else on[n - 1] + .35 + hit - .06], CYAN, 'middle', 24, w=600, hold=.7).replace(SOFT, TEXT) + t(xs[n], 224, b, 20, 400, SOFT, 'middle') + t(xs[n], 250, c, 20, 400, SOFT, 'middle')
    g += t(56, 320, 'It ends with one exit code', 24, 650); codes = [('0', 'clean', GREEN), ('1', 'the sweep reported an error', RED), ('2', 'vault unreadable, or a wrong value', RED), ('3', 'skipped, another run is going', MUTE), ('4', 'every note failed, likely an outage', RED), ('5', 'the snapshot failed, so no sweep', RED), ('6', 'it ran, but needs attention', '#E6B450')]
    for n, (k, s, col) in enumerate(codes): x, y = 56 + (n + 1) % 2 * 0 + (0 if n < 4 else 540), 362 + (n if n < 4 else n - 4) * 36; g += t(x, y, k, 22, 700, col, font=MONO) + t(x + 34, y, s, 20, 400, SOFT)
    return f.svg('night', 500, g, 'The night run and its exit codes', 'enigma-night run takes a snapshot, runs the Librarian, the stages and the embedding, and reads voice clips if you turned that on. It ends with one exit code: 0 clean, 1 the sweep reported an error, 2 the vault could not be read or a value was wrong, 3 skipped because another run is going, 4 every note failed, 5 the snapshot failed so no sweep ran, 6 the night ran but the settings file or a step needs attention.')


def glance():
    """What 2.1 adds, five lines, lit one after another."""
    T, DUR = 10.8, 1.5; f = Film(T); hit = DUR * ARRIVE
    rows = [('A time in the question', '"last week" also ranks that week\'s notes', ''), ('Search by kind', 'chats, sessions, documents, pictures, clips and more', ''), ('One command for the night', 'on macOS, Linux and Windows', ''), ('Voice clips as text', 'heard by a model on your machine', 'you turn it on'), ('A check on pictures', 'only your yes releases one', 'you turn it on')]
    g = t(56, 56, 'What 2.1 adds', 28, 650); on = [.2 + n * 1.9 for n in range(5)]
    for n in range(4): a, b = f.run(f'M70 {110 + (n + 1) * 54 - 11}V{110 + n * 54 + 11}', [on[n] + .3], DUR, BLUE, .4, 2); g += a + b
    for n, (a, b, c) in enumerate(rows): y = 110 + n * 54; at = [on[n] if n == 0 else on[n - 1] + .3 + hit - .06]; g += f.name(100, y + 8, a, at, BLUE, size=24, w=600, dot=70, hold=.8).replace(SOFT, TEXT) + t(484, y + 8, b, 20, 400, SOFT) + (t(1064, y + 8, c, 20, 400, MUTE, 'end') if c else '')
    return f.svg('glance', 372, g, 'What Enigma 2.1 adds', 'A time in the question also ranks the notes dated in it. Search by kind. One command for the night on macOS, Linux and Windows. Two parts you turn on yourself: voice clips read as text by a model on your machine, and a check on pictures where only your yes releases one.')


def architecture():
    """Who calls, the two programs, where the truth lives, what is rebuilt from it, and the models."""
    T, DUR = 12.0, 1.5; f = Film(T); hit = DUR * ARRIVE; A, B, C = 205, 540, 895; g = ''; k = lambda x, y, s, sub, col=TEXT, font=SANS: t(x, y, s, 23, 600, col, 'middle', font) + t(x, y + 27, sub, 20, 400, SOFT, 'middle')
    P, Q, Y, r = 376, C, 322, 16
    down = lambda a, b: f'M{b} 358V{Y + r}Q{b} {Y} {b + (r if a > b else -r)} {Y}H{a + (-r if a > b else r)}Q{a} {Y} {a} {Y - r}V288' if a != b else f'M{b} 358V288'
    g += f'<path d="{down(P, A)}{down(P, B)}{down(P, C)}{down(Q, C)}{down(Q, B)}" fill="none" stroke="{BLUE}" stroke-width="2" opacity=".42"/>'
    wires = [(f'M{A} 146V88', [.2, 6.4], BLUE, .42), (f'M{B} 146V88', [3.4], BLUE, .42), (f'M{C} 146V88', [8.0], CYAN, .42), (down(P, A), [1.4], BLUE, 0), (down(P, B), [4.6], BLUE, 0), (down(P, C), [7.6 - .2], BLUE, 0), (down(Q, C), [9.4], CYAN, 0), (down(Q, B), [9.9], CYAN, 0)]
    lines = runs = ''
    for d, s, c, o in wires: a, b = f.run(d, s, DUR, c, o, 2); lines += a if o else ''; runs += b
    g += lines + runs + k(A, 44, 'Your agents', 'over MCP') + k(B, 44, 'You', 'at a terminal') + k(C, 44, 'A scheduler', 'once a night')
    for x, w, col, name, cols in ((56, 640, BLUE, 'enigma-mcp', [(205, '27 tools', 'for your agents'), (376, 'Librarian', 'the sweep'), (540, '25 commands', 'for you')]), (726, 338, CYAN, 'enigma-night', [(895, 'The night', 'snapshot to embedding')])):
        g += f'<rect x="{x}" y="146" width="{w}" height="142" rx="22" fill="#0A1130"/>' + t(x + 26, 182, name, 21, 600, '#8FB4FF' if col == BLUE else CYAN, font=MONO) + ''.join(t(cx, 228, a, 22, 600, a='middle') + t(cx, 256, b, 20, 400, SOFT, 'middle') for cx, a, b in cols)
    def group(x, head, sub, col, items): return t(x, 386, head, 23, 650, col, 'middle') + t(x, 413, sub, 20, 400, SOFT, 'middle') + ''.join(t(x, 456 + n * 33, s, 21, 500, TEXT, 'middle', fo) for n, (s, fo) in enumerate(items))
    g += group(A, 'The vault', 'your notes, the source of truth', TEXT, [('Markdown notes', SANS), ('Claude/Graph/', MONO)]) + group(B, 'State folder', 'caches, rebuilt from the notes', TEXT, [('graph.db', MONO), ('passages.db', MONO), ('manifest.json', MONO)]) + group(C, 'Models', 'in Full, cloud only if you name one', TEXT, [('EmbeddingGemma 2', SANS), ('claude or codex', MONO)])
    return f.svg('architecture', 548, g, 'Enigma 2.1 architecture', 'Your agents call the server over MCP, you run commands at a terminal, and a scheduler starts the night. Two programs do the work: enigma-mcp with 27 tools, 25 commands and the Librarian, and enigma-night with the night. The vault of Markdown notes and entity notes is the source of truth. The state folder holds caches rebuilt from it (graph.db, passages.db and manifest.json) and your settings, which are not rebuilt. EmbeddingGemma 2 runs on your machine for search. In Full, a claude or codex command reads new notes only if you name one.')


ART = {'hero.svg': hero, 'glance.svg': glance, 'shifts.svg': shifts, 'passage.svg': passage, 'night.svg': night, 'architecture.svg': architecture}

if __name__ == '__main__':
    check, stale = '--check' in sys.argv, []
    for name, draw in ART.items():
        new, path = draw(), ASSETS / name
        if not check:
            path.write_text(new, encoding='utf-8')
            print(f'wrote assets/{name} ({len(new) // 1024} KB)')
        elif not path.exists() or path.read_text(encoding='utf-8') != new:
            stale.append(name)
    if check:
        print('assets are up to date' if not stale else 'out of date, run dev/art/build_art.py: ' + ', '.join(stale))
        sys.exit(1 if stale else 0)
