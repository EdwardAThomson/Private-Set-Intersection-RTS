#!/usr/bin/env python3
"""Draws the figures for writing and talking about the game: docs/figures/*.svg, each in a light and a dark form.

    python3 tools/figures/figures.py            # writes docs/figures
    python3 tools/figures/figures.py --check    # fails if docs/figures is not what this would write

The numbers are the measured ones in docs/speed.md, set out in FIGURES below with where each came from. Change
them there when they are measured again. Standard library only.
"""

import pathlib
import sys

OUT = pathlib.Path(__file__).resolve().parents[2] / "docs" / "figures"
W = 960
FONT = "system-ui, -apple-system, 'Segoe UI', Helvetica, Arial, sans-serif"
MONO = "ui-monospace, 'SF Mono', Menlo, Consolas, monospace"

# Colours by what they are for. The three series colours are a set checked for colour-blind readers on each
# surface; the two players wear the game's own blue and red, and are always named beside their colour.
THEMES = {
    "light": dict(
        surface="#ffffff", panel="#f5f6f8", line="#d5d8de", text="#191919", dim="#666666",
        s1="#257de0", s2="#f47230", s3="#00b894", one="#257de0", two="#d93a3b", gold="#b07a00",
        good="#0a7a2a", bad="#c62828", on="#ffffff",
    ),
    "dark": dict(
        surface="#191919", panel="#232427", line="#3b3d42", text="#efefef", dim="#9c9c9c",
        s1="#338ced", s2="#e76624", s3="#00a888", one="#338ced", two="#eb6263", gold="#d9a521",
        good="#3fc65c", bad="#ff7a70", on="#ffffff",
    ),
}

# What was measured, and where (all in docs/speed.md).
FIGURES = dict(
    # Each machine's work for one sight test in a whole scripted game, milliseconds, on average.
    test_ms=[
        ("Desktop, four cores, exact tiles", 48, "whole games as two halves"),
        ("Desktop, four cores, 2 by 2 blocks", 17, "whole games as two halves"),
        ("Browser, one thread, 2 by 2 blocks", 150, "a whole game on the showcase page"),
        ("Browser, one thread, exact tiles", 381, "benchmark at 1,024 tiles; not a played game"),
    ],
    between_tests_ms=400,
    # One sight test by how many tiles are in sight (128 held), milliseconds: several cores, and the sealed form.
    cells=[128, 256, 512, 1024, 2048],
    by_cells=[
        ("Browser, one thread", [63, 109, 201, 381, None]),
        ("Desktop, one core", [22, 38, 71, 132, 255]),
        ("Desktop, four cores", [13, 13, 23, 44, 73]),
    ],
    # What each machine sends, kB a second.
    sent=[("Exact tiles", 186), ("2 by 2 blocks", 83)],
    # A whole game on the showcase page (crossing, 2 by 2 blocks, 1,135 turns): kB that crossed, both ways.
    crossed=[("Answers: sealed packets", 26114), ("Asks: blinded sight", 11714), ("Turn messages", 262)],
)


