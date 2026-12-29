"""Redraws the Glama and mcprush listing cards in the README from each site's own badge.

Run by .github/workflows/listing-cards.yml once a day. Reads the grades from the text the two sites put in their
badge images, and writes assets/listing-glama.svg and assets/listing-mcprush.svg in each site's colours.
If a site cannot be reached or its badge no longer says what this script expects, the cards are left as they are
and the script exits with an error, so a broken card is never committed.
Standard library only: python3 .github/scripts/listing_cards.py (--check tests the reading, without the network)
"""
import pathlib
import re
import sys
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
ASSETS = ROOT / "assets"
GLAMA_BADGE = "https://glama.ai/mcp/servers/Rayhanson-Git/enigma/badges/score.svg"
MCPRUSH_BADGE = "https://mcprush.com/badge/rayhanson-git-enigma-mcp/card.svg"

FONT = "-apple-system, 'Segoe UI', Helvetica, Arial, sans-serif"
W, H = 400, 76
# Colours taken from each site's own card badge.
GLAMA = dict(bg1="#0E1618", bg2="#060F11", line="#1B2326", text="#FFFFFF", muted="#7D8284", sub="#698580",
             ring="#37A169", ring_fill="none", icon="#7D8284")
MCPRUSH = dict(bg1="#1A1A1A", bg2="#111111", line="#383838", text="#FAFAFA", muted="#A1A1AA", sub="#8B8B94",
               ring="#BEF264", ring_fill="#1E2312", icon="#A1A1AA")


class BadgeChanged(Exception):
    pass


ALLOWED_HOSTS = {"glama.ai", "www.glama.ai", "mcprush.com", "www.mcprush.com"}


def check_url(url):
    u = urllib.parse.urlsplit(url)
    if u.scheme != "https" or u.hostname not in ALLOWED_HOSTS:
        raise BadgeChanged(f"refusing to fetch {url}: only https on {sorted(ALLOWED_HOSTS)}")


