"""Draws the Overlook app icon (1024x1024 PNG) with Pillow.

A lens ring in signal amber on deep ink, holding a small branch: a trunk with
one branch curving off it. Run: python design/make_icon.py <out.png>
then: npx tauri icon <out.png>
"""

import sys

from PIL import Image, ImageDraw

S = 1024
INK = (14, 18, 30, 255)
AMBER = (255, 178, 36, 255)
PAPER = (244, 240, 230, 255)


def main(out: str) -> None:
    scale = 4  # draw large, downsample for smooth edges
    n = S * scale
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    def px(v: float) -> int:
        return int(v * scale)

    # Rounded-square tile
    d.rounded_rectangle([px(40), px(40), px(984), px(984)], radius=px(220), fill=INK)

    # Lens ring
    cx, cy, r, w = 512, 512, 300, 64
    d.ellipse([px(cx - r), px(cy - r), px(cx + r), px(cy + r)], outline=AMBER, width=px(w))

    # Branch inside the lens: trunk + curved branch + three nodes
    lw = 44
    tx = 450
    d.line([px(tx), px(370), px(tx), px(655)], fill=PAPER, width=px(lw))
    # curve from trunk to the right node (quadratic approximation by segments)
    p0, p1, p2 = (tx, 640), (tx, 450), (585, 430)
    pts = []
    for i in range(41):
        t = i / 40
        x = (1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * p1[0] + t**2 * p2[0]
        y = (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * p1[1] + t**2 * p2[1]
        pts.append((px(x), px(y)))
    d.line(pts, fill=PAPER, width=px(lw), joint="curve")

    def node(x: float, y: float, rad: float, fill) -> None:
        d.ellipse([px(x - rad), px(y - rad), px(x + rad), px(y + rad)], fill=fill)

    node(tx, 370, 44, PAPER)
    node(tx, 655, 44, PAPER)
    node(592, 428, 50, AMBER)

    img = img.resize((S, S), Image.LANCZOS)
    img.save(out)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "icon-source.png")
