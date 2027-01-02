"""Translate the four upstream manuals and the Hub quick start to semantic chapters."""
from collections import defaultdict
from html import escape
from pathlib import Path
import json
import re


def excerpt(source, pattern):
    m = re.search(pattern, source, re.S)
    if not m:
        raise ValueError('The manual has changed format. Missing ' + pattern)
    return m[1].strip()


def video(source):
    # Keep the official Studio manual text and its link targets intact.
    content = excerpt(source, r'<article>(.*?)</article>')
    content = content.replace('an earlier Studio preview', 'an earlier version of OVP Studio')
    content = content.replace('an older Studio preview', 'an older version of OVP Studio')
    content = content.replace('https://themarco.github.io/OVP-Studio/assets/north-atlantic.zip',
                              '../assets/north-atlantic.zip')
    content = content.replace('In development after 0.9.0.', 'In Studio 0.10.0 with Hub.')
    content = content.replace('Ask Studio comes with Studio 0.10.0 for Mac.', 'Ask Studio comes with the suite edition of Studio 0.10.0.')
    return dict(
        title='Your', accent='first cut.', example='voiceover', art='../assets/color.webp',
        alt='The OVP Studio color workspace with a three-way grade and video scopes',
        intro='Try a 12-second edit with North Atlantic. Explore <a href="#whats-new">Studio 0.10.0 with Hub</a> or follow the Windows and Ubuntu instructions.',
        primary=('../assets/north-atlantic.zip', 'Sample project', 'download'),
        extra='<a class="external" href="https://themarco.github.io/OVP-Studio/format/index.html">OVP format ↗</a>',
        version='OVP Studio 0.10.0 · Standalone Windows and Linux 0.9.0',content=content)


def audio(source):
    content = excerpt(source, r'<article class="guide" id="chapters">.*?(<section id="install".*?</section>)\s*<a class="detail-link"')
    content = content.replace('Mac preview · Choose Show me', 'On Mac · Choose Show me')
    controls = excerpt(source,r'(<div class="platform-choice" hidden>.*?</div>\s*</div>)')
    return dict(
        title='Your',accent='first mix.',example='fade',art='../assets/screens/multitrack.webp',
        alt='A multitrack session with recorded tracks and mixer controls in Audacity Studio',
        intro='Record a track, balance the levels and export your mix. Choose your editor below to follow the steps for Mac or Windows and Linux.',
        primary=('#first-session', 'First session', 'arrow-right'),
        extra='<a class="external" href="#shortcuts">Keyboard shortcuts →</a>',
        version='Audacity Studio · Mac 4.2.0 · Windows and Linux 0.6.0 · Standalone desktop 0.5.1',
        controls=controls, content=content, article='chapters')


def formatted(value):
    return re.sub(r'\x60([^\x60]+)\x60',r'<code>\1</code>',escape(str(value)))


def photograph(f):
    name = f['image']+'.jpg'
    dims = json.loads((Path(__file__).parent/'sizes.json').read_text())[name]
    assert all(isinstance(x,int) and x>0 for x in dims)
    return (f'<figure><img loading="lazy" width="{dims[0]}" height="{dims[1]}" src="images/{escape(name)}" '
            f'alt="{escape(f.get("alt") or f["caption"])}"><figcaption>{formatted(f["caption"])}</figcaption></figure>')


