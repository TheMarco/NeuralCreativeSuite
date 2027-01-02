#!/usr/bin/env python3
"""Build one portable, account-free Neural Creative Suite site from checked-out sources."""
import os, json, html, re, shutil, sys
import reader
import credits
from pathlib import Path
from urllib.parse import urlsplit

SOURCE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("NEURAL_HUB", SOURCE.parent))
sys.path.insert(0, str(SOURCE.parent / "scripts"))
from manual_sections import native_chapters, variant

OUT = Path(os.environ.get("SUITE_OUT", ROOT / "target/site"))
INPUTS = Path(os.environ.get("SUITE_INPUTS", ROOT / "target/site-inputs"))
PROJECTS = {
    "video": ("OVP Studio", "OVP-Studio", "0.9.0", "0.10.0", "icon.png", "neural-hub"),
    "image": ("NeuralChroma", "NeuralChroma", "1.7.3", "1.8.0", "neuralchroma-icon.png", "neural-hub"),
    "vector": ("NeuralVektor", "Neural-Vektor", "1.1.0", "1.2.0", "emblem.png", "neural-hub"),
    "audio": ("Audacity Studio", "Audacity-Studio", "4.1.1", "4.2.0", "pulse.png", "neural-hub"),
}
OUT.mkdir(parents=True, exist_ok=True)
def write(name,text):
    path = OUT/name
    path.parent.mkdir(exist_ok=True, parents=True)
    path.write_text(text, encoding="utf-8")
def copy(item,destination):
    dest = OUT/destination
    dest.parent.mkdir(parents=True,exist_ok=True)
    if item.is_dir():
        shutil.copytree(item,dest,dirs_exist_ok=True,ignore=shutil.ignore_patterns(".DS_Store","*.map"))
    else: shutil.copyfile(item,dest)
def plain(text):
    return " ".join(html.unescape(re.sub("<[^>]+>", " ", text)).split())
def clean(text,limit=245):
    value = plain(text)
    if len(value) <= limit: return value
    return value[:limit-1].rsplit(" ",1)[0] + "…"

sites={}
roots={"hub":ROOT}
for key,(_,repo,*_) in PROJECTS.items():
    roots[key] = Path(os.environ.get("SUITE_"+key.upper(),INPUTS/repo))
    root = roots[key]/"website"
    sites[key] = root/"dist" if key=="video" else root
for filename in ("suite.png","styles.css","site.js","mark.png","favicon.png","hub.png","credits.js","credits.css"):
    copy(SOURCE/filename,"assets/"+filename)
# The signed Mac archives contain the manuals. Their embedded copy links to
# checksums online so the ZIPs never recursively contain their own hashes.
embedded = os.getenv("SUITE_EMBEDDED") == "1"
mac_index = json.loads((SOURCE/"macos-updates.json").read_text())
if embedded: mac_index["releases"] = []
write("macos-updates.json", json.dumps(mac_index,indent=2)+"\n")
mac_entries = {entry["product"]: entry for entry in mac_index["releases"]}
mac_products = {"video":("ovp","OVP-Studio","27.0"),"audio":("audacity","Audacity-Studio","14.0"),
                "image":("chroma","NeuralChroma-Mac","15.0"),"vector":("vektor","NeuralVektor","27.0")}
suite_release = "https://github.com/TheMarco/NeuralCreativeSuite/releases/"
suite_tag = "v0.2.6"
if not embedded:
    # Public OAuth client metadata for providers that support hosted registration.
    copy(SOURCE/"neural-hub.json","neural-hub.json")
    copy(SOURCE/"desktop-updates.json","desktop-updates.json")
    assert set(mac_entries)=={"hub","ovp","audacity","chroma","vektor"}
    assert mac_entries["hub"]["version"] == "0.2.0"
    assert mac_entries["hub"]["build"] == "20"
    assert mac_entries["chroma"]["build"] == "1.8.4"
    assert all(row["hubBuild"] == mac_entries["hub"]["build"] for row in mac_entries.values())
    assert all(row["tag"] == suite_tag for row in mac_entries.values())
copy(SOURCE/"connections.png","guides/hub/connections.png")
copy(ROOT/"licenses/help/LFM-Open-License-v1.0.txt","assets/LFM-Open-License-v1.0.txt")
copy(SOURCE/"apps.png","guides/hub/apps.png")
copy(sites["vector"]/"assets/fonts","assets/fonts")
copy(sites["vector"]/"assets/Lucide-LICENSE.txt","assets/Lucide-LICENSE.txt")
copy(sites["video"]/"assets/Tabler-LICENSE.txt","assets/Tabler-LICENSE.txt")
topics=[]
downloads={}
terms={}
def index_headings(key,source):
    body=reader.part(source,r'<article\b[^>]*>(.*?)</article>')
    pattern=r'(?:<section id="([^"]+)"[^>]*>\s*<h2[^>]*>(.*?)</h2>|<h[34]\b[^>]*?\bid="([^"]+)"[^>]*>(.*?)</h[34]>)'
    matches=list(re.finditer(pattern,body,re.S))
    chapter=''
    for i,m in enumerate(matches):
        anchor,title=m.groups()[:2] if m.group(1) else m.groups()[2:]
        if anchor.startswith('letter-'): continue
        title=plain(title)
        if m.group(1):chapter=title
        if title in ('Mac','Windows and Linux'):title=chapter+' · '+title
        end=matches[i+1].start() if i+1<len(matches) else len(body)
        snippet=body[m.end():end]
        snippet=re.sub(r'<p class="(?:to-hub|chapter-number)">.*?</p>', '',snippet)
        snippets=re.findall(r'data-keywords="([^"]+)"',m[0])
        words=plain(' '.join(snippets)+' '+snippet).lower()
        terms[key+'/'+anchor]=words
        topics.append([key,anchor,title,clean(snippet,180)])

