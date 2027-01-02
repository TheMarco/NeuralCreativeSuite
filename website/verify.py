"""Check local paths, anchors, navigation, release targets, and all guide index entries."""
from urllib.parse import urlsplit,unquote
from pathlib import Path
from html.parser import HTMLParser
from zipfile import ZipFile
import json,os,re,sys

root = Path(os.getenv("SUITE_OUT",Path(__file__).resolve().parent.parent/"target/site")).resolve()

def check_desktop_index():
    raw = (root / "desktop-updates.json").read_bytes()
    index = json.loads(raw)
    assert len(raw) <= 32768 and set(index) == {"format", "releases"} and index["format"] == 1
    assert isinstance(index["releases"], list) and len(index["releases"]) <= 64
    expected = {"hub": "0.2.0", "ovp": "0.10.0", "vektor": "1.2.0", "chroma": "1.8.0", "audacity": "0.6.0"}
    seen = set()
    for entry in index["releases"]:
        assert set(entry) == {"manifest", "signature"} and re.fullmatch("[a-f0-9]{128}", entry["signature"])
        record = json.loads(entry["manifest"])
        assert set(record) == {"format", "channel", "os", "arch", "packages"}
        assert record["format"] == "neural-desktop-updates-v1" and record["channel"] == "stable"
        assert record["os"] in {"windows","linux"} and record["arch"] in {"x86_64","aarch64"}
        assert {k: v["version"] for k, v in record["packages"].items()} == expected
        assert {role: data["build"] for role, data in record["packages"].items()} == {"hub": 3, "audacity": 2, "chroma": 2, "ovp": 2, "vektor": 1}
        for role, version in record["packages"].items():
            key = (record["os"], record["arch"], role)
            assert key not in seen
            seen.add(key)
            assert set(version) == {"version", "build"} and re.fullmatch(r"[0-9]{1,9}(\.[0-9]{1,9}){0,3}", version["version"])
            assert type(version["build"]) is int and 0 <= version["build"] < 2**32

    assert seen == {(platform, "x86_64", name) for platform in ("windows", "linux") for name in expected}
    base = "https://github.com/TheMarco/NeuralCreativeSuite/releases/download/desktop-v0.2.5/"
    assert {base + name for name in ("Neural-Creative-Suite-0.2.5-Windows-x64.zip",
                                    "Neural-Creative-Suite-0.2.5-Linux-x64.tar.gz", "SHA256SUMS")} <= main.targets
    guide = documents[root/"guides/hub/index.html"]
    assert "windows-linux" in guide.ids
    assert base.rstrip("/").replace("/download/", "/tag/") in main.targets & guide.targets

def check_update_index():
    raw = (root / "macos-updates.json").read_bytes()
    index = json.loads(raw)
    assert len(raw) <= 32768 and set(index) == {"format", "hubProtocol", "releases"}
    assert index["format"] == 1 and index["hubProtocol"] == "1.0" and isinstance(index["releases"], list)
    seen = set()
    for entry in index["releases"]:
        assert set(entry) == {"product", "architecture", "version", "build", "minimumMacOS", "tag",
                              "hubVersion", "hubBuild", "sha256", "bytes", "proof"}
        assert re.fullmatch(r"[a-f0-9]{64}",entry["sha256"]) and re.fullmatch(r"[a-f0-9]{128}",entry["proof"])
        assert type(entry["bytes"]) is int and 0 < entry["bytes"] <= 1_500_000_000
        key = (entry["product"], entry["architecture"])
        assert key[0] in {"hub", "chroma", "vektor", "audacity", "ovp"}
        assert key[1] in {"arm64", "x86_64"} and key not in seen
        seen.add(key)
        for name in ("version", "build", "minimumMacOS", "hubVersion", "hubBuild"):
            assert re.fullmatch(r"[0-9]{1,9}(\.[0-9]{1,9}){0,2}", entry[name])
        assert re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}", entry["tag"])

    return bool(index["releases"])

public=check_update_index()

