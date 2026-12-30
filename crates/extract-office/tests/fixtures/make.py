"""Makes the Office files in this folder. All text is invented for these tests.

Each file is written twice, by a Python library and by LibreOffice, because every program writes the
format a little differently. Needs python-docx, openpyxl, python-pptx and LibreOffice:

    python make.py <this folder>
"""

import datetime
import subprocess
import sys
import tempfile
from pathlib import Path

import docx
import openpyxl
import pptx

target = Path(sys.argv[1]).resolve()


def word(path):
    document = docx.Document()
    document.add_paragraph("Words before any heading.")
    document.add_heading("Payment terms", level=1)
    document.add_paragraph("The invoice is due within thirty days.")
    document.add_heading("नवीनीकरण", level=2)
    document.add_paragraph("यह अनुबंध हर साल नवीनीकृत होता है।")
    table = document.add_table(rows=2, cols=2)
    for cell, text in zip(table._cells, ["Item", "Price", "Desk & chair", "1200"]):
        cell.text = text
    document.sections[0].header.paragraphs[0].text = "Confidential draft"
    document.sections[0].footer.paragraphs[0].text = "Printed in Guwahati"
    document.save(path)


def excel(path):
    book = openpyxl.Workbook()
    sheet = book.active
    sheet.title = "Software"
    sheet.append(["Tool", "Renewal", "Cost", "Active"])
    sheet.append(["Design tool", datetime.date(2026, 3, 12), 1499.5, True])
    sheet["A5"] = "Total"
    sheet["C5"] = "=C2*2"
    second = book.create_sheet("खर्च & more")
    second["B3"] = "चाय <tea>"
    second["C3"] = datetime.datetime(2026, 4, 1, 14, 30)
    second["C3"].number_format = "yyyy-mm-dd hh:mm"
    book.save(path)


def powerpoint(path):
    show = pptx.Presentation()
    first = show.slides.add_slide(show.slide_layouts[0])
    first.shapes.title.text = "Kickoff"
    first.placeholders[1].text = "Project Brahmaputra"
    second = show.slides.add_slide(show.slide_layouts[1])
    second.shapes.title.text = "Next steps"
    second.placeholders[1].text = "Plan the renewal discussion\nBook a room"
    second.notes_slide.notes_text_frame.text = "Mention the budget"
    third = show.slides.add_slide(show.slide_layouts[5])
    third.shapes.title.text = "योजना"
    table = third.shapes.add_table(1, 2, 0, 0, 3000000, 500000).table
    table.cell(0, 0).text = "Owner"
    table.cell(0, 1).text = "Darjeeling office"
    # Move the last slide to the front: file names and slide order now differ.
    order = show.slides._sldIdLst
    order.insert(0, order[-1])
    show.save(path)


with tempfile.TemporaryDirectory() as folder:
    for make, name in [(word, "word.docx"), (excel, "excel.xlsx"), (powerpoint, "powerpoint.pptx")]:
        path = Path(folder) / name
        make(path)
        kind = path.suffix[1:]
        (target / f"python.{kind}").write_bytes(path.read_bytes())
        out = Path(folder) / "out"
        profile = f"-env:UserInstallation=file://{folder}/profile"
        # The same content again in the format from before 2007.
        for kind in [kind, kind[:-1]]:
            subprocess.run(
                ["soffice", profile, "--headless", "--convert-to", kind, "--outdir", out, path],
                check=True,
            )
            made = out / f"{path.stem}.{kind}"
            (target / f"libreoffice.{kind}").write_bytes(made.read_bytes())
