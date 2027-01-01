  // Keep platform bookmarks and paired chapters in sync in Audacity Studio.
  const chooser = $('.platform-choice');
  if (chooser) {
    const buttons = all('button[data-show]', chooser);
    const platformOf = node => node?.closest('[data-edition]')?.dataset.edition ||
      node?.closest('[data-exclusive]')?.dataset.exclusive;
    let platform = 'both';
    const choose = next => {
      platform = next;
      for (const button of buttons) button.setAttribute('aria-pressed', String(button.dataset.show === next));
      for (const node of all('[data-edition],[data-exclusive]', article))
        node.hidden = next !== 'both' && platformOf(node) !== next;
      for (const {a, section} of chapters) a.hidden = section.hidden;
      index(); search(); queue();
    };
    function save(url) {
      try {
        history.replaceState(null, '', url);
      } catch {
        // File URLs cannot have their query changed in place on all browsers.
        if (url.href !== location.href) location.replace(url.href);
      }
    }
    function restore() {
      const url = new URL(location.href);
      const request = url.searchParams.get('platform');
      const selection = buttons.some(b=>b.dataset.show === request) ? request : 'both';
      const required = platformOf(currentTarget());
      const next = required && selection !== 'both' ? required : selection;
      choose(next);
      if (next !== selection) { url.searchParams.set('platform',next); save(url); }
    }
    for (const button of buttons) button.addEventListener('click', () => {
      const next = button.dataset.show;
      if (platform === next) return;
      const anchor = currentTarget();
      const y = anchor?.getBoundingClientRect().top;
      const near = y >= -60 && y <= innerHeight*.55+chooser.offsetHeight && visible(anchor);
      const section = (near && anchor.closest('section[id]')) || readingPosition()?.section;
      const linked = near && anchor.closest('section[id]') ? anchor :
        all('h3[id],h4[id]',section || document.createElement('div')).findLast(n =>
          visible(n) && n.getBoundingClientRect().top <= readingLine());
      choose(next);
      let follow = linked || section;
      if (!visible(follow)) {
        if (linked?.dataset.counterpart) follow = byId(linked.dataset.counterpart);
        else if (section?.dataset.exclusive) follow = byId(next === 'mac' ? 'install' : 'desktop');
        else follow = section;
      }
      const url = new URL(location.href);
      url.searchParams.set('platform',next);
      url.hash = visible(follow) ? follow.id : '';
      save(url);
      if (visible(follow)) follow.scrollIntoView({block:'start'});
    });
    chooser.hidden = false;
    restore();
    addEventListener('hashchange',restore);
    addEventListener('popstate',restore);
  }
