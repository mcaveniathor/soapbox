"""Check the book's rendered links, including chapter anchors and local API paths."""

import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit


class Page(HTMLParser):
    def __init__(self, html):
        super().__init__()
        self.ids = set()
        self.links = []
        self.feed(html)

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "img" and "src" in attrs:
            self.links.append(attrs["src"])
        if tag == "a" and "href" in attrs:
            self.links.append(attrs["href"])


def check(site):
    # The Markdown renderer writes one file per chapter, without rustdoc
    # pages or mdBook's print, search and error pages.
    chapters = {}
    for source in site.glob("*.md"):
        body = source.read_text()
        if "{{#include" in body:
            sys.exit(f"Unresolved include in {source}")
        html = source.with_suffix(".html")
        chapters[html] = Page(html.read_text())

    if not chapters or not (site / "index.html").is_file():
        sys.exit("Missing book output")
    errors = []
    for path, page in chapters.items():
        for href in page.links:
            url = urlsplit(href)
            if url.scheme or url.netloc:
                continue
            target = path.parent / unquote(url.path) if url.path else path
            if target.is_dir():
                target /= "index.html"
            if not target.is_file() or (
                url.fragment and target in chapters and unquote(url.fragment) not in chapters[target].ids
            ):
                errors.append(f"{path.name} links to missing {href}")
    if errors:
        sys.exit("\n".join(errors))
    print(f"Checked {len(chapters)} chapters in {site}")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
