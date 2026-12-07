import { mount } from 'svelte';
import './styles.css';
import App from './App.svelte';
import { fetchSnapshot } from './api';
import { store } from './store.svelte';
import type { BootSnapshot } from './types';
import { startWs } from './ws';

function readInlinedSnapshot(): BootSnapshot | null {
  const el = document.getElementById('__BOOT__');
  if (!el || !el.textContent) return null;
  const txt = el.textContent.trim();
  if (!txt || txt === '__BOOT_SNAPSHOT__') return null;
  try {
    return JSON.parse(txt) as BootSnapshot;
  } catch {
    return null;
  }
}

const boot = readInlinedSnapshot();
if (boot) {
  store.applySnapshot(boot);
}

mount(App, { target: document.getElementById('app')! });

startWs();

if (!boot) {
  fetchSnapshot().then((snap) => {
    if (snap) store.applySnapshot(snap);
  });
}