class Svg:
    def __init__(self, theme, height, title, lead=None):
        self.c = THEMES[theme]
        self.h = height
        self.parts = []
        self.text(32, 44, title, size=22, weight=700)
        if lead:
            self.text(32, 70, lead, size=14, fill="dim")

    def add(self, markup):
        self.parts.append(markup)

    def colour(self, name):
        return self.c.get(name, name)

    def text(self, x, y, words, size=14, fill="text", weight=400, anchor="start", mono=False, italic=False):
        words = str(words).replace("&", "&amp;").replace("<", "&lt;")
        style = ' font-style="italic"' if italic else ""
        self.add(
            f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{self.colour(fill)}" '
            f'text-anchor="{anchor}" font-family="{MONO if mono else FONT}"{style}>{words}</text>'
        )

    def lines(self, x, y, rows, step=20, **how):
        for at, row in enumerate(rows):
            self.text(x, y + at * step, row, **how)

    def rect(self, x, y, w, h, fill="panel", stroke=None, round_=8, width=1.5, dash=None):
        more = f' stroke="{self.colour(stroke)}" stroke-width="{width}"' if stroke else ""
        more += f' stroke-dasharray="{dash}"' if dash else ""
        self.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{round_}" fill="{self.colour(fill)}"{more}/>')

    def line(self, x1, y1, x2, y2, stroke="line", width=1.5, dash=None):
        more = f' stroke-dasharray="{dash}"' if dash else ""
        self.add(
            f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{self.colour(stroke)}" '
            f'stroke-width="{width}" stroke-linecap="round"{more}/>'
        )

    def arrow(self, x1, y1, x2, y2, stroke="text", width=2):
        """A straight arrow, level or upright, with its head at the second point."""
        self.line(x1, y1, x2, y2, stroke, width)
        if y1 == y2:
            back = 9 if x2 > x1 else -9
            points = f"{x2},{y2} {x2 - back},{y2 - 5} {x2 - back},{y2 + 5}"
        else:
            back = 9 if y2 > y1 else -9
            points = f"{x2},{y2} {x2 - 5},{y2 - back} {x2 + 5},{y2 - back}"
        self.add(f'<polygon points="{points}" fill="{self.colour(stroke)}"/>')

    def out(self):
        body = "\n".join(self.parts)
        return (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {self.h}" width="{W}" height="{self.h}" '
            f'role="img">\n<rect width="{W}" height="{self.h}" fill="{self.c["surface"]}"/>\n{body}\n</svg>\n'
        )


def holds(theme):
    """What each machine holds: an ordinary game beside this one."""
    s = Svg(theme, 500, "What each machine holds", "A map hack reads the enemy's units out of the game's own memory. Here they are not in it.")

    def machine(x, y, who, colour, rows):
        s.rect(x, y, 186, 190, "surface", colour, width=2)
        s.text(x + 16, y + 28, who, size=14, weight=700, fill=colour)
        at = y + 54
        for words, kind in rows:
            fill = {"plain": "panel", "bad": "surface", "none": "surface"}[kind]
            stroke = {"plain": None, "bad": "bad", "none": "line"}[kind]
            s.rect(x + 12, at, 162, 36, fill, stroke, round_=5, dash="4 4" if kind == "none" else None)
            colour_of = {"plain": "text", "bad": "bad", "none": "dim"}[kind]
            s.text(x + 22, at + 23, words, size=13, fill=colour_of, weight=600 if kind == "bad" else 400)
            at += 42

    for at, (name, note) in enumerate([("An ordinary RTS", "Fog of war is a choice made when drawing."), ("This game", "Fog of war is what the machine was never sent.")]):
        x = 32 + at * 464
        s.rect(x, 96, 432, 372, "panel")
        s.text(x + 20, 126, name, size=17, weight=700)
        s.text(x + 20, 148, note, size=13, fill="dim")
    s_rows = [("Its own units", "plain"), ("Enemy units in sight", "plain"), ("Every other enemy unit", "bad")]
    machine(52, 168, "Player 1's machine", "one", s_rows)
    machine(258, 168, "Player 2's machine", "two", s_rows)
    s.text(248, 388, "Each machine runs the whole game, so each holds", size=13, fill="dim", anchor="middle")
    s.text(248, 406, "all of it. A hacked client simply draws the rest.", size=13, fill="dim", anchor="middle")
    s.text(248, 440, "Each sends: every order it gives", size=13, anchor="middle", weight=600)

    t_rows = [("Its own units", "plain"), ("Enemy units in sight", "plain"), ("Nothing else", "none")]
    machine(516, 168, "Player 1's machine", "one", t_rows)
    machine(722, 168, "Player 2's machine", "two", t_rows)
    s.text(712, 388, "Each machine runs its own side only. Every second", size=13, fill="dim", anchor="middle")
    s.text(712, 406, "turn it learns what is on the tiles it can see.", size=13, fill="dim", anchor="middle")
    s.text(712, 440, "Each sends: blinded questions, sealed answers", size=13, anchor="middle", weight=600)
    return s.out()