class Document(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids=set()
        self.targets=set()
        self.text=[]
        self.skip=0
    def handle_data(self,data):
        if not self.skip:self.text.append(data.strip())
    def handle_endtag(self,tag):
        if tag in ("style","script"):self.skip-=1
    def handle_starttag(self,tag,attrs):
        if tag in ("style","script"):self.skip+=1
        values=dict(attrs)
        if "id" in values:
            if values["id"] in self.ids:errors.append((page.name,"duplicate id",values["id"]))
            self.ids.add(values["id"])
        for name in ("src","href","poster"):
            v=values.get(name,"")
            if v:self.targets.add(v)

documents={}
errors=[]
samples={"guides/video/assets/Afterglow.zip","guides/video/assets/north-atlantic.zip"}
film={"assets/film/inside-the-edit.mp4","assets/film/inside-the-edit-portrait.mp4","assets/film/inside-the-edit.en.vtt"}
assets={".css",".js",".jpg",".png",".webp",".svg",".txt",".md",".woff2",".json",".html"}
for path in root.rglob("*"):
    rel=path.relative_to(root).as_posix()
    if path.is_symlink() or any(part.startswith(".") for part in path.relative_to(root).parts):
        errors.append((rel,"hidden file or symlink"))
    if path.is_dir():continue
    if rel in samples:
        with ZipFile(path) as example:
            for item in example.infolist():
                entry=Path(item.filename)
                if entry.is_absolute() or ".." in entry.parts or (not item.is_dir() and entry.suffix not in {".json",".mp4",".wav"}):
                    errors.append((rel,"unexpected project content",item.filename))
    elif public and rel in film:
        with path.open("rb") as media:
            head=media.read(32)
        valid=head.startswith(b"WEBVTT") if path.suffix==".vtt" else head[4:8]==b"ftyp"
        if not valid:errors.append((rel,"invalid media header"))
    elif path.suffix not in assets:
        errors.append((rel,"unexpected file in the website output"))
for page in root.rglob("*.html"):
    markup=page.read_text()
    parsed=Document()
    parsed.feed(markup)
    visible=" ".join(" ".join(parsed.text).split())
    if re.search(r"\b(?:desktop|product|macOS|developer|public|source|local Mac|Mac|suite|Studio|Neural Hub|NeuralVektor|NeuralChroma|Audacity Studio|OVP Studio|shared Help|guided Help) (?:v?\d+\.\d+(?:\.\d+)? )?(?:preview|pilot)\b|\b(?:this preview is unsigned|preview builds?|preview release|the three previews)\b",visible,re.I):
        errors.append((str(page),"unexpected product status label"))
    if "github.com/TheMarco/Neural-Hub" in markup or "codex/neural-hub-preview" in markup:
        errors.append((str(page),"stale repository link"))
    if page.name=="credits.html":
        for marker in ("ArtCraft Team","FilmCraft","craft-libs","Spencer Kimball","Dominic Mazzoni",
                       "Inkscape translators","DPDFNet 8","Depth Anything V2","NovaSR","Demucs",
                       "Liquid AI","OpenVoiceOS","U²-Net","Lucide","Paweł Kuna","Synthetic Beef",
                       "HarfBuzz","libxmlb","libsbsms","WavPack","TwoLAME","libass"):
            if marker not in visible:errors.append(("missing credit",marker))
        if re.search(r"[\w.+-]+@[\w.-]+\.\w+",visible):errors.append(("personal email in credit listing",))
    if 'guides' in page.parts:
        for required in ('navigation','manual-query','manual-topics','matches','contents','zoom'):
            if required not in parsed.ids:errors.append((str(page),"missing manual control",required))
        if 'class="manual-art"' not in markup or 'assets/manual.css' not in markup:
            errors.append((str(page),"missing reading layout"))
    documents[page]=parsed
data=json.loads((root/"assets/library.js").read_text().partition(" = ")[2].strip()[:-1])
assert len(data['terms'])==len(data['topics'])
assert len(data['providers'])==15 and 'Dreamina' in data['providers']
assert len(set(k for k,_,_,_ in data['topics']))==5
manual=(root/"guides/image/manual/index.html").read_text()
assert len(re.findall(r'<dt><a href="#',manual))>=283
assert "hub/local-ai" in data["terms"] and "lfm3" in data["terms"]["hub/local-ai"]
assert len(set(re.findall(r'src="images/([^"]+)"',manual)))==27
main=documents[root/"index.html"]
# The offline manual has no signed feed. Compare its direct links with the
# download page too, so an earlier installer cannot linger in embedded help.
mac_prefix="https://github.com/TheMarco/NeuralCreativeSuite/releases/download/"
def mac_installers(document):
    return {url for url in document.targets if url.startswith(mac_prefix) and url.endswith("-macOS-arm64.zip")}
mac_urls=mac_installers(main)
hub_urls=mac_installers(documents[root/"guides/hub/index.html"])
assert len(hub_urls)==2 and hub_urls <= mac_urls, ("Hub guide download mismatch",hub_urls-mac_urls)
kit,=[url for url in mac_urls if "/Neural-Creative-Suite-" in url]
suite_tag=kit.removeprefix(mac_prefix).split("/")[0]
assert re.fullmatch(r"v[0-9]+[.][0-9]+[.][0-9]+",suite_tag)
assert kit.endswith("/Neural-Creative-Suite-"+suite_tag[1:]+"-macOS-arm64.zip") and kit in hub_urls
assert any("/Install-Neural-Hub-" in url for url in hub_urls)
assert all(url.startswith(mac_prefix+suite_tag+"/") for url in mac_urls)
if public:
    assert {row["tag"] for row in json.loads((root/"macos-updates.json").read_text())["releases"]}=={suite_tag}
if public:
    check_desktop_index()
    client=json.loads((root/"neural-hub.json").read_text())
    assert set(client)=={"client_id","client_name","client_uri","logo_uri","application_type","grant_types",
                         "response_types","token_endpoint_auth_method","redirect_uris"}
    assert client["client_id"]=="https://themarco.github.io/NeuralCreativeSuite/neural-hub.json"
    assert client["application_type"]=="native" and client["token_endpoint_auth_method"]=="none"
    assert client["grant_types"]==["authorization_code"] and client["response_types"]==["code"]
    assert client["redirect_uris"] and all(re.fullmatch(r"http://127\.0\.0\.1/callback/[a-z]+\.[a-z]+",u) for u in client["redirect_uris"])
    assert "film.html" in main.targets and "film-dialog" in main.ids
    for page in (main,documents[root/"film.html"]):
        assert film <= page.targets
    assert (root/"assets/film/portrait.jpg").is_file()
else:
    assert not any((root/path).exists() for path in ("neural-hub.json","desktop-updates.json","film.html","assets/film","assets/film.css","assets/film.js"))
    assert "film-dialog" not in main.ids and "film.html" not in main.targets
main.ids.update("app-"+key for key in data["apps"])
for key,fragment,name,_ in data["topics"]:
    page=root/"guides"/key/("" if key=="hub" else "manual")/"index.html"
    if fragment not in documents[page].ids:errors.append((key,fragment,"missing indexed heading"))
for name,doc in documents.items():
    for value in sorted(doc.targets):
        url=urlsplit(value)
        if url.scheme in ("mailto","https","http","data","tel"):continue
        target=(name.parent/unquote(url.path)).resolve() if url.path else name
        if not target.is_relative_to(root) or not target.is_file():
            errors.append((str(name.relative_to(root)),"missing link",value))
        elif url.fragment and target in documents and unquote(url.fragment) not in documents[target].ids:
            errors.append((str(name.relative_to(root)),"unknown anchor",value))
for css in root.rglob('*.css'):
    for raw in re.findall(r'url\(([^)]+)\)',css.read_text()):
        u=raw.strip(' "\'')
        if not urlsplit(u).scheme and not (css.parent/u).is_file():errors.append((str(css),"missing CSS dependency",u))
for key,channels in data['releases'].items():
    assert set(channels)=={"mac","windows","linux"}
    for osname,channel in channels.items():
        for item in channel["files"]:
            repo="NeuralCreativeSuite" if osname=="mac" else data["apps"][key][1]
            if not str(item["url"]).startswith("https://github.com/TheMarco/"+repo+"/releases/download/"):
                errors.append((key,osname,item["name"]))
for error in errors:print(error)
print(f"{len(documents)} pages, {sum(len(d.targets) for d in documents.values())} distinct references, {len(data['topics'])} searchable anchors, {len(errors)} errors")
sys.exit(1 if errors else 0)
