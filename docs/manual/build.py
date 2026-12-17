"""Build docs/INGODVDO-Manual-QA.pdf (Thai) and docs/INGODVDO-Manual-QA.en.pdf (English)
from docs/manual/manual.html and manual.en.html.

Needs Google Chrome and PyMuPDF (pip install pymupdf).
Pass 1 prints the PDF, pass 2 writes the page numbers into the contents
and prints again, then the bookmark titles are tidied.

    python docs/manual/build.py
"""
import pathlib
import re
import subprocess
import tempfile

import pymupdf

HERE = pathlib.Path(__file__).resolve().parent
EDITIONS = [
    ("manual.html", "INGODVDO-Manual-QA.pdf", "INGODVDO · คู่มือการใช้งาน และ Q&A"),
    ("manual.en.html", "INGODVDO-Manual-QA.en.pdf", "INGODVDO · User guide and Q&A"),
]
CHROME = r"C:\Program Files\Google\Chrome\Application\chrome.exe"


def render(html: pathlib.Path, pdf: pathlib.Path) -> None:
    subprocess.run(
        [CHROME, "--headless=new", "--disable-gpu", "--no-pdf-header-footer",
         "--generate-pdf-document-outline", "--allow-file-access-from-files",
         f"--print-to-pdf={pdf}", html.as_uri()],
        check=True, capture_output=True)


def build(source: str, target: str, title: str) -> None:
    SRC, OUT = HERE / source, HERE.parent / target
    render(SRC, OUT)
    doc = pymupdf.open(OUT)
    pages = {}
    for page in doc:
        for link in page.get_links():
            if link.get("nameddest"):
                pages[link["nameddest"]] = link["page"] + 1
    doc.close()

    html = SRC.read_text(encoding="utf-8")
    html = re.sub(
        r'href="#(\w+)">(.*?)<span class="pg">\d*</span>',
        lambda m: f'href="#{m[1]}">{m[2]}<span class="pg">{pages.get(m[1], "")}</span>',
        html)
    with tempfile.NamedTemporaryFile("w", suffix=".html", dir=HERE, delete=False,
                                     encoding="utf-8") as tmp:
        tmp.write(html)
    tmp_path = pathlib.Path(tmp.name)
    try:
        render(tmp_path, OUT)
    finally:
        tmp_path.unlink()

    doc = pymupdf.open(OUT)
    toc = []
    for level, title, page in doc.get_toc():
        half = len(title) // 2
        if len(title) % 2 == 0 and title[:half] == title[half:]:
            title = title[:half]
        toc.append([level, title, page])
    doc.set_toc(toc)
    doc.set_metadata({"title": title,
                      "author": "INGODSTUDIO", "subject": "INGODVDO user guide and Q&A"})
    doc.saveIncr()
    print(f"{OUT} · {doc.page_count} pages · {len(toc)} bookmarks")


def main() -> None:
    for edition in EDITIONS:
        build(*edition)


if __name__ == "__main__":
    main()
