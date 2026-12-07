import { store } from './store.svelte';

let pendingG = false;
let gTimer: number | null = null;

export interface KeyCallbacks {
  moveRow: (delta: number) => void;
  focusFilter: () => void;
  stepSlider: (delta: number) => void;
  triggerDownloadFocused: () => void;
}

export function installKeyHandler(cb: KeyCallbacks): () => void {
  const onKeyDown = (e: KeyboardEvent) => {
    const target = e.target as HTMLElement | null;
    const isInput =
      target &&
      (target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.isContentEditable);

    if (e.key === 'Escape') {
      if (isInput && target) {
        target.blur();
      }
      store.configOpen = false;
      store.eventsOpen = false;
      store.helpOpen = false;
      store.drawerOpen = false;
      return;
    }

    if (isInput) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;

    if (pendingG) {
      pendingG = false;
      if (gTimer !== null) {
        clearTimeout(gTimer);
        gTimer = null;
      }
      if (e.key === 'r') {
        e.preventDefault();
        store.setView('runs');
        return;
      }
      if (e.key === 's') {
        e.preventDefault();
        store.setView('system');
        return;
      }
    }

    switch (e.key) {
      case 'g':
        pendingG = true;
        gTimer = window.setTimeout(() => {
          pendingG = false;
          gTimer = null;
        }, 700);
        break;
      case 'j':
      case 'ArrowDown':
        e.preventDefault();
        cb.moveRow(1);
        break;
      case 'k':
      case 'ArrowUp':
        e.preventDefault();
        cb.moveRow(-1);
        break;
      case 'Enter':
      case 'o':
        if (store.view !== 'runs') {
          e.preventDefault();
          store.setView('runs');
        }
        break;
      case '/':
        e.preventDefault();
        cb.focusFilter();
        break;
      case 'x':
        if (store.selectedRunId) {
          e.preventDefault();
          store.togglePin(store.selectedRunId);
        }
        break;
      case 'c':
        e.preventDefault();
        store.setView(store.view === 'compare' ? 'runs' : 'compare');
        break;
      case '1':
      case '2':
      case '3':
      case '4':
        e.preventDefault();
        store.clipTab = Number(e.key) as 1 | 2 | 3 | 4;
        break;
      case '[':
        e.preventDefault();
        cb.stepSlider(-1);
        break;
      case ']':
        e.preventDefault();
        cb.stepSlider(1);
        break;
      case 'L':
      case 'l':
        if (e.key === 'L') {
          e.preventDefault();
          store.clipLive = true;
          store.clipSliderStep = null;
        }
        break;
      case 't':
        e.preventDefault();
        store.toggleXAxis();
        break;
      case 's':
        e.preventDefault();
        store.cycleSmooth();
        break;
      case 'y':
        e.preventDefault();
        store.toggleLogY();
        break;
      case 'b':
        e.preventDefault();
        store.toggleSurface();
        break;
      case 'm':
        e.preventDefault();
        store.toggleBand();
        break;
      case 'd':
        e.preventDefault();
        cb.triggerDownloadFocused();
        break;
      case 'i':
        e.preventDefault();
        store.configOpen = !store.configOpen;
        break;
      case 'e':
        e.preventDefault();
        store.eventsOpen = !store.eventsOpen;
        break;
      case 'p':
        e.preventDefault();
        store.perfOpen = !store.perfOpen;
        break;
      case '?':
        e.preventDefault();
        store.helpOpen = !store.helpOpen;
        break;
    }
  };

  window.addEventListener('keydown', onKeyDown);
  return () => window.removeEventListener('keydown', onKeyDown);
}
