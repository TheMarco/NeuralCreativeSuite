"""Build local, read-only passages from the manuals in a pinned editor checkout."""
from collections import defaultdict
from html.parser import HTMLParser
import json
import re
import unicodedata


def variant(obj, platform):
    if isinstance(obj, list):
        return [value for part in obj if (value := variant(part, platform)) is not None]
    if isinstance(obj, dict):
        if set(obj) == {"mac", "portable"}:
            return variant(obj[platform], platform)
        return {k: variant(v, platform) for k, v in obj.items()}
    return obj


def clean(text):
    return " ".join(text.split())


def slug(text):
    plain = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode()
    return re.sub("[^a-z0-9]+", "-", plain.lower()).strip("-")[:66]


class Chapters(HTMLParser):
    """Extract reader text only, preserving ordered steps and table rows.

    The vector manual has heading IDs. The audio manual marks sections
    and edition-specific subtrees. Navigation, downloads, embedded code,
    screenshots and controls are not help passages.
    """
    void = {"img", "hr", "input", "source", "br", "wbr", "link", "meta", "area", "col"}
    skip = {"script", "style", "pre", "nav", "figure", "button", "aside", "svg", "thead"}
    non_editor = {"install", "desktop", "install-neuralvektor", "build", "current-limits"}
    blocks = {"h2", "h3", "h4", "p", "li", "tr", "dt", "dd"}

    def __init__(self, app, platform):
        super().__init__()
        self.app = app
        self.edition = "mac" if platform == "mac" else "desktop"
        self.stack = []
        self.rows = []
        self.key = self.title = self.subheading = self.section = ""
        self.block = self.numbered = None

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag in self.void:
            if tag == "br":
                self.handle_data(" ")
            return
        if not self.stack and tag != "article":
            return
        edition = attrs.get("data-exclusive") or attrs.get("data-edition")
        ignore = (self.stack and self.stack[-1][1]) or tag in self.skip or (
            edition is not None and edition != self.edition)
        self.stack.append((tag, bool(ignore)))
        if ignore:
            return
        if tag == "section":
            self.section = attrs.get("id", "")
        elif tag == "ol":
            self.numbered = []
        elif tag in self.blocks and self.block is None:
            self.block = (tag, attrs, [], [])
        elif self.block:
            if tag == "td" and clean("".join(self.block[2])):
                self.block[2].append(" — ")
            if tag == "strong" and not self.block[3] and not clean("".join(self.block[2])):
                self.block[3].append("")

    def handle_data(self, data):
        if self.stack and not self.stack[-1][1] and self.block:
            self.block[2].append(data)
            if self.block[3] and self.stack[-1][0] == "strong" and clean("".join(self.block[2][:-1])) == clean(self.block[3][0]):
                self.block[3][0] += data

    def handle_endtag(self, tag):
        if not self.stack or self.stack[-1][0] != tag:
            return
        _, ignore = self.stack.pop()
        if ignore:
            return
        if tag == "ol" and self.numbered is not None:
            # Keep each ordered procedure intact, even when a later step matches.
            self.append(" ".join(f"{n}. {p}" for n, p in enumerate(self.numbered, 1)), "")
            self.numbered = None
        if self.block and tag == self.block[0]:
            _, attrs, text, prefix = self.block
            self.block = None
            text = clean("".join(text))
            if tag == "h2":
                self.key = attrs.get("id") or self.section
                self.title, self.subheading = text, ""
            elif tag in {"h3", "h4"}:
                self.subheading = "" if "edition-name" in attrs.get("class", "") else text
            elif self.numbered is not None and self.app != "vektor":
                self.numbered.append(text)
            else:
                self.append(text, clean(prefix[0]).strip(".:") if prefix else "")
        if tag in {"section", "article"}:
            self.key = self.subheading = ""

    def append(self, text, label):
        if not text or not self.key or self.key in self.non_editor:
            return
        if self.app == "vektor":
            if self.edition != "mac" and (
                self.key in {"mac-workspace-and-tools", "try-the-new-tools"}
                or label in {"On Mac", "On the Mac"}
                or re.match(r"On (the )?Mac\b|Press A,", text)):
                return
            if text.startswith(("Call a typed operation", "For a large document, pass")):
                return
            if self.key == "mac-workspace-and-tools" and " — " in text:
                label = text.split(" — ", 1)[0]
            if len(label) > 56 or label in {"With a selection", "Without a selection", "On Mac"}:
                label = ""
        else:
            label = ""
        self.rows.append((self.key, self.title, self.subheading, label, text))


