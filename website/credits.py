"""Build a readable, offline set of credits from the same sources as the manuals."""
from collections import defaultdict
from html import escape
from pathlib import Path
import ast
import json
import re
import tomllib
import xml.etree.ElementTree as ET
from urllib.parse import quote, urlsplit

HERE = Path(__file__).resolve().parent
REPOS = {
    "image": "NeuralChroma", "video": "OVP-Studio", "vector": "Neural-Vektor",
    "audio": "Audacity-Studio", "hub": "NeuralCreativeSuite",
}
LABELS = {
    "image": "NeuralChroma", "video": "OVP Studio", "vector": "NeuralVektor",
    "audio": "Audacity Studio", "hub": "Neural Hub",
}
BASE = "https://github.com/TheMarco/"
SOURCE_REVISIONS = json.loads((HERE / "sources.json").read_text())


def ref(key, path="", kind="blob"):
    revision = "main" if key == "hub" else SOURCE_REVISIONS[REPOS[key]]
    return BASE + REPOS[key] + "/" + kind + "/" + revision + ("/" + path if path else "")


def link(text, url):
    if not url.startswith(("https://", "http://", "#", "assets/", "guides/")):
        raise ValueError(f"Unexpected credit destination for {text}")
    return f'<a href="{escape(url, quote=True)}">{escape(text)}</a>'


def clean_credit(value):
    """Omit contact details but keep names, diacritics and public handles."""
    value = re.sub(r"<[^>]*>|\[[^\]]*?@[^\]]*?\]|https?://\S+|www\.\S+", "", value)
    value = re.sub(r"\S+@\S+|\S+\s*(?:\[(?:at|AT)\]|\((?:at|AT)\))\s*\S+", "", value)
    value = re.sub(r"\(\s*\)|\[\s*\]", "", value)
    return " ".join(value.split()).strip(" ,;·•–-:\t")


def translations(path):
    # A translation can contain a phrase thanking several people. Preserve its
    # language and grouping instead of guessing which words are family names.
    rows = []
    for f in sorted(path.glob("*.po")):
        raw = f.read_text(encoding="utf-8", errors="replace")
        found = re.search(r'msgid "(?:translator[-_]credits|Translator Credits)"\s+'
                          r'msgstr ((?:"(?:\\.|[^"\\])*"\s*)+)', raw)
        if not found:
            continue
        value = "".join(json.loads(s) for s in re.findall(r'"(?:\\.|[^"\\])*"', found[1]))
        lines = [clean_credit(line) for line in value.splitlines()]
        text = " · ".join(x for x in lines if x and x.lower() != "translator-credits")
        if text:
            rows.append((text, f.stem.replace("_", " · ")))
    if not rows:
        raise ValueError("Missing translator credits in " + str(path))
    return rows