def chroma_topic(sec, terms):
    key = escape(sec['id'])
    words = ' '.join([*sec.get('keywords',[]), *terms])
    parts = [f'<h3 id="{key}" data-keywords="{escape(words)}"><span id="sec-{key}">{escape(sec["title"])}</span></h3>']
    if sec.get('menuPath') or sec.get('shortcut'):
        shortcut = '<kbd>'+escape(sec['shortcut'])+'</kbd>' if sec.get('shortcut') else ''
        parts.append(f'<p class="location">{escape(sec.get("menuPath",""))} {shortcut}</p>')
    if sec.get('summary'):
        parts.append(f'<p class="lead">{formatted(sec["summary"])}</p>')
    parts.extend('<p>'+formatted(p)+'</p>' for p in sec.get('paragraphs',[]))
    if sec.get('steps'):
        parts.append('<ol>'+''.join('<li>'+formatted(n)+'</li>' for n in sec['steps'])+'</ol>')
    if sec.get('figure'):
        parts.append(photograph(sec['figure']))
    if sec.get('callout'):
        call = sec['callout']
        parts.append(f'<aside class="callout"><strong>{escape(call["title"])}</strong><p>{formatted(call["body"])}</p></aside>')
    if sec.get('table'):
        table = sec['table']
        header = ''.join('<th scope="col">'+formatted(item)+'</th>' for item in table['headers'])
        rows = ''.join('<tr>'+''.join('<td>'+formatted(v)+'</td>' for v in row)+'</tr>' for row in table['rows'])
        parts.append(f'<div class="table-scroll" tabindex="0"><table><thead><tr>{header}</tr></thead><tbody>{rows}</tbody></table></div>')
    if sec.get('codeBlock'):
        code = sec['codeBlock']
        parts.append(f'<p><strong>{escape(code["title"])}</strong></p><pre><code>{escape(code["code"])}</code></pre>')
    if sec.get('related'):
        links = ''.join('<a href="#'+escape(x['id'])+'">'+escape(x['title'])+'</a>' for x in sec['related'])
        parts.append(f'<nav class="related" aria-label="Related topics">{links}</nav>')
    return '\n'.join(parts)


def chroma(source):
    data = json.loads(source.split('const DATA = ',1)[1].split(';\n',1)[0])
    aliases, alphabet = defaultdict(list), defaultdict(list)
    for entry in data['indexEntries']:
        term = entry['term']
        aliases[entry['sectionId']].append(term)
        start = term[0].upper()
        alphabet[start if 'A' <= start <= 'Z' else '0–9'].append(entry)
    parts = []
    for chapter in data['chapters']:
        parts.append(f'<section id="{escape(chapter["id"])}"><h2>{escape(chapter["title"])}</h2>')
        parts.append(f'<p class="chapter-number">Chapter {chapter["number"]} of {len(data["chapters"])} · {escape(chapter["badge"])}</p>')
        parts.append(f'<p>{formatted(chapter["subtitle"])}</p>')
        for sec in chapter['sections']:
            parts.append(chroma_topic(sec, aliases[sec['id']]))
        parts.append('</section>')
    # A static, keyboard-accessible index also works when viewing from a file URL with JS off.
    letters = sorted(alphabet)
    parts.append('<section id="index-az"><h2>Index A–Z</h2><nav aria-label="Index letters" class="alphabet">')
    parts.extend(f'<a href="#letter-{letter[0]}">{letter}</a>' for letter in letters)
    parts.append('</nav>')
    for letter in letters:
        parts.append(f'<h3 id="letter-{letter[0]}">{letter}</h3><dl class="index">')
        for entry in alphabet[letter]:
            parts.append('<dt><a href="#'+escape(entry['sectionId'])+'">'+escape(entry['term'])+'</a></dt>'
                         '<dd>'+formatted(entry.get('description',''))+'</dd>')
        parts.append('</dl>')
    parts.append('</section>')
    return dict(
        title='Your',accent='first edit.',example='layer mask',art='images/02-main-workspace.jpg',
        alt='The NeuralChroma image workspace, toolbox and layers panel',
        intro='Open a photo, make a selection and edit it in layers. Follow the <a href="#workday">Solstice walkthrough</a> or look up a tool in the <a href="#index-az">A–Z index</a>.',
        primary=('#workday','Edit a photo','arrow-right'),
        extra='<a class="external" href="#everyday">Everyday tasks →</a><a class="external" href="#photoshop-compatibility">Photoshop workflows →</a><a class="external" href="MANUAL.md" download>Markdown ↓</a>',
        version='NeuralChroma 1.8.0 · Standalone Windows and Linux 1.7.3', content='\n'.join(parts))