def sight_turn(theme):
    """The messages of one sight turn."""
    s = Svg(theme, 620, "One sight turn, message by message", "Both players do the same, so every message crosses once each way. Sizes are for sight on 2 by 2 blocks.")
    left, right = 250, 710
    for x, who, colour in [(left, "Player 1's machine", "one"), (right, "Player 2's machine", "two")]:
        s.rect(x - 110, 96, 220, 40, "surface", colour, width=2)
        s.text(x, 121, who, size=14, weight=700, fill=colour, anchor="middle")
        s.line(x, 136, x, 590, "line", 2, dash="2 6")

    def note(y, rows):
        for x in (left, right):
            anchor, at = ("end", x - 16) if x == left else ("start", x + 16)
            s.lines(at, y, rows, step=17, size=12.5, fill="dim", anchor=anchor)

    def message(y, name, size, what, both=True):
        s.arrow(left + 8, y, right - 8, y, "one")
        s.arrow(right - 8, y + 16, left + 8, y + 16, "two")
        mid = (left + right) / 2
        s.text(mid, y - 12, name, size=14, weight=700, anchor="middle")
        s.text(mid, y + 38, what, size=12.5, fill="dim", anchor="middle")
        s.rect(mid - 44, y + 46, 88, 22, "panel", round_=11)
        s.text(mid, y + 62, size, size=12.5, weight=600, anchor="middle", mono=True)

    note(170, ["Lists the tiles its", "units can see, and", "blinds each one"])
    message(196, "1. Ask", "10.3 kB", "320 blinded tiles: always 320, whatever is in sight")
    note(300, ["Blinds the asker's tiles", "again with its own secret,", "and seals a packet for each", "tile it has something on"])
    message(332, "2. Answer", "23.0 kB", "the 320 tiles back, and 96 sealed packets: always 96")
    note(450, ["Opens the packets for", "tiles both hold. The rest", "stay shut, and the other", "never learns which opened"])
    message(482, "3. Turn message", "105 B", "a salted hash of its whole state, its shots, whether it has lost")
    s.text(W / 2, 606, "Every message is signed. A test runs every second turn, 0.4 s apart; the turns between send only the turn message.", size=12.5, fill="dim", anchor="middle")
    return s.out()