def people(roots):
    chroma, vektor, audio, ovp = (roots[k] for k in ("image", "vector", "audio", "video"))
    groups = []
    gimp = []
    roles = {"author": "Code", "artist": "Artwork", "documenter": "Documentation"}
    for person in ET.parse(chroma / "authors.xml").getroot():
        kind = person.tag.rsplit("}", 1)[-1]
        role = {"creator": "Co-creator", "maintainer": "Maintainer"}.get(kind)
        if not role:
            role = " · ".join(roles[x] for x in person.attrib["role"].split())
        gimp.append((clean_credit(person.text), role))
    groups.append(("image", "GIMP authors, artists and writers", ref("image", "authors.xml"), gimp))
    groups.append(("image", "GIMP translation credits", ref("image", "po", "tree"),
                   translations(chroma / "po")))

    names = [clean_credit(x) for x in (vektor / "AUTHORS").read_text().splitlines() if x.strip()]
    groups.append(("vector", "Inkscape authors", ref("vector", "AUTHORS"), [(n, "") for n in names]))
    translated = []
    for line in (vektor / "TRANSLATORS").read_text().splitlines():
        name = clean_credit(re.split(r"<|,\s*(?:19|20)\d\d", line)[0])
        if name:
            translated.append((name, ""))
    groups.append(("vector", "Inkscape translators", ref("vector", "TRANSLATORS"), translated))

    path = "au3/src/AboutDialog.cpp"
    source = (audio / path).read_text()
    found = re.findall(r"^\s+AddCredit\((.*?)\);", source, re.S | re.M)
    labels = {"roleTeamMember": "Team", "roleContributor": "Contributor",
              "roleEmeritusTeam": "Emeritus team", "roleGraphics": "Web and artwork",
              "roleThanks": "Special thanks"}
    members, libraries = [], []
    for call in found:
        role = call.rsplit(",", 1)[-1].strip()
        if role == "role":  # AddCredit overload forwarding to the full function
            continue
        if role == "roleLibrary":
            entry = re.search(r"\[\[([^\]|]+)\|([^\]]+)\]\]", call)
            if not entry:
                raise ValueError("Unknown library entry in Audacity credits")
            libraries.append((entry[2], "", entry[1]))
            if entry[2] == "lv2":
                libraries.extend((x, "LV2") for x in re.findall(r'^\s*"([\w-]+)"', call, re.M))
            continue
        match = re.match(r'wxT\(("(?:\\.|[^"\\])*")\)', call)
        if not match:
            raise ValueError("Unknown person entry in Audacity credits")
        display = "Co-founder" if "coFounderFormat" in call else labels[role]
        members.append((clean_credit(json.loads(match[1])), display))
    groups.append(("audio", "Audacity team and contributors", ref("audio", path), members))
    groups.append(("audio", "Audacity translation credits", ref("audio", "au3/locale", "tree"),
                   translations(audio / "au3/locale")))
    groups.append(("audio", "Libraries credited by Audacity", ref("audio", path), libraries))
    path = "apps/StudioCredits.json"
    video = json.loads((ovp / path).read_text())
    entries = [(row["name"], row["role"]) for row in video["credits"]]
    groups.append(("video", "OVP Studio collaborators and influences", ref("video", path), entries))
    return groups


def ai_models(roots):
    """Fail on new or changed origins so that a maintainer can credit the export as well."""
    items = json.loads((roots["audio"] / "desktop/stems/models.json").read_text())
    origins = {
        "speech": ("Ceva-IP/DPDFNet", "Ceva · Daniel Rika, Nino Sapir and Ido Gus"),
        "speechHQ": ("Ceva-IP/DPDFNet", "Ceva · Daniel Rika, Nino Sapir and Ido Gus"),
        "isolate": ("Younicorn/voice-isolator-ONNX", "Inworld · ONNX export by Younicorn"),
        "timing": ("spotify/basic-pitch", "Spotify’s Audio Intelligence Lab"),
        "clarity": ("OpenVoiceOS-Model-Exports/novasr", "YatharthS · ONNX export by OpenVoiceOS"),
        **{k: ("set-soft/audio_separation", "Meta’s Demucs team · weights converted by set-soft")
           for k in ("standard", "six", "fine")},
    }
    if set(origins) != {item["id"] for item in items}:
        raise ValueError("Update the credits for the audio model catalog")
    cards = []
    for entry in items:
        path, who = origins[entry["id"]]
        url = urlsplit(entry["url"])
        if not url.path.startswith("/" + path + "/") or url.hostname not in {
            "raw.githubusercontent.com", "huggingface.co", "github.com"
        }:
            raise ValueError("Update the model source for " + entry["engine"])
        links = link("Original model", entry["source"])
        if url.hostname == "huggingface.co" and entry["source"].lower() != ("https://huggingface.co/" + path).lower():
            links += " · " + link("Converted files", "https://huggingface.co/" + path)
        cards.append(("audio", entry["engine"], entry["title"], who, links))
    module = ast.parse((roots["video"] / "scripts/setup_vision.py").read_text())
    weights = next(ast.literal_eval(node.value) for node in module.body if isinstance(node, ast.Assign)
                   and any(isinstance(t, ast.Name) and t.id == "MODELS" for t in node.targets))
    vision = {
        "u2net_human_seg.onnx": ("U²-Net", "Human segmentation", "Xuebin Qin and coauthors · files from rembg",
                                "https://github.com/xuebinqin/U-2-Net", "https://github.com/danielgatis/rembg"),
        "depth.onnx": ("Depth Anything V2 Small", "Depth estimation", "Lihe Yang and coauthors · ONNX Community",
                       "https://github.com/DepthAnything/Depth-Anything-V2",
                       "https://huggingface.co/onnx-community/depth-anything-v2-small"),
    }
    if weights.keys() != vision.keys():
        raise ValueError("Update the credits for the video model catalog")
    for filename, (title, task, who, source, export) in vision.items():
        if not weights[filename][0].startswith(export + "/"):
            raise ValueError("Update the model source for " + title)
        cards.append(("video", title, task, who, link("Original model", source) + " · " + link("Model files", export)))
    return "".join(
        f'<li data-entry data-app="{key}"><span class="model-task">{escape(LABELS[key])} · {escape(task)}</span>'
        f'<h3>{escape(name)}</h3><p>{escape(who)}</p><div class="credit-links">{links}</div></li>'
        for key, name, task, who, links in cards
    )


