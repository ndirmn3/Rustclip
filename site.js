const tabs = [...document.querySelectorAll('.pivot [role="tab"]')];
const frames = [...document.querySelectorAll('.frame')];

function show(tab, focus) {
  for (const t of tabs) {
    const on = t === tab;
    t.setAttribute('aria-selected', on);
    t.tabIndex = on ? 0 : -1;
  }
  for (const f of frames) {
    const on = f.dataset.view === tab.dataset.view;
    if (on && f.hidden) {
      f.hidden = false;
      f.classList.remove('is-entering');
      void f.offsetWidth;
      f.classList.add('is-entering');
    } else if (!on) {
      f.hidden = true;
    }
  }
  if (focus) tab.focus();
}

tabs.forEach((tab, i) => {
  tab.addEventListener('click', () => show(tab));
  tab.addEventListener('keydown', e => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (step) show(tabs[(i + step + tabs.length) % tabs.length], true);
    if (e.key === 'Home') show(tabs[0], true);
    if (e.key === 'End') show(tabs[tabs.length - 1], true);
  });
});