def releases(key,repo,version):
    data={}
    for system in ('mac','windows','linux'):
        if system == "mac":
            role, stem, minimum = mac_products[key]
            row = mac_entries.get(role)
            current = PROJECTS[key][3]
            if row:
                assert row["version"] == current and row["minimumMacOS"] == minimum
            name = f"Install-{stem}-{current}-macOS-arm64.zip"
            asset = dict(name=name,kind="zip",url=suite_release+"download/"+suite_tag+"/"+name,
                         digest="sha256:"+row["sha256"] if row else None, size=row["bytes"] if row else None)
            data[system] = dict(version=current,release=suite_release+"tag/"+suite_tag,files=[asset],
                                minimum=minimum.removesuffix(".0"), build=row["build"] if row else None)
            continue
        tag='desktop-v0.5.1' if key=='audio' and system!='mac' else 'v'+version
        release=json.loads((SOURCE/(repo+'-'+tag+'.json')).read_text())
        url="https://github.com/TheMarco/"+repo+"/releases/"
        assert release['url']==url+'tag/'+tag and not release['draft'],(repo,tag)
        suffixes={'mac':['.dmg'],'windows':['-setup.exe','-windows-x64.zip','.msi'],'linux':['.deb','.AppImage']}[system]
        files=[]
        for ext in suffixes:
            for asset in release['assets']:
                if not asset['name'].endswith(ext):continue
                assert asset['url']==url+'download/'+tag+'/'+asset['name'] and asset['state']=='uploaded'
                assert re.fullmatch(r"sha256:[a-f0-9]{64}",asset["digest"])
                kind=asset['name'].rsplit('.',1)[1]
                files.append(dict(kind=kind,**asset))
        assert files,(system,key)
        data[system]=dict(version=tag.split('v')[-1],release=release['url'],files=files)
    return data

def route_links(key,source,repo):
    home='https://themarco.github.io/'+repo+'/'
    def route(m):
        link=m[1]
        if link in ('../assets/north-atlantic.zip','../assets/Afterglow.zip'):
            return m[0]
        if link.startswith(('../spec/', '../files/','../format/')) or (link.startswith('../assets/') and link.endswith(('.mp4','.zip','.wav'))):
            link=home+link[3:]
        elif link.startswith(('../index.html','../#')) or link=='../':
            anchor=link.partition('#')[2]
            if anchor in ('download','desktop-downloads','get'): link='../../../index.html#download-'+key
            elif anchor in ('','studio'):link='../../../index.html#app-'+key
            elif anchor in ('faq','source'):link='../../../index.html#'+anchor
            elif anchor=='whats-new':link='#whats-new'
            else:link=home+'#'+anchor
        return 'href="'+link+'"'
    return re.sub(r'href="(\.\./[^"]*)"',route,source)

def mac_reference(editor):
    """Publish the same Mac text that powers Ask. Only escape and format it."""
    def heading(anchor, title, terms):
        label = html.escape(" ".join(terms), quote=True)
        return f'<h3 id="{html.escape(anchor, quote=True)}" data-keywords="{label}">{html.escape(title)}</h3>'

    topics = variant(json.loads((editor / "guides/lessons.json").read_bytes()), "mac")["topics"]
    parts = ['<section id="mac-walkthroughs" data-exclusive="mac"><h2>Mac walkthroughs</h2>',
             '<p>In the Mac editor, open Help and choose Ask. Select a walkthrough and choose Show me to find the controls.</p>']
    for topic in topics:
        parts.append(heading("mac-ask-" + topic["id"], topic["title"], topic["phrases"]))
        parts.append("<p>" + html.escape(topic["summary"]) + "</p><ol>")
        for step in topic["steps"]:
            parts.append("<li>" + html.escape(step["instruction"]) + "</li>")
        parts.append("</ol>")
    parts.append('</section><section id="mac-reference" data-exclusive="mac"><h2>Mac quick reference</h2>')
    for anchor, title, terms, passages in native_chapters(editor):
        parts.append(heading("reference-" + anchor, title, terms))
        parts.extend("<p>" + html.escape(passage) + "</p>" for passage in passages)
    return "\n".join(parts) + "</section>"