LOCKS = {
    "hub": ["Cargo.lock", "tools/catalog/package-lock.json"],
    "image": ["modernization/desktop/pnpm-lock.yaml", "modernization/desktop/src-tauri/Cargo.lock"],
    "vector": ["studio/desktop/package-lock.json", "studio/engine/package-lock.json",
               "studio/release/site/package-lock.json", "studio/vectorize/Cargo.lock",
               "studio/desktop/src-tauri/Cargo.lock", "studio/release/mac-deps.json"],
    "audio": ["desktop/package-lock.json", "desktop/src-tauri/Cargo.lock", "swiftui/app/Package.resolved",
              "desktop/stems/requirements.txt"],
    "video": ["Cargo.lock", "apps/desktop/package-lock.json", "scripts/vision.lock",
              "scripts/vision-tracking.lock", "licenses/windows/sources.json"],
}


def packages(path):
    """Read package names, never execute a project or interpret package scripts."""
    text = path.read_text()
    if path.name == "Cargo.lock":
        for dep in tomllib.loads(text)["package"]:
            source = dep.get("source", "")
            if source.startswith("registry+"):
                yield "Rust", dep["name"], "https://crates.io/crates/" + quote(dep["name"])
            elif source.startswith("git+https://"):
                yield "Rust", dep["name"], re.split("[?#]", source[4:])[0].removesuffix(".git")
    elif path.name == "package-lock.json":
        for key, data in json.loads(text)["packages"].items():
            if "node_modules/" in key and not data.get("link"):
                name = data.get("name", key.rsplit("node_modules/", 1)[-1])
                yield "JavaScript", name, "https://www.npmjs.com/package/" + quote(name, safe="/@")
    elif path.name == "pnpm-lock.yaml":
        # Packages have top-level, two-space-indented, optionally quoted keys in pnpm v9.
        block = text.split("\npackages:\n", 1)[1].partition("\nsnapshots:\n")[0]
        for key in re.findall(r"^  (\S.*):(?:\s*\{\})?$", block, re.M):
            name, at, _ = key.strip("'\"").rpartition("@")
            if not at or not re.fullmatch(r"(?:@[\w.-]+/)?[\w.-]+", name):
                raise ValueError("Unexpected package in pnpm lockfile")
            yield "JavaScript", name, "https://www.npmjs.com/package/" + quote(name, safe="/@")
    elif path.name == "Package.resolved":
        for pin in json.loads(text)["pins"]:
            yield "Swift", pin["identity"], pin["location"].removesuffix(".git")
    elif path.name == "mac-deps.json":
        for name in json.loads(text):
            yield "Mac libraries", name, ref("vector", "studio/release/mac-deps.json")
    elif path.name == "sources.json":
        for filename in json.loads(text):
            name = re.sub(r"-(?=\d)[^-]+-\d+\.src\.tar\..*$", "", filename.removeprefix("mingw-w64-"))
            yield "MSYS2 sources", name, ref("video", "licenses/windows/sources.json")
    else:
        for name in re.findall(r"^([a-zA-Z_][\w.-]*)\s*[>=<]", text, re.M):
            yield "Python", name, "https://pypi.org/project/" + quote(name) + "/"


