"""The five suite guides share OVP Studio's reading layout and one local search implementation.

The adapters below use each upstream editor as the source of truth for its own
documentation. Keep the existing section anchors, including links from app help.
"""
from html import escape, unescape
from pathlib import Path
from string import Template
from guides import audio, video, chroma, hub
import re

HERE = Path(__file__).resolve().parent
LABELS = dict(video="OVP Studio", image="NeuralChroma", vector="NeuralVektor",
              audio="Audacity Studio", hub="Neural Hub")


def guide_path(key):
    return 'guides/'+key+'/'+('' if key == 'hub' else 'manual/')+'index.html'


def icon(name):
    return '<svg class="glyph" aria-hidden="true"><use href="#i-'+name+'"/></svg>'


def text(html):
    return " ".join(unescape(re.sub('<[^>]*>', ' ', html)).split())


def part(document, pattern):
    found = re.search(pattern, document, re.S)
    if not found:
        raise ValueError('Missing expected layout marker ' + pattern)
    return found[1]


def chapters(html):
    """Wrap a sequence of flat heading blocks without rewriting their body."""
    pieces = re.split(r'<h2 id="([^"]+)"[^>]*>(.*?)</h2>', html, flags=re.S)
    assert len(pieces) > 3
    return {key: f'<section id="{key}">\n<h2>{label}</h2>\n{content.strip()}\n</section>'
            for key, label, content in zip(pieces[1::3], pieces[2::3], pieces[3::3])}


def vector(source):
    sections = chapters(part(source, r'<article id="guide".*?>(.*?)<footer>'))
    # Keep the first-time drawing instructions together, then the Hub chapter with AI Studio.
    setup = sections.pop('neural-hub').replace('The public downloads below', 'The public downloads')
    sections['ai-studio-and-external-mcp'] += '\n' + setup
    sections['mac-workspace-and-tools'] = sections['mac-workspace-and-tools'].replace(
        '</h2>', '</h2>\n<img class="guide-shot" loading="lazy" src="../assets/studio.png" width="2820" height="1774" alt="The NeuralVektor canvas, drawing tools and inspector on Mac">', 1)
    content = '\n'.join(sections.values())
    return dict(
        title='Your', accent="first path.", example="Image Trace", art="../assets/studio.png",
        alt="A vector illustration open in NeuralVektor with drawing tools and the inspector",
        intro='Draw a shape, edit its curves and trace a bitmap. Start with <a href="#make-your-first-mark">your first mark</a> or open the sample artwork and move an anchor.',
        primary=('../assets/Afterglow.svg','Sample artwork','download'),
        extra='<a class="external" href="#agent-hub">Agent Hub '+icon('arrow-right')+'</a>',
        version='NeuralVektor 1.2.0 · Standalone Windows and Linux 1.1.0', content=content, article='guide')


ADAPTERS = dict(video=video, image=chroma, vector=vector, audio=audio, hub=hub)


def render(key, source, icons, supplement=""):
    spec = ADAPTERS[key](source)
    spec["content"] += supplement
    if key != 'hub':
        hub_anchor = 'neural-hub'
        hub_link = '<p class="to-hub"><a href="../../hub/index.html#connect">Connect a provider in Neural Hub '+icon('arrow-right')+'</a></p>'
        menu = dict(video="Neural Hub in the editor toolbar", audio="AI Studio",
                    image="Adobe Assets Hub → Swatches", vector="AI Studio → External MCP")[key]
        hub_link += ('<p><strong>Windows and Linux with Hub.</strong> Start the editor from <strong>Hub → Apps</strong>. '
                     f'Open <strong>{menu}</strong> and choose <strong>Manage Hub Connections…</strong>. '
                     '<a href="../../hub/index.html#windows-linux">Install the suite and connect a provider</a>.</p>')
        pattern = r'(<h[23] id="'+hub_anchor+r'"[^>]*>.*?</h[23]>)'
        if key=='vector': pattern = r'(<section id="'+hub_anchor+r'">\s*<h2>.*?</h2>)'
        spec['content'], count = re.subn(pattern,lambda m: m[1]+hub_link,spec['content'],count=1,flags=re.S)
        assert count, (key,hub_anchor)
    title = LABELS[key]
    root = '../../' if key == 'hub' else '../../../'
    home = root+'index.html'
    logo = root+'assets/'+key+'.png'
    product = home+('#hub' if key == 'hub' else '#app-'+key)
    get = home+'#downloads'
    get_label = 'Get Hub' if key == 'hub' else ('Get Studio' if key in ('video','audio') else 'Download')
    chapters = re.findall(r'<section id="([^"]+)"[^>]*>\s*<h2\b[^>]*>(.*?)</h2>', spec['content'], re.S)
    assert chapters and len(chapters) == len(set(c[0] for c in chapters))
    links = '\n'.join(f'<a href="#{anchor}">{escape(text(label))}</a>' for anchor,label in chapters)
    guides = ''.join('<a href="'+root+guide_path(other)+'"'+(' aria-current="page"' if key==other else '')+
                     '><img width="26" height="26" src="'+root+'assets/'+other+'.png" alt="">'+name+'</a>'
                     for other,name in LABELS.items())
    url,action,symbol = spec['primary']
    download = ' download' if symbol == 'download' else ''
    actions = f'<a class="button primary" href="{url}"{download}>{icon(symbol)} {action}</a>'
    actions += '<a class="button secondary" href="#manual-query">'+icon('book-2')+' Find a topic</a>'
    markup = Template((HERE/'reader.html').read_text()).substitute(
        name=title, key=key, root=root, home=home, logo=logo, product=product,
        get=get, get_label=get_label, links=links, guides=guides, actions=actions,
        manual='Setup guide' if key=='hub' else 'Editor manual', version=spec['version'],
        title=spec['title'], accent=spec['accent'], intro=spec['intro'], art=spec['art'],
        alt=escape(spec['alt']), article=spec.get('article','guide'), body=spec['content'],
        controls=spec.get('controls',''), extra=spec.get('extra',''), example=spec['example'],
        description=escape(text(spec['intro'])), extras=spec.get('extras',''))
    needs = set(re.findall(r'(?<=href="#)i-[\w-]+',markup))
    needs.update(('i-copy','i-check'))
    sprite = [m[0] for m in re.finditer(r'<symbol id="(i-[\w-]+)".*?</symbol>',icons,re.S) if m[1] in needs]
    assert len(sprite)==len(needs),(key,needs,len(sprite))
    return markup.replace('<!-- ICONS -->', '\n'.join(sprite))


def publish_assets(output):
    styles = ''.join((HERE/f).read_text() for f in ('manual.css','reading.css','chapters.css','appearance.css'))
    (output/'assets/manual.css').write_text(styles+'\n')
    controls = (HERE/'editions.js').read_text()
    code = (HERE/'manual.js').read_text().replace('  // EDITIONS',controls)
    (output/'assets/manual.js').write_text(code)
