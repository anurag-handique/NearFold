"""Builds the PDF of the user manual from the chapters beside this file. See EDITING.md."""

import pathlib
import re

import markdown
from weasyprint import HTML

HERE = pathlib.Path(__file__).parent
NAME = re.search(r'PRODUCT_NAME = "([^"]+)"', (HERE / "../../ui/src/shared/product.ts").read_text("utf-8")).group(1)
# Change these two for a new edition.
VERSION = "0.1.0"
DATE = "1 January 2027"
OUT = HERE / f"{NAME}-User-Manual.pdf"

CSS = """
@page { size: A4; margin: 24mm 20mm 22mm; font-family: "Segoe UI", Inter, "Noto Sans", sans-serif;
  @top-left { content: "%NAME% User Manual"; font-size: 8.5pt; color: #6b7280; vertical-align: bottom; padding-bottom: 5mm; }
  @top-right { content: string(chapter); font-size: 8.5pt; color: #6b7280; vertical-align: bottom; padding-bottom: 5mm; }
  @bottom-left { content: "Version %VERSION%"; font-size: 8.5pt; color: #6b7280; }
  @bottom-right { content: counter(page); font-size: 9pt; color: #1c1e21; } }
@page cover { margin: 0; @top-left { content: none } @top-right { content: none } @bottom-left { content: none } @bottom-right { content: none } }
@page front { @top-right { content: none } }
html, body { margin: 0; }
body { font-family: "Segoe UI", Inter, "Noto Sans", "Liberation Sans", sans-serif; font-size: 10.5pt; line-height: 1.5; color: #1c1e21; }
.cover { page: cover; height: 297mm; position: relative; }
.cover .band { background: #2b5f8f; color: white; height: 150mm; padding: 55mm 22mm 0; }
.cover h1 { font-size: 46pt; margin: 0; line-height: 1.1; }
.cover .sub { font-size: 22pt; margin-top: 4mm; }
.cover .text { padding: 14mm 22mm; font-size: 13pt; color: #4b5563; }
.cover .foot { position: absolute; bottom: 20mm; left: 22mm; font-size: 11pt; }
.front { page: front; break-before: page; }
.front h2 { font-size: 20pt; color: #2b5f8f; margin: 0 0 4mm; }
.toc a { display: block; color: inherit; text-decoration: none; }
.toc a::after { content: leader(" . ") target-counter(attr(href), page); }
.toc .c { font-weight: 600; margin-top: 1.1mm; font-size: 10pt; }
.toc .s { padding-left: 9mm; font-size: 8.5pt; color: #4b5563; line-height: 1.24; }
section.chapter { break-before: page; }
h1.ch { font-size: 22pt; color: #2b5f8f; border-bottom: 2px solid #2b5f8f; padding-bottom: 3mm; margin: 0 0 7mm; string-set: chapter content(); }
h2 { font-size: 13.5pt; margin: 7mm 0 2.5mm; break-after: avoid; }
p, li { orphans: 3; widows: 3; }
li { margin-bottom: 1.2mm; }
table { width: 100%; border-collapse: collapse; margin: 3mm 0 5mm; font-size: 9.5pt; }
th { background: #2b5f8f; color: white; text-align: left; }
th, td { border: 1px solid #cfd6de; padding: 1.8mm 2.5mm; vertical-align: top; }
tr { break-inside: avoid; }
tbody tr:nth-child(even) { background: #f3f5f7; }
code { font-family: Consolas, "Liberation Mono", monospace; font-size: 9pt; overflow-wrap: anywhere; }
a { color: #2b5f8f; text-decoration: none; }
figure { margin: 4mm 0 6mm; break-inside: avoid; text-align: center; }
figure img { width: 145mm; border: 1px solid #cfd6de; border-radius: 2mm; }
li figure img { width: 132mm; }
figcaption { font-size: 8.5pt; color: #6b7280; margin-top: 1.5mm; }
"""


def slug(text):
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def build():
    chapters = sorted(HERE.glob("[0-9][0-9]-*.md"))
    numbers = {path.name: number for number, path in enumerate(chapters, 1)}
    toc, body = [], []
    figures = 0
    for number, path in enumerate(chapters, 1):
        html = markdown.markdown(path.read_text("utf-8"), extensions=["tables", "fenced_code", "sane_lists"])
        title = re.search(r"<h1>(.*?)</h1>", html).group(1)
        html = re.sub(r"<h1>.*?</h1>", f'<h1 class="ch" id="c{number}">{number}. {title}</h1>', html, count=1)
        toc.append(f'<a class="c" href="#c{number}">{number}. {title}</a>')
        parts = []

        def heading(match, number=number, parts=parts):
            parts.append(match.group(1))
            key = f"c{number}-{slug(match.group(1))}"
            toc.append(f'<a class="s" href="#{key}">{number}.{len(parts)} {match.group(1)}</a>')
            return f'<h2 id="{key}">{number}.{len(parts)} {match.group(1)}</h2>'

        html = re.sub(r"<h2>(.*?)</h2>", heading, html)
        count = 0

        def figure(match, number=number):
            nonlocal count
            count += 1
            alt, src = match.group(1), match.group(2)
            return f'<figure><img src="{src}" alt="{alt}"><figcaption>Figure {number}.{count}: {alt}</figcaption></figure>'

        html = re.sub(r'<img alt="([^"]*)" src="([^"]*)" />', figure, html)
        html = re.sub(r"<p>\s*(<figure>.*?</figure>)\s*</p>", r"\1", html, flags=re.S)
        figures += count

        def link(match):
            target, words = match.group(1), match.group(2)
            if target in numbers:
                return f'<a href="#c{numbers[target]}">{words} (chapter {numbers[target]})</a>'
            return words

        html = re.sub(r'<a href="([^"#]+)">(.*?)</a>', link, html)
        body.append(f'<section class="chapter">{html}</section>')

    css = CSS.replace("%NAME%", NAME).replace("%VERSION%", VERSION)
    page = f"""<!doctype html><html lang="en"><head><meta charset="utf-8"><title>{NAME} User Manual</title><style>{css}</style></head><body>
<div class="cover"><div class="band"><h1>{NAME}</h1><div class="sub">User Manual</div></div>
<div class="text">Find, understand and organise the files on your own PC.</div>
<div class="foot">Version {VERSION} &middot; {DATE}</div></div>
<div class="front"><h2>About this manual</h2>
<p>This manual is for people who use {NAME}. It describes version {VERSION}, which is <strong>not released yet</strong>.
The last chapter says which parts have not been tried.</p>
<p>Words in <strong>bold</strong> are the words you see on the screen. <strong>Ctrl+K</strong> means: hold Ctrl and press K.</p>
<p>The screenshots show the real app with made-up files. They were taken on Linux, so the window frame and fonts
differ a little on Windows.</p>
<p>{NAME} is free and open source, under the MIT licence or the Apache License 2.0.</p></div>
<div class="front toc"><h2>Contents</h2>{"".join(toc)}</div>
{"".join(body)}</body></html>"""
    HTML(string=page, base_url=str(HERE)).write_pdf(OUT)
    print(f"{OUT.name}: {len(chapters)} chapters, {figures} figures")


if __name__ == "__main__":
    build()