icons=(sites['video']/'manual/index.html').read_text()
reader.publish_assets(OUT)
for key,(name,repo,current,integrated,icon,hub) in PROJECTS.items():
    site=sites[key]
    root='guides/'+key+'/'
    copy(site/'assets'/icon,'assets/'+key+'.png')
    downloads[key]=releases(key,repo,current)
    source=(site/'manual/index.html').read_text()
    supplement = "" if key == "video" else mac_reference(roots[key])
    page=route_links(key,reader.render(key,source,icons,supplement),repo)
    if key=='image':
        # Check the rendered targets and terms against the editor's current index.
        entries = json.loads(source.split('const DATA = ',1)[1].split(';\n',1)[0])['indexEntries']
        expected = sorted((item['sectionId'],item['term']) for item in entries)
        links = re.findall(r'<dt><a href="#([^"]+)">([^<]+)</a></dt>',page)
        assert sorted((html.unescape(k),html.unescape(v)) for k,v in links)==expected
        copy(site/'manual/images',root+'manual/images')
        copy(site/'manual/MANUAL.md',root+'manual/MANUAL.md')
    if key=='audio':
        copy(site/'assets/screens',root+'assets/screens')
        copy(site/'assets/restore/keys.svg',root+'assets/restore/keys.svg')
    if key=='video':
        for file in ('assets/edit.webp','assets/grade.webp','assets/live.webp'):
            copy(site/file,root+file)
    for file in set(re.findall(r'(?:src|href)="\.\./(assets/[^"#]+)',page)):
        assert '..' not in Path(file).parts
        copy(site/file,root+file)
    index_headings(key,page)
    assert any(t[:2]==[key,hub] for t in topics),key
    write(reader.guide_path(key),page)
names=[row["name"] for row in json.loads((ROOT/"catalog/chroma.json").read_text())["providers"]]
names = ["Google Design",*names,"Dreamina","Recraft","ElevenLabs","Suno","Local speech server"]
assert len(set(names))==15
hub=reader.render("hub",(ROOT/"docs/NeuralHubHelp.html").read_text(),icons)
hub=hub.replace('<!-- PROVIDERS -->',''.join('<li>'+html.escape(name)+'</li>' for name in names))
write(reader.guide_path("hub"),hub)
index_headings("hub",hub)
data={"hub":mac_entries.get("hub"),"terms":terms,"apps":PROJECTS,"releases":downloads,"topics":topics,"providers":names}
write("assets/library.js","window.suite = "+json.dumps(data,ensure_ascii=False,separators=(',',':')).replace('<',r'\u003c')+";\n")
document=(SOURCE/"index.html").read_text()
# Keep both large encodes and the player out of the offline manual bundle.
if embedded:
    document=re.sub(r"<!-- WEB -->.*?<!-- /WEB -->","",document,flags=re.S)
else:
    player=(SOURCE/"player.html").read_text().strip()
    # Firefox's speculative loader also fetches posters inside templates.
    document=document.replace("<!-- PLAYER -->",player.replace(" poster="," data-poster="))
    write("film.html",(SOURCE/"film.html").read_text().replace("<!-- PLAYER -->",player))
    for filename in ("film.css","film.js"):
        copy(SOURCE/filename,"assets/"+filename)
    for filename in ("cover.jpg","portrait.jpg","inside-the-edit.mp4","inside-the-edit-portrait.mp4","inside-the-edit.en.vtt"):
        copy(SOURCE/"film"/filename,"assets/film/"+filename)
rows=[]
for key,(name,repo,*_) in PROJECTS.items():
    mac=downloads[key]["mac"]
    link=mac["files"][0]
    rows.append(f'''<article class="release" data-release="{key}" id="download-{key}">
  <div class="release-name"><img src="assets/{key}.png" width="44" height="44" alt=""><div>
    <h3>{name}</h3><a class="version" href="{mac['release']}">v{mac['version']} · macOS {mac['minimum']}+ · Release notes</a></div></div>
  <div class="release-links"><a class="manual" href="guides/{key}/manual/index.html">Manual</a>
    <a class="package" href="{link['url']}" aria-label="Download {name} for Mac">Get ZIP</a>
    <details><summary aria-label="More options for {name}"><svg class="ico"><use href="#more"/></svg></summary>
      <div class="extras"><a href="{mac['release']}">All files and checksums</a></div></details></div>
</article>''')
document=document.replace("<!-- DOWNLOADS -->","\n".join(rows))
write("index.html",document)
print(f"Built {OUT.name} · {len(topics)} guide topics · {len(names)} providers · {sum(len(o['files']) for m in downloads.values() for o in m.values())} verified release assets")

write("credits.html", credits.render(roots))
copy(roots["image"]/"modernization/packaging/THIRD_PARTY_NOTICES.md","assets/NeuralChroma-Notices.md")
for src,name in [(sites["video"].parent.parent/"LICENSE","GPL-3.0.txt"),(sites["video"].parent.parent/"THIRD_PARTY_NOTICES.md","OVP-Notices.md"),(sites["vector"].parent/"NOTICE.md","NeuralVektor-Notices.md"),(sites["audio"].parent/"LICENSE.txt","Audacity-LICENSE.txt")]:
    copy(src,"assets/"+name)