def exchange(theme):
    """The arithmetic for one tile."""
    s = Svg(theme, 560, "How one tile is tested", "Player 1 can see tile x. Player 2 has a tank on tile y. Neither tile crosses the wire.")
    cols = [(32, "Player 1 (looking)", "one"), (344, "On the wire", "gold"), (656, "Player 2 (looked at)", "two")]
    for x, name, colour in cols:
        s.rect(x, 96, 272, 400, "panel")
        s.text(x + 16, 124, name, size=14, weight=700, fill=colour)

    def step(col, y, formula, rows):
        x = cols[col][0]
        s.rect(x + 12, y, 248, 30, "surface", "line", round_=5)
        s.text(x + 136, y + 21, formula, size=14, mono=True, anchor="middle", weight=600)
        s.lines(x + 16, y + 48, rows, step=17, size=12.5, fill="dim")

    def cross(y, forward, words):
        x1, x2 = (304, 656) if forward else (656, 304)
        s.arrow(x1 + 6, y, x2 - 6, y, "one" if forward else "two")
        s.text(480, y - 9, words, size=13, mono=True, anchor="middle", weight=600)

    step(0, 140, "r · H(x)", ["Hashes its tile to a point on the", "curve and blinds it with a fresh", "secret r"])
    cross(155, True, "r · H(x)")
    step(2, 140, "b · r · H(x)", ["Multiplies by its own secret b.", "It cannot tell what x is"])
    cross(215, False, "b · r · H(x)")
    step(0, 240, "b · H(x)", ["Takes r off again. This is what", "Player 2 would make of tile x"])

    step(2, 300, "b · H(y)", ["For its own tile y: a tag and a", "key, both made from this point"])
    s.rect(668, 386, 248, 30, "surface", "line", round_=5)
    s.text(792, 407, "tag(y), sealed packet", size=14, mono=True, anchor="middle", weight=600)
    s.lines(672, 434, ["The packet says: a tank, its", "health. Sealed under the key"], step=17, size=12.5, fill="dim")
    cross(401, False, "tag(y), packet")

    s.rect(44, 386, 248, 30, "surface", "good", round_=5, width=2)
    s.text(168, 407, "x = y ?  tag(x) = tag(y)", size=14, mono=True, anchor="middle", weight=600)
    s.lines(48, 434, ["Same tile, same point: the tag", "matches and the key opens the", "packet. Otherwise it stays shut"], step=17, size=12.5, fill="dim")

    s.text(W / 2, 524, "Player 1 learns what is on the tiles both hold, and nothing about the rest of Player 2's tiles.", size=13, anchor="middle")
    s.text(W / 2, 544, "Player 2 learns nothing: not which tiles were asked about, and not which packets opened.", size=13, anchor="middle")
    return s.out()


def audit(theme):
    """How a cheat is found afterwards."""
    s = Svg(theme, 520, "How a cheat is found", "A client that lies inside the protocol is not stopped at once. It is named afterwards, with the turn.")
    s.rect(32, 96, 432, 392, "panel")
    s.text(52, 126, "During the match", size=17, weight=700)
    s.rect(500, 96, 428, 392, "panel")
    s.text(520, 126, "After the match", size=17, weight=700)

    def box(x, y, w, h, title, rows, stroke="line", fill="surface"):
        s.rect(x, y, w, h, fill, stroke, width=2 if stroke != "line" else 1.5)
        s.text(x + 14, y + 24, title, size=13.5, weight=700, fill=stroke if stroke != "line" else "text")
        s.lines(x + 14, y + 44, rows, step=17, size=12.5, fill="dim")

    box(52, 148, 392, 84, "Before the first turn", ["Each player signs a greeting that commits to a secret", "master key. Every secret of every turn comes from it."])
    s.arrow(248, 232, 248, 256)
    box(52, 258, 392, 84, "Every message is signed", ["38 MB crossed in a four-minute game: asks, answers", "and a hash of each machine's whole state every turn."])
    s.arrow(248, 342, 248, 366)
    box(52, 368, 392, 100, "The record", ["A hash and a signature for each message, 96 bytes.", "Under half a megabyte for that game. Either player", "keeps it, or anyone who watched the wire."])

    box(520, 148, 388, 66, "Both players show their key and orders", ["About 6 kB each. The signing key stays secret."])
    s.arrow(714, 214, 714, 236)
    box(520, 238, 388, 84, "A referee plays both machines again", ["From the keys and orders it works out every byte an", "honest machine sends, and hashes each message."])
    s.arrow(714, 322, 714, 344)
    box(520, 346, 388, 50, "Compares each hash with the signed one", [])
    s.arrow(620, 396, 620, 418)
    s.arrow(808, 396, 808, 418)
    s.rect(520, 420, 186, 50, "surface", "good", width=2)
    s.text(613, 441, "Honest", size=14, weight=700, fill="good", anchor="middle")
    s.text(613, 459, "the result stands", size=12.5, fill="dim", anchor="middle")
    s.rect(722, 420, 186, 50, "surface", "bad", width=2)
    s.text(815, 441, "Fraud", size=14, weight=700, fill="bad", anchor="middle")
    s.text(815, 459, "player, turn and message", size=12.5, fill="dim", anchor="middle")
    return s.out()


