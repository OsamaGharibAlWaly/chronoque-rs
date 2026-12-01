"""Convert every SVG in docs/ to a PNG beside it, keeping the SVGs."""
from pathlib import Path
from svglib.svglib import svg2rlg
from reportlab.graphics import renderPM

DOCS = Path(__file__).resolve().parent.parent / "docs"
for svg in sorted(DOCS.glob("*.svg")):
    drawing = svg2rlg(str(svg))
    out = svg.with_suffix(".png")
    renderPM.drawToFile(drawing, str(out), fmt="PNG", dpi=150)
    print(f"{svg.name} -> {out.name} ({drawing.width}x{drawing.height} @150dpi)")
