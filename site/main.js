const STORAGE_KEY = 'color-scheme';
const colorSchemeMeta = document.querySelector('meta[name="color-scheme"]');
const themeToggle = document.getElementById('theme-toggle');
const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');

function getSystemScheme() {
  return darkQuery.matches ? 'dark' : 'light';
}

function getRenderedScheme() {
  const content = colorSchemeMeta?.content;
  if (content === 'light' || content === 'dark') {
    return content;
  }
  return getSystemScheme();
}

function applyScheme(value) {
  if (colorSchemeMeta) {
    colorSchemeMeta.content = value ?? 'light dark';
  }
}

if (themeToggle) {
  themeToggle.addEventListener('click', () => {
    const target = getRenderedScheme() === 'dark' ? 'light' : 'dark';
    const system = getSystemScheme();

    if (target === system) {
      try {
        localStorage.removeItem(STORAGE_KEY);
      } catch {}
      applyScheme('light dark');
    } else {
      try {
        localStorage.setItem(STORAGE_KEY, target);
      } catch {}
      applyScheme(target);
    }
  });
}

window.addEventListener('storage', (event) => {
  if (event.key === STORAGE_KEY) {
    applyScheme(event.newValue ?? 'light dark');
  }
});

// Copy buttons (Invoker Commands with click delegation fallback)
const copyTimers = new WeakMap();
let lastAnnouncement = '';

function reportCopy(button, ok) {
  const tip = button.nextElementSibling;
  clearTimeout(copyTimers.get(button));
  button.removeAttribute('data-copied');
  button.removeAttribute('data-failed');

  let message = ok ? 'Copied' : 'Copy failed';
  if (message === lastAnnouncement) {
    message += '\u00A0';
  }
  lastAnnouncement = message;

  if (tip) {
    tip.textContent = '';
  }
  void button.offsetWidth;
  button.setAttribute(ok ? 'data-copied' : 'data-failed', '');
  requestAnimationFrame(() => {
    if (tip) {
      tip.textContent = message;
    }
  });

  copyTimers.set(
    button,
    setTimeout(() => {
      button.removeAttribute('data-copied');
      button.removeAttribute('data-failed');
      if (tip) {
        tip.textContent = '';
      }
    }, 2000)
  );
}

async function copyTarget(button, target) {
  if (!target) return;
  const text = target.matches('input, textarea') ? target.value : target.innerText.trim();
  if (!text) return;

  try {
    await navigator.clipboard.writeText(text);
    reportCopy(button, true);
  } catch {
    reportCopy(button, false);
  }
}

if ('CommandEvent' in window) {
  document.addEventListener(
    'command',
    (event) => {
      if (event.command.startsWith('--copy')) {
        copyTarget(event.source, event.target);
      }
    },
    true
  );
} else {
  document.addEventListener('click', (event) => {
    if (event.defaultPrevented) return;
    const button = event.target.closest('button[command^="--copy"]');
    if (!button) return;
    const target = document.getElementById(button.getAttribute('commandfor'));
    if (target) {
      copyTarget(button, target);
    }
  });
}

// Accessible Tabs
const supportsFocusGroup = Object.hasOwn(HTMLElement.prototype, 'focusGroup');

for (const root of document.querySelectorAll('[data-tabs]')) {
  const tablist = root.querySelector('[role="tablist"]');
  const tabs = Array.from(root.querySelectorAll('[role="tab"]'));
  const panels = Array.from(root.querySelectorAll('[role="tabpanel"]'));

  function selectTab(selectedTab, { moveFocus = false } = {}) {
    for (const tab of tabs) {
      const isSelected = tab === selectedTab;
      tab.setAttribute('aria-selected', String(isSelected));
      tab.toggleAttribute('focusgroupstart', isSelected);
      if (!supportsFocusGroup) {
        tab.tabIndex = isSelected ? 0 : -1;
      }
    }

    for (const panel of panels) {
      const isActive = panel.getAttribute('aria-labelledby') === selectedTab.id;
      if (isActive) {
        panel.hidden = false;
        panel.tabIndex = 0;
      } else {
        panel.hidden = 'until-found';
        panel.removeAttribute('tabindex');
      }
    }

    selectedTab.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    if (moveFocus) {
      selectedTab.focus();
    }
  }

  // Initialize roving tabindex when focusgroup is unsupported
  if (!supportsFocusGroup) {
    const initial = tabs.find((t) => t.getAttribute('aria-selected') === 'true') ?? tabs[0];
    for (const tab of tabs) {
      tab.tabIndex = tab === initial ? 0 : -1;
    }
  }

  tablist?.addEventListener('click', (event) => {
    const tab = event.target.closest('[role="tab"]');
    if (tab) {
      selectTab(tab);
    }
  });

  tablist?.addEventListener('keydown', (event) => {
    const current = event.target.closest('[role="tab"]');
    if (!current) return;

    const index = tabs.indexOf(current);
    let nextIndex = null;

    if (event.key === 'ArrowRight') {
      nextIndex = (index + 1) % tabs.length;
    } else if (event.key === 'ArrowLeft') {
      nextIndex = (index - 1 + tabs.length) % tabs.length;
    } else if (event.key === 'Home') {
      nextIndex = 0;
    } else if (event.key === 'End') {
      nextIndex = tabs.length - 1;
    }

    if (nextIndex !== null) {
      event.preventDefault();
      selectTab(tabs[nextIndex], { moveFocus: true });
    }
  });

  for (const panel of panels) {
    panel.addEventListener('beforematch', () => {
      const ownerId = panel.getAttribute('aria-labelledby');
      const ownerTab = tabs.find((t) => t.id === ownerId);
      if (ownerTab) {
        selectTab(ownerTab);
      }
    });
  }
}