def test_time(theme):
    """Each machine's work for one sight test."""
    data, limit = FIGURES["test_ms"], FIGURES["between_tests_ms"]
    s = Svg(theme, 380, "Each machine's work for one sight test", "Milliseconds, on average. A test runs every 400 ms, so a bar must stay well short of the line.")
    x0, x1, top, step = 300, 880, 110, 56
    scale = (x1 - x0) / 440
    for tick in range(0, 401, 100):
        x = x0 + tick * scale
        s.line(x, top - 6, x, top + step * len(data), "line", 1)
        s.text(x, top + step * len(data) + 20, f"{tick} ms", size=12, fill="dim", anchor="middle")
    for at, (name, ms, source) in enumerate(data):
        y = top + at * step
        s.text(x0 - 14, y + 22, name, size=13.5, anchor="end")
        s.text(x0 - 14, y + 39, source, size=11.5, fill="dim", anchor="end")
        w = ms * scale
        s.add(f'<path d="M{x0},{y + 8} h{w - 4} a4,4 0 0 1 4,4 v20 a4,4 0 0 1 -4,4 h-{w - 4} z" fill="{s.c["s1"]}"/>')
        if ms > limit - 60:
            # Too near the line to be read beyond its bar: inside the bar's end.
            s.text(x0 + w - 10, y + 27, f"{ms} ms", size=13.5, weight=700, fill="on", anchor="end")
        else:
            s.text(x0 + w + 8, y + 27, f"{ms} ms", size=13.5, weight=600)
    x = x0 + limit * scale
    s.line(x, top - 14, x, top + step * len(data), "text", 2, dash="6 5")
    s.text(x, top - 20, "the next test is due", size=12, anchor="middle", weight=600)
    return s.out()