def hub(source):
    # The bundle quick start is the source of truth for the per-editor commands.
    body = excerpt(source,r'<main>(.*?)</main>')
    intro = excerpt(body,r'<h1>.*?</h1>\s*<p>(.*?)</p>')
    original = re.split(r'<h2 id="([^"]+)"[^>]*>(.*?)</h2>',body,flags=re.S)
    chapters = {key: content for key,_,content in zip(original[1::3],original[2::3],original[3::3])}
    assert list(chapters) == ['apps','connect','local-ai','editors','send','repair']
    steps = excerpt(chapters['connect'],r'(<ol>.*?</ol>)')
    details = chapters["editors"]
    for name,key,anchor in [('NeuralChroma','image','neural-hub'),('NeuralVektor','vector','neural-hub'),
                            ('Audacity Studio','audio','neural-hub'),('OVP Studio','video','neural-hub')]:
        details = details.replace('<dt>'+name+'</dt>',f'<dt><a href="../{key}/manual/index.html#{anchor}">{name}</a></dt>')
    content = f'''<section id="apps"><h2>Install and update your apps</h2>
<p>For Windows or Linux, <a href="#windows-linux">start with the complete kit</a>.</p>
<h3 id="mac-setup">Mac</h3>
{chapters["apps"]}
<figure><img src="apps.png" alt="Apps in Neural Hub showing installed versions, Install and Open buttons, and Check for Updates" width="2100" height="1400" loading="lazy"><figcaption>Install only the editors you want. Installed editors open from the same list.</figcaption></figure></section>
<section id="windows-linux"><h2>Windows and Linux setup</h2>
<p>Choose the <a href="../../index.html#downloads">suite kit</a> to get Hub and all four editors. <a href="https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/desktop-v0.2.5">Suite 0.2.5</a> includes Neural Hub 0.2.0 build 3, OVP Studio 0.10.0, NeuralChroma 1.8.0, NeuralVektor 1.2.0 and Audacity Studio 0.6.0. The standalone editor downloads have separate version numbers, connections and updates.</p>
<h3 id="windows-kit">Windows x64</h3>
<p>Use Microsoft Edge WebView2 and the Microsoft Visual C++ v14 x64 Redistributable. Verify the ZIP against the <a href="https://github.com/TheMarco/NeuralCreativeSuite/releases/download/desktop-v0.2.5/SHA256SUMS">published checksums</a>, then choose <strong>Extract All</strong>. The installer verifies signed package records. The Windows executable has no Authenticode signature.</p>
<h3 id="ubuntu-kit">Ubuntu 24.04 x86-64</h3>
<p>Install the desktop libraries in the <a href="https://github.com/TheMarco/NeuralCreativeSuite/blob/desktop-v0.2.5/docs/Desktop%20installation.md">Ubuntu installation instructions</a>. Verify the tar.gz against the published checksum. Extract it with an archive tool that preserves executable permissions.</p>
<h3 id="desktop-apps">Open the editors</h3>
<ol><li>Quit any earlier Hub and editors. Open the extracted <strong>Installer</strong> folder. Keep <strong>Packages</strong> beside the setup program.</li>
<li>Run <strong>Install Neural Hub</strong> as your own user. Check the five names and choose <strong>Install</strong>. Choose <strong>Open Neural Hub</strong>.</li>
<li>In <strong>Apps</strong>, open the editor you want. A standalone or copied editor can’t use this registration.</li></ol>
<h3 id="desktop-mcp">Connect a provider</h3>
<p>Open <strong>Connections → Add MCP server</strong>. Choose <strong>Go online</strong> if prompted. Select a provider and use the sign-in option it offers. Approve access on the provider’s site. Choose <strong>Review</strong> to see its tools. You can add a custom URL or trusted local program here too.</p>
<p>Restarting an editor keeps the Hub session. Leave <strong>Remember this account</strong> on to reconnect when Hub opens online. Windows Credential Manager or Linux Secret Service protects saved sign-ins. If access expires, use <strong>Review → Reconnect</strong>. Each editor decides which tools it can run. Listing a service’s tools does not run them.</p>
<h3 id="desktop-updates">Help and updates</h3>
<p>Choose <strong>Local AI</strong> to review the optional model download and enable it for selected editors. The optional model requires SSE4.2, AVX, AVX2, FMA and F16C on x86-64. The editor’s manual works offline without the model.</p>
<p>Open <strong>Apps → Check for Updates</strong>. Online checks compare signed versions locally. Offline checks use the original installer folder. When a newer build is available, save and quit, extract the new kit and run setup again. Keep your projects outside the installation.</p>
</section>
<section id="connect"><h2>Connect a service</h2><p>Using Windows or Linux? <a href="#desktop-mcp">Follow the desktop steps</a>. On Mac, start here.</p>
<p>{intro}</p>
{steps}
<p>For a first connection without a key, choose <strong>Google Design</strong>. Click <strong>Enable Network</strong> if prompted, then <strong>Connect</strong>. Use <strong>Manage</strong> to see which tools the service returned.</p>
<figure><img src="connections.png" alt="Connections with Connect buttons for each listed provider and Add MCP Server in the upper right" width="2120" height="1380" loading="lazy"><figcaption>Use Connect… for a listed provider. Add MCP Server is for your own address or local program.</figcaption></figure>
{chapters["connect"].split('</ol>',1)[1]}
<h3 id="providers">Find a provider</h3>
<p>Type a name into <strong>Find a provider</strong>. Choose the sign-in method shown for that provider. Enter keys only in the masked field. A connection means Hub can see the server’s tools. Each editor supports a different set of tools.</p>
<ul class="providers"><!-- PROVIDERS --></ul>
<h3 id="custom">Add your own MCP server</h3>
<p>Choose <strong>Add MCP Server</strong> or press <kbd>⌘N</kbd>. Choose <strong>Custom URL</strong> for a remote HTTPS address or an approved local address. Choose <strong>Local program</strong> for a standalone MCP executable.</p>
<p>Check the program path, arguments and fingerprint before you continue. Only run software you trust. Keep keys out of URLs, names and arguments. Local ComfyUI needs a running MCP bridge.</p></section>
<section id="local-ai"><h2>Set up local AI for help (LFM3)</h2>{chapters['local-ai']}</section>
<section id="editors"><h2>Create in an editor</h2>{details}
<h3 id="access">Control what each editor can use</h3><p>In Hub, select an editor in the sidebar to review its access. You can turn off access without changing artwork, clips or tracks you already imported. Each connected generation requires your approval. For uploads, use your provider’s own interface.</p>
<p>Use <strong>Discover</strong> to try a tool without changing a project. A font or symbol search returns matches. It doesn’t install anything.</p></section>
<section id="send"><h2>Send a result to video</h2>{chapters['send']}</section>
<section id="repair"><h2>Repair setup</h2>
<p>If a provider is unavailable, check <strong>Settings → Offline Mode</strong> and the MCP address. If two editors are waiting, choose the correct one under <strong>Waiting for you</strong>.</p>{chapters['repair']}</section>'''
    return dict(
        title='One',accent='Hub.',example='MCP server',art='apps.png',
        alt='Apps in Neural Hub on Mac with all four suite editors and their versions',
        intro='Open your editors in Apps. Set up a service in Connections and use it from compatible editors. With Remember this account, Hub can reconnect when you open it online.',
        primary=('#apps','Manage your apps','arrow-right'),
        version='Neural Hub 0.2.0 · Mac, Windows and Linux',content=content)