class OnlyAllowedHosts(urllib.request.HTTPRedirectHandler):
    """Follows a redirect only when it stays on https on one of the two sites."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        check_url(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


OPENER = urllib.request.build_opener(OnlyAllowedHosts)


def fetch(url):
    check_url(url)
    req = urllib.request.Request(url, headers={"User-Agent": "enigma-listing-cards"})
    with OPENER.open(req, timeout=30) as r:
        check_url(r.geturl())
        if r.status != 200:
            raise BadgeChanged(f"{url}: HTTP {r.status}")
        return r.read(200_000).decode("utf-8", "replace")


def tag_text(svg, tag):
    m = re.search(rf"<{tag}[^>]*>([^<]*)</{tag}>", svg)
    if not m:
        raise BadgeChanged(f"no <{tag}> in the badge")
    return m.group(1)


NUM = r"(\d{1,3}(?:,\d{3})*|\d+)"  # a whole count: 25, 1000 or 1,000


def need(pattern, text, what):
    m = re.search(pattern, text)
    if not m:
        raise BadgeChanged(f"could not read {what} from: {text!r}")
    return m.groups()


def num(raw):
    return int(raw.replace(",", ""))


# Each badge is read only in the exact wording the site uses today. Anything else, even a small change, leaves
# the cards as they are and fails the run, so an unexpected badge never reaches the README.
def read_glama(svg):
    title, desc = tag_text(svg, "title"), tag_text(svg, "desc")
    (overall,) = need(r"MCP server rated ([A-F]) on Glama$", title, "the overall grade")
    quality, tools, maintenance = need(
        r"(?:^|: |, )tool definitions rated ([A-F]), " + NUM + r" tools?, maintenance rated ([A-F])\.$",
        desc, "the grades and tool count")
    return dict(overall=overall, quality=quality, maintenance=maintenance, tools=num(tools),
                claimed="claimed by its maintainer" in desc)


def read_mcprush(svg):
    desc = tag_text(svg, "desc")
    security, sign, clients = need(
        r" · security ([A-F]), (no sign-in|sign-in required)(?:, [\d,]+ tools?)?, works with " + NUM + r" clients?(?: · |$)",
        desc, "the security grade, sign-in and client count")
    return dict(security=security, sign_in=sign == "no sign-in", clients=num(clients),
                local=" · Local" in desc, free=" · Free" in desc)


# ---------------------------------------------------------------------------------------------------- drawing
def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;")


def grade(t, x, letter, label):
    return (f'<circle cx="{x + 9}" cy="34" r="8.5" fill="{t["ring_fill"]}" stroke="{t["ring"]}" stroke-width="1.6"/>'
            f'<text x="{x + 9}" y="38" font-size="10.5" font-weight="700" fill="{t["ring"]}" text-anchor="middle">{letter}</text>'
            f'<text x="{x + 23}" y="38.5" font-size="12" fill="{t["text"]}">{esc(label)}</text>')


def icon_item(t, x, icon, label):
    c = t["icon"]
    if icon == "lock":
        g = (f'<rect x="{x + 3}" y="33" width="11" height="8.5" rx="1.6" fill="none" stroke="{c}" stroke-width="1.5"/>'
             f'<path d="M{x + 5.5} 33v-2.6a3 3 0 0 1 6 0V33" fill="none" stroke="{c}" stroke-width="1.5"/>')
    else:  # monitor
        g = (f'<rect x="{x + 1.5}" y="28.5" width="14" height="10" rx="1.6" fill="none" stroke="{c}" stroke-width="1.5"/>'
             f'<path d="M{x + 5.5} 42h6M{x + 8.5} 38.5v3.5" stroke="{c}" stroke-width="1.5" stroke-linecap="round"/>')
    return g + f'<text x="{x + 23}" y="38.5" font-size="12" fill="{t["text"]}">{esc(label)}</text>'


def card(t, name, mark, items, foot, title, desc):
    body = (f'<rect x=".5" y=".5" width="{W - 1}" height="{H - 1}" rx="10" fill="url(#bg)" stroke="{t["line"]}"/>'
            f'<text x="{16 + (19 if mark else 0)}" y="31" font-size="10" font-weight="600" fill="{t["muted"]}" letter-spacing=".9">LISTED ON</text>'
            + mark +
            f'<text x="16" y="52" font-size="17" font-weight="700" fill="{t["text"]}">{esc(name)}</text>'
            f'<path d="M{106 if mark else 100} 14V62" stroke="{t["line"]}"/>'
            + items +
            f'<text x="{120 if mark else 114}" y="60" font-size="11" fill="{t["sub"]}">{esc(foot)}</text>')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" role="img" aria-labelledby="t d">'
            f'<title id="t">{esc(title)}</title><desc id="d">{esc(desc)}</desc>'
            f'<defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{t["bg1"]}"/><stop offset="1" stop-color="{t["bg2"]}"/></linearGradient></defs>'
            f'<g font-family="{FONT}">{body}</g></svg>\n')


def glama_card(d):
    g = GLAMA
    foot = f"{d['tools']} tools" + (" · claimed by its maintainer" if d["claimed"] else "")
    return card(g, "Glama", "",
                grade(g, 114, d["overall"], "overall") + grade(g, 192, d["quality"], "quality") + grade(g, 268, d["maintenance"], "maintenance"),
                foot, "Enigma MCP on Glama",
                f"Listed on Glama: rated {d['overall']} overall, tool definitions rated {d['quality']}, "
                f"maintenance rated {d['maintenance']}, {d['tools']} tools.")


def mcprush_card(d):
    m = MCPRUSH
    bolt = (f'<rect x="16" y="20" width="14" height="14" rx="3.5" fill="{m["text"]}"/>'
            f'<path d="M24 22.2l-4.4 6.3h3.2l-.9 4.2 4.4-6.3h-3.2z" fill="{m["bg2"]}"/>')
    sign = "no sign-in" if d["sign_in"] else "sign-in"
    foot = " · ".join([x for x in ["Runs locally" if d["local"] else "", "free" if d["free"] else ""] if x]
                      + [f"works with {d['clients']} MCP clients"])
    return card(m, "mcprush", bolt,
                grade(m, 120, d["security"], "security") + icon_item(m, 204, "lock", sign) + icon_item(m, 294, "monitor", f"{d['clients']} clients"),
                foot, "Enigma MCP on mcprush",
                f"Listed on mcprush: security rated {d['security']}, {sign}, works with {d['clients']} clients.")


def check():
    """The wordings of the mcprush badge that are read, and two that are refused."""
    def badge(middle):
        return f"<desc>Enigma · Local · Free · security A, {middle}</desc>"
    for middle, sign_in, clients in [("no sign-in, works with 9 clients", True, 9),
                                     ("sign-in required, 27 tools, works with 1,000 clients", False, 1000)]:
        got = read_mcprush(badge(middle))
        assert got == dict(security="A", sign_in=sign_in, clients=clients, local=True, free=True), got
    for middle in ["sign-in required, many tools, works with 9 clients", "sign-in required, 27 tools"]:
        try:
            read_mcprush(badge(middle))
        except BadgeChanged:
            continue
        raise AssertionError(f"read a badge it does not know: {middle}")
    print("listing_cards: the mcprush wordings are read as expected.")
    return 0


def main():
    try:
        glama = glama_card(read_glama(fetch(GLAMA_BADGE)))
        mcprush = mcprush_card(read_mcprush(fetch(MCPRUSH_BADGE)))
    except (OSError, BadgeChanged) as e:
        print(f"Listing cards left unchanged: {e}", file=sys.stderr)
        return 1
    (ASSETS / "listing-glama.svg").write_text(glama, encoding="utf-8")
    (ASSETS / "listing-mcprush.svg").write_text(mcprush, encoding="utf-8")
    print("Listing cards drawn from the current Glama and mcprush badges.")
    return 0


if __name__ == "__main__":
    sys.exit(check() if sys.argv[1:] == ["--check"] else main())
