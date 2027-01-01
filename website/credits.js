(() => {
  const form = document.querySelector('.credit-search');
  const query = document.querySelector('#find-credit');
  const filter = document.querySelector('#credit-app');
  const status = document.querySelector('#credit-status');
  const clear = form.querySelector('button');
  const normalize = value => value.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase();
  const groups = [...document.querySelectorAll('[data-group]')];
  const sections = [...document.querySelectorAll('[data-section]')];
  const nav = document.querySelector('.credit-nav');
  const cards = [...document.querySelectorAll('[data-entry]')].map(el => {
    const group = el.closest('[data-group]');
    const groupLabel = group ? group.querySelector('summary span').textContent : '';
    const content = [...el.children].map(child => child.textContent).join(' ');
    return {el, group, apps: el.dataset.app.split(' '), text: normalize(groupLabel + ' ' + (content || el.textContent))};
  });
  // Include ordinary prose in the search, even when a paragraph contains links.
  for (const card of cards) {
    if (card.el.matches('p')) card.text = normalize(card.el.textContent);
  }
  let openBeforeSearch;
  const update = () => {
    const words = normalize(query.value.trim()).split(/\s+/).filter(Boolean);
    const app = filter.value;
    const active = !!(words.length || app);
    const counts = new Map();
    let count = 0;
    if (words.length && !openBeforeSearch) openBeforeSearch = new Set(groups.filter(group => group.open));
    for (const card of cards) {
      const match = (!app || card.apps.includes(app)) && words.every(word => card.text.includes(word));
      card.el.hidden = !match;
      if (match) {
        count++;
        if (card.group) counts.set(card.group, (counts.get(card.group) || 0) + 1);
      }
    }
    for (const group of groups) {
      const n = counts.get(group) || 0;
      group.hidden = !n;
      group.querySelector('.group-count').textContent = n.toLocaleString('en-US');
      if (words.length) group.open = n > 0 && n <= 70;
      else if (openBeforeSearch) group.open = openBeforeSearch.has(group);
    }
    if (!words.length) openBeforeSearch = null;
    for (const section of sections) {
      section.hidden = !section.querySelector('[data-entry]:not([hidden])');
      nav.querySelector('a[href="#' + section.id + '"]').hidden = section.hidden;
    }
    clear.hidden = !active;
    status.textContent = !active ? '' : !count ? 'No credits found. Try another spelling or choose All apps.' :
      count.toLocaleString('en-US') + (count === 1 ? ' matching entry' : ' matching entries');
  };
  form.hidden = false;
  form.addEventListener('submit', event => event.preventDefault());
  form.addEventListener('input', update);
  filter.addEventListener('change', update);
  form.addEventListener('reset', () => requestAnimationFrame(() => {update(); query.focus()}));
  window.addEventListener('pageshow', update);
  document.addEventListener('keydown', event => {
    if (event.key === '/' && !event.metaKey && !event.ctrlKey && !event.altKey && !form.contains(event.target)) {
      event.preventDefault();
      query.focus();
    }
  });
})();