def html_manual(app, editor, platform):
    doc = Chapters(app, platform)
    doc.feed((editor / "website/manual/index.html").read_text(encoding="utf-8"))
    doc.close()
    if len(doc.rows) < 25:
        raise ValueError(f"Missing {app} {platform} manual chapters")
    groups = defaultdict(list)
    for key, title, sub, label, text in doc.rows:
        heading = label or sub
        if key == "shortcuts" and " — " in text:
            heading = text.split(" — ", 1)[0]
        suffix = "-" + slug(heading) if heading else ""
        groups[key + suffix, heading, title].append(text)
    for (key, heading, chapter), passages in groups.items():
        # Generic subheadings need their chapter to make sense in isolation.
        if heading in {"Open", "Apply", "Engine", "Cutout", "Art", "Paths", "Recovery"}:
            yield key, f"{chapter} · {heading}", [heading], passages
        else:
            yield key, heading or chapter, [], passages


def chroma_desktop(editor):
    source = (editor / "website/manual/index.html").read_text(encoding="utf-8")
    data, _ = json.JSONDecoder().raw_decode(source.split("const DATA = ", 1)[1].lstrip())
    aliases = defaultdict(list)
    for entry in data["indexEntries"]:
        aliases[entry["sectionId"]].append(entry["term"])
    for chapter in data["chapters"]:
        for s in chapter["sections"]:
            passages = []
            if s.get("menuPath"):
                passages.append(" · ".join(filter(None, (s["menuPath"], s.get("shortcut")))))
            if s.get("summary"):
                passages.append(s["summary"])
            if s.get("steps"):
                passages.append(" ".join(f"{i}. {text}" for i, text in enumerate(s["steps"], 1)))
            passages.extend(s.get("paragraphs", []))
            if s.get("callout"):
                passages.append(s["callout"]["body"])
            for row in s.get("table", {}).get("rows", []):
                passages.append(" — ".join(row))
            yield s["id"], s["title"], [*s.get("keywords", []), *aliases[s["id"]]], passages


def native_chapters(editor):
    # These pages describe controls specific to the SwiftUI edition.
    path = editor / "guides/mac-manual.md"
    content = path.read_text(encoding="utf-8")
    for section in re.split(r"^## ", content, flags=re.M)[1:]:
        title, body = section.split("\n", 1)
        keywords = []
        search = re.match(r"\s*<!-- Search: (.+?) -->\n", body)
        if search:
            keywords = search[1].split(" | ")
            body = body[search.end():]
        passages = [clean(p) for p in body.split("\n\n") if p.strip()]
        yield "mac-" + slug(title), title, keywords, passages


def sections(app, editor, platform):
    if platform == "mac":
        yield from native_chapters(editor)
    if app != "chroma":
        yield from html_manual(app, editor, platform)
    elif platform == "portable":
        yield from chroma_desktop(editor)


def build(app, editor, platform):
    result = []
    seen = set()
    for key, title, keywords, passages in sections(app, editor, platform):
        parts = []
        for passage in passages:
            passage = clean(passage)
            if not passage:
                continue
            while len(passage.encode()) > 3800:
                cut = max(passage.rfind(". ", 0, 1200) + 1, 1)
                if cut < 100:
                    cut = max(passage.rfind(" ", 0, 1200), 1)
                parts.append(passage[:cut].strip())
                passage = passage[cut:].strip()
            parts.append(passage)
        for i in range(0, len(parts), 20):
            ident = "manual." + slug(key) + (f"-{i // 20 + 1}" if i else "")
            if ident in seen:
                raise ValueError(f"Duplicate manual section {ident}")
            seen.add(ident)
            result.append({"id": ident, "title": clean(title),
                           "keywords": list(dict.fromkeys(clean(k) for k in keywords if clean(k))),
                           "passages": parts[i:i+20]})
    if not result:
        raise ValueError(f"Empty {app} {platform} manual")
    return result