def by_cells(theme):
    """One sight test by how much is in sight."""
    cells, series = FIGURES["cells"], FIGURES["by_cells"]
    s = Svg(theme, 500, "One sight test, by how many tiles are in sight", "Milliseconds for each machine, on a cloud machine. Twice the tiles is twice the work; cores share it.")
    x0, x1, y0, y1 = 80, 720, 400, 110
    xs = [x0 + at * (x1 - x0) / (len(cells) - 1) for at in range(len(cells))]

    def y_of(ms):
        return y0 - ms * (y0 - y1) / 450

    for tick in range(0, 401, 100):
        s.line(x0, y_of(tick), x1, y_of(tick), "line", 1)
        s.text(x0 - 10, y_of(tick) + 4, f"{tick}", size=12, fill="dim", anchor="end")
    s.text(x0 - 10, y1 - 14, "ms", size=12, fill="dim", anchor="end")
    for x, count in zip(xs, cells):
        s.text(x, y0 + 22, f"{count:,}", size=12, fill="dim", anchor="middle")
    s.text((x0 + x1) / 2, y0 + 46, "tiles in sight (the padded size of the set)", size=12.5, fill="dim", anchor="middle")
    s.line(x0, y_of(400), x1, y_of(400), "text", 2, dash="6 5")
    s.text(x0 + 8, y_of(400) - 8, "the next test is due (400 ms)", size=12, weight=600)
    for (name, values), colour in zip(series, ["s2", "s1", "s3"]):
        points = [(x, y_of(v)) for x, v in zip(xs, values) if v is not None]
        path = " ".join(f"{'M' if at == 0 else 'L'}{x:.1f},{y:.1f}" for at, (x, y) in enumerate(points))
        s.add(f'<path d="{path}" fill="none" stroke="{s.c[colour]}" stroke-width="2" stroke-linejoin="round"/>')
        for x, y in points:
            s.add(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="4.5" fill="{s.c[colour]}" stroke="{s.c["surface"]}" stroke-width="2"/>')
        x, y = points[-1]
        last = [v for v in values if v is not None][-1]
        # The top line ends beside the dashed one, so its name sits a little lower.
        y += 22 if last > 300 else 0
        s.add(f'<circle cx="{x + 16:.1f}" cy="{y - 4:.1f}" r="5" fill="{s.c[colour]}"/>')
        s.text(x + 28, y, name, size=13, weight=600)
        s.text(x + 28, y + 17, f"{last} ms at {cells[len(points) - 1]:,}", size=12, fill="dim")
    s.text(x0, 478, "The browser was not run at 2,048 tiles. On 2 by 2 blocks a sight of 2,048 tiles is about 512 blocks.", size=12, fill="dim")
    return s.out()


def bytes_sent(theme):
    """What crosses the wire."""
    sent, crossed = FIGURES["sent"], FIGURES["crossed"]
    s = Svg(theme, 430, "What crosses the wire", "Nearly all of it is the sight test. Orders never cross at all: each machine plays its own.")
    s.text(32, 112, "Each machine sends, in kB a second", size=14, weight=700)
    x0, scale = 190, 2.6
    for at, (name, rate) in enumerate(sent):
        y = 128 + at * 44
        s.text(x0 - 14, y + 23, name, size=13.5, anchor="end")
        w = rate * scale
        s.add(f'<path d="M{x0},{y + 6} h{w - 4} a4,4 0 0 1 4,4 v20 a4,4 0 0 1 -4,4 h-{w - 4} z" fill="{s.c["s1"]}"/>')
        megabits = rate * 8 / 1000
        s.text(x0 + w + 8, y + 25, f"{rate} kB/s  (about {megabits:.1f} megabits)", size=13.5, weight=600)

    total = sum(amount for _, amount in crossed)
    s.text(32, 258, f"A whole game in the browser on 2 by 2 blocks: {total / 1000:.1f} MB crossed in 3 minutes 47 seconds", size=14, weight=700)
    x, width = 32, W - 64
    for (name, amount), colour in zip(crossed, ["s1", "s2", "s3"]):
        w = max(width * amount / total - 2, 3)
        s.rect(x, 276, w, 44, colour, round_=4)
        if w > 120:
            s.text(x + 12, 303, f"{amount / 1000:.1f} MB · {100 * amount / total:.0f}%", size=13.5, fill="on", weight=700)
        x += w + 2
    x = 32
    for (name, amount), colour in zip(crossed, ["s1", "s2", "s3"]):
        s.rect(x, 340, 14, 14, colour, round_=3)
        label = name if amount / total > 0.1 else f"{name}: {amount / 1000:.1f} MB · {100 * amount / total:.1f}%"
        s.text(x + 22, 352, label, size=13)
        x += 250
    s.text(32, 392, "The record of that game, a hash and a signature for each message, is under half a megabyte.", size=12.5, fill="dim")
    s.text(32, 410, "Every message of a kind is the same length whatever is in it, so its size says nothing about what a player has.", size=12.5, fill="dim")
    return s.out()


DRAWINGS = {
    "holds": holds,
    "sight-turn": sight_turn,
    "exchange": exchange,
    "audit": audit,
    "test-time": test_time,
    "by-tiles": by_cells,
    "bytes": bytes_sent,
}


def main():
    wanted = {}
    for name, draw in DRAWINGS.items():
        wanted[f"{name}.svg"] = draw("light")
        wanted[f"{name}-dark.svg"] = draw("dark")
    if "--check" in sys.argv:
        stale = [name for name, text in wanted.items() if not (OUT / name).is_file() or (OUT / name).read_text() != text]
        if stale:
            sys.exit(f"docs/figures is stale ({', '.join(stale)}): run python3 tools/figures/figures.py")
        print(f"{len(wanted)} figures are as the script draws them")
        return
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text in wanted.items():
        (OUT / name).write_text(text)
    print(f"wrote {len(wanted)} figures to {OUT}")


if __name__ == "__main__":
    main()
