// SPDX-License-Identifier: GPL-3.0-or-later
// Based on OVP Studio's local manual search. No web server, fetch or module loading.
(() => {
  'use strict';
  const $ = (s, root = document) => root.querySelector(s);
  const all = (s, root = document) => Array.from(root.querySelectorAll(s));
  const byId = id => document.getElementById(id);
  const phone = matchMedia('(max-width:900px)');
  const menu = $('.mobile'), nav = $('#navigation'), guides = $('.guides');
  const panel = $('#manual-search'), input = $('#manual-query');
  const status = $('[role="status"]', panel), topics = $('#manual-topics');
  const toggle = $('.topic-toggle'), matches = $('#matches');
  const article = $('article'), aside = $('.contents');
  const chapters = all('#manual-topics a').map(a => ({a, section: byId(a.hash.slice(1))}));
  const visible = element => element && !element.closest('[hidden]');
  const legacyBookmarks = {'#neural-hub-pilot':'neural-hub','#neural-hub-preview':'neural-hub'};
  const currentTarget = () => {
    if (Object.hasOwn(legacyBookmarks,location.hash)) return byId(legacyBookmarks[location.hash]);
    try { return byId(decodeURIComponent(location.hash.slice(1))); } catch { return null; }
  };
  const setMenu = open => {
    nav.classList.toggle('open', open);
    menu.setAttribute('aria-expanded', String(open));
    menu.setAttribute('aria-label', open ? 'Close menu' : 'Open menu');
    if (!open) guides.open = false;
  };
  menu.addEventListener('click', () => setMenu(!nav.classList.contains('open')));
  document.addEventListener('click', e => {
    if (e.target.closest('a') || !e.target.closest('.nav')) setMenu(false);
    if (!guides.contains(e.target)) guides.open = false;
  });
  document.addEventListener('focusin', e => {
    if (!guides.contains(e.target)) guides.open = false;
    if (!e.target.closest('.nav')) setMenu(false);
  });
  // Keep the old NeuralVektor paragraph and table bookmarks usable.
  if (document.body.dataset.manual === 'vector') {
    let chapter, number;
    for (const block of all('h2,h3,p,li,tr,pre', article)) {
      if (block.matches('h2,h3')) {
        chapter = block.id || block.closest('section').id;
        number = 0;
        continue;
      }
      if (chapter && !block.id && !(block.closest('li') && block.tagName !== 'LI'))
        block.id = chapter + '-' + (++number);
    }
  }
  const compact = value => value.trim().replace(/\s+/g, ' ');
  const normalize = value => compact(value.normalize('NFKD').replace(/[\u0300-\u036f]/g, '').toLowerCase());
  let entries = [];
  function index() {
    // Walk in document order, including headings nested in platform-specific blocks.
    // Hidden edition text must never leak into the results for another edition.
    entries = [];
    const walk = document.createTreeWalker(article, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        return node.nodeType === 1 && node.matches('[hidden],script,style,button,svg,.related,.to-hub,dl.index,.alphabet,h3[id^="letter-"]') ?
          NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT;
      }
    });
    let entry;
    while (walk.nextNode()) {
      const node = walk.currentNode;
      if (node.nodeType === 1 && node.matches('h2,h3[id],h4[id]')) {
        const section = node.closest('section');
        const id = node.id || section?.id;
        if (!id) continue;
        const title = compact(node.textContent);
        const chapter = $('h2', section)?.textContent.trim() || '';
        entry = { id, title, chapter, heading: normalize(title), fields: [id.replaceAll('-', ' '),
          node.dataset.keywords || '', node.tagName === 'H2' ? section.dataset.keywords || '' : ''] };
        entries.push(entry);
      }
      if (!entry) continue;
      if (node.nodeType === 3) entry.fields.push(node.nodeValue);
      else if (node.matches('img[alt]')) entry.fields.push(node.alt);
    }
    for (const entry of entries) {
      entry.text = normalize(entry.fields.join(' '));
      delete entry.fields;
    }
  }
  let showTopics = false;
  function displayList() {
    const busy = !!input.value.trim();
    toggle.hidden = busy || !phone.matches;
    toggle.setAttribute('aria-expanded', String(showTopics));
    topics.hidden = busy || (phone.matches && !showTopics);
    matches.hidden = !busy;
    $('.also').hidden = busy;
  }
  function search() {
    const inputText = normalize(input.value).replace(/[?!.]+$/, '').trim();
    const question = /^(?:(?:how|where) (?:can|do|should) i |how to |can i )(?:do |make |use )?/;
    const query = inputText.replace(question, '').split(' ').filter(w=>!['a','an','the'].includes(w)).join(' ') || inputText;
    matches.replaceChildren();
    displayList();
    status.textContent = '';
    if (!query) return;
    const words = query.split(/\s+/);
    const score = e => Number(question.test(inputText) && e.id.startsWith('mac-ask-') && words.every(w=>e.heading.includes(w))) * 8 +
      Number(e.heading === query) * 8 + Number(e.heading.includes(query)) * 4 +
      Number(words.every(w=>e.heading.includes(w))) * 2 + Number(e.text.includes(query));
    const results = entries.filter(e=>words.every(w=>e.text.includes(w))).sort((a,b)=>score(b)-score(a));
    status.textContent = results.length ? results.length + (results.length === 1 ? ' topic' : ' topics') :
      'No matching topics. Try a shorter term.';
    for (const {id,title,chapter} of results) {
      const a = document.createElement('a');
      a.href = '#' + id;
      a.textContent = title;
      if (chapter !== title) {
        const label = document.createElement('small');
        label.textContent = chapter;
        a.append(label);
      }
      matches.append(a);
    }
    matches.scrollTop = 0;
  }
  const readingLine = () => Math.max(110, Math.min(innerHeight * .32, 265));
  const readingPosition = () => chapters.findLast(({section}) => visible(section) &&
    section.getBoundingClientRect().top <= readingLine());
  let active, queued = false;
  function update() {
    queued = false;
    const next = readingPosition()?.a || chapters.find(({section}) => visible(section))?.a;
    if (next === active) return;
    active?.removeAttribute('aria-current');
    active = next;
    if (!active) return;
    active.setAttribute('aria-current','true');
    if (phone.matches || topics.hidden || topics.matches(':hover, :focus-within')) return;
    const box = active.getBoundingClientRect(), frame = topics.getBoundingClientRect();
    if (box.bottom > frame.bottom || box.top < frame.top)
      topics.scrollTop += box.top - frame.top - frame.height * .26;
  }
  function queue() {
    if (!queued) requestAnimationFrame(update);
    queued = true;
  }
  addEventListener('scroll', queue, {passive:true});
  addEventListener('resize', queue, {passive:true});
  phone.addEventListener('change', () => { setMenu(false); showTopics = false; displayList(); queue(); });
  toggle.addEventListener('click', () => { showTopics = !showTopics; displayList(); });
  input.addEventListener('input', search);
  const focusSearch = () => {
    setMenu(false);
    if (phone.matches || aside.getBoundingClientRect().top > innerHeight / 2 ||
        aside.getBoundingClientRect().bottom < 110) aside.scrollIntoView({block:'start'});
    input.focus({preventScroll:true});
    input.select();
  };
  input.addEventListener('keydown', e => {
    if (e.isComposing) return;
    if (e.key === 'Enter' && matches.firstElementChild) {
      e.preventDefault();
      matches.firstElementChild.click();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      input.value = '';
      search();
    }
  });
  document.addEventListener('keydown', e => {
    if (e.isComposing || e.metaKey || e.ctrlKey || $('dialog[open]')) return;
    if (e.key === 'Escape') {
      if (guides.open) { guides.open = false; $('summary',guides).focus(); }
      else if (nav.classList.contains('open')) { setMenu(false); menu.focus(); }
      else if (showTopics) { showTopics = false; displayList(); toggle.focus(); }
    } else if ((e.key === '/' || (e.altKey && e.code === 'Slash')) &&
      !e.target.closest('input,textarea,select,[contenteditable]')) {
      e.preventDefault();
      focusSearch();
    }
  });
  document.addEventListener('click', e => {
    const link = e.target.closest('a[href^="#"]');
    if (!link) return;
    if (link.hash === '#manual-query') { e.preventDefault(); focusSearch(); return; }
    if (aside.contains(link)) {
      showTopics = false;
      if (phone.matches) { input.value = ''; search(); }
      displayList();
      const next = byId(link.hash.slice(1));
      if (next) {
        next.tabIndex = -1;
        next.focus({preventScroll:true});
        requestAnimationFrame(() => {
          if (next === currentTarget()) next.scrollIntoView({block:'start'});
        });
      }
    }
  });
  // The primary content is fully usable without JS. Add zoom and copy controls after indexing.
  function enhance() {
    const zoom = $('#zoom'), preview = $('img',zoom);
    $('button',zoom).addEventListener('click', () => zoom.close());
    zoom.addEventListener('click', e => { if (e.target === zoom) zoom.close(); });
    zoom.addEventListener('close', () => preview.removeAttribute('src'));
    for (const img of all('img.guide-shot,figure img, img.guide-detail',article)) {
      if (img.closest('button') || !zoom.showModal) continue;
      let trigger = img.closest('a');
      if (!trigger) {
        trigger = document.createElement('button');
        trigger.type = 'button';
        img.before(trigger);
        trigger.append(img);
      }
      trigger.classList.add('enlarge');
      trigger.setAttribute('aria-label','Enlarge ' + img.alt);
      trigger.addEventListener('click', e => {
        if (e.metaKey || e.ctrlKey || e.shiftKey) return;
        e.preventDefault();
        preview.src = img.currentSrc || img.src;
        preview.alt = img.alt;
        zoom.showModal();
      });
    }
    for (const pre of all('pre',article)) {
      if (pre.closest('.snippet')) continue;
      const box = document.createElement('div'), copy = document.createElement('button');
      box.className = 'snippet';
      copy.type = 'button';
      copy.className = 'icon copy';
      copy.setAttribute('aria-label','Copy code');
      copy.innerHTML = '<svg class="glyph" aria-hidden="true"><use href="#i-copy"/></svg>';
      pre.before(box);
      box.append(pre,copy);
      copy.addEventListener('click', async () => {
        try {
          await navigator.clipboard.writeText(pre.textContent);
          $('use',copy).setAttribute('href','#i-check');
          copy.classList.add('done');
          copy.setAttribute('aria-label','Copied');
          setTimeout(() => {
            $('use',copy).setAttribute('href','#i-copy');
            copy.classList.remove('done');
            copy.setAttribute('aria-label','Copy code');
          },1500);
        } catch {
          const selection = getSelection(), range = new Range();
          range.selectNodeContents(pre);
          selection.removeAllRanges();
          selection.addRange(range);
          copy.setAttribute('aria-label','Text selected. Use Copy.');
        }
      });
    }
  }
  const theme = $('.appearance');
  function appearance(light) {
    document.documentElement.toggleAttribute('data-light',light);
    $('meta[name="theme-color"]').content = light ? '#fdfdff' : '#07080b';
    theme.title = light ? 'Switch to dark mode' : 'Switch to light mode';
    theme.setAttribute('aria-label',theme.title);
    theme.hidden = false;
  }
  let light = false;
  try { light = localStorage.getItem('suite-manual-appearance') === 'light'; } catch {}
  appearance(light);
  theme.addEventListener('click', () => {
    light = !light;
    appearance(light);
    try { localStorage.setItem('suite-manual-appearance',light ? 'light' : 'dark'); } catch {}
  });
  // EDITIONS
  panel.hidden = false;
  index();
  search();
  enhance();
  const follow = () => {
    const item = currentTarget();
    if (item === input) return focusSearch();
    if (item && article.contains(item)) {
      item.scrollIntoView({block:'start'});
      // Some WebKit builds finish native fragment navigation after hashchange.
      requestAnimationFrame(() => {
        if (item !== currentTarget() || !visible(item)) return;
        const gap = $('.bar').getBoundingClientRect().bottom;
        const top = item.getBoundingClientRect().top;
        if (top < gap || top >= innerHeight) window.scrollBy(0,top-gap-24);
      });
    }
    queue();
  };
  addEventListener('hashchange', follow);
  // The browser's initial fragment jump can precede local font sizing.
  const initial = currentTarget();
  document.fonts.ready.then(() => { if (currentTarget() === initial) follow(); });
  queue();
})();