def library_groups(roots):
    inventory = defaultdict(lambda: defaultdict(set))
    sources = []
    mac = json.loads((HERE / "mac-libraries.json").read_text())
    for record in mac.values():
        keys = set(record["apps"])
        if not keys or not keys <= LABELS.keys() or not record["url"].startswith("https://"):
            raise ValueError("Review the Mac library credit for " + record["name"])
        inventory["Mac libraries"][(record["name"], record["url"])].update(keys)
    sources.append('<li><strong>Mac apps</strong> ' +
                   link("Bundled library credits", ref("hub", "website/mac-libraries.json")) + "</li>")
    for key, files in LOCKS.items():
        links = []
        for path in files:
            rows = list(packages(roots[key] / path))
            if not rows:
                raise ValueError("Missing package data from " + path)
            links.append(link(path, ref(key, path)))
            for kind, name, url in rows:
                if kind == "Mac libraries" and name in mac:
                    name, url = mac[name]["name"], mac[name]["url"]
                inventory[kind][(name, url)].add(key)
        sources.append(f'<li><strong>{LABELS[key]}</strong> ' + " · ".join(links) + "</li>")
    groups = []
    for kind, entries in sorted(inventory.items()):
        rows = []
        for (name, url), keys in sorted(entries.items(), key=lambda row: row[0][0].casefold()):
            rows.append((name, " · ".join(LABELS[k] for k in sorted(keys)), url, " ".join(sorted(keys))))
        groups.append(("", kind, "#records", rows))
    return groups, "".join(sources)


def group(key, title, source, entries):
    parts = []
    for row in entries:
        name, role, *extra = row
        if not name or re.search(r"[\w.-]+@[\w.-]+\.\w+", name):
            raise ValueError(f"Review the name in {title} at position {len(parts)+1}")
        text = link(name, extra[0]) if extra else escape(name)
        roles = f'<small>{escape(role)}</small>' if role else ""
        app = extra[1] if len(extra) > 1 else key
        parts.append(f'<li data-entry data-app="{app}"><b dir="auto">{text}</b>{roles}</li>')
    total = len(entries)
    if not total:
        raise ValueError("Missing " + title)
    word = LABELS.get(key, "Packages")
    kind = "translation-list" if "translation credits" in title else "name-list"
    return (f'<details class="roll" data-group><summary><span><small>{word}</small>{escape(title)}</span>'
            f'<span class="group-count" data-total="{total}">{total:,}</span></summary>'
            f'<p class="group-ref">{link("Source records" if source.startswith("#") else "Original credits", source)}</p>'
            f'<ul class="{kind}">' + "".join(parts) + "</ul></details>")


def render(roots):
    page = (HERE / "credits.html").read_text()
    names = people(roots)
    deps, links = library_groups(roots)
    count = sum(len(rec[-1]) for rec in deps)
    print(f"Credits · {sum(len(rec[-1]) for rec in names)} attribution entries · {count} package entries")
    return (page.replace("<!-- ROLL -->", "".join(group(*row) for row in names))
            .replace("<!-- MODELS -->", ai_models(roots))
            .replace("<!-- DEPENDENCIES -->", "".join(group(*row) for row in deps))
            .replace("<!-- SOURCES -->", links))
