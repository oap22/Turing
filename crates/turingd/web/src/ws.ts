import { fetchSnapshot } from './api';
import { store } from './store.svelte';

declare global {
  interface Window {
    __EARLY_WS__?: WebSocket;
    __EARLY_WS_Q__?: string[];
  }
}

let ws: WebSocket | null = null;
let backoffMs = 500;
let reconnectTimer: number | null = null;
let currentSub: { run: string; log: string } | null = null;
let staleInterval: number | null = null;

function sendJson(obj: unknown) {
  if (ws && ws.readyState === WebSocket.OPEN) {
    ws.send(JSON.stringify(obj));
  }
}

export function setSubscription(runId: string | null, log: string) {
  if (!runId) {
    currentSub = null;
    sendJson({ t: 'unsub' });
  } else {
    currentSub = { run: runId, log };
    sendJson({ t: 'sub', run: runId, log });
  }
}

async function handleMessageText(text: string) {
  let msg: any;
  try {
    msg = JSON.parse(text);
  } catch {
    return;
  }
  if (msg.t === 'resync') {
    const snap = await fetchSnapshot();
    if (snap) store.applySnapshot(snap);
    return;
  }
  if (msg.t === 'hello') {
    store.connState = 'ok';
    store.lastMsgAt = Date.now();
    if (store.lastSeq > 0 && msg.seq > store.lastSeq) {
      sendJson({ t: 'resume', seq: store.lastSeq });
    }
    if (currentSub) {
      sendJson({ t: 'sub', run: currentSub.run, log: currentSub.log });
    }
    return;
  }
  store.onWsMessage(msg);
}

function attachSocket(sock: WebSocket) {
  ws = sock;
  sock.onopen = () => {
    backoffMs = 500;
    store.connState = 'ok';
    store.lastMsgAt = Date.now();
    if (store.lastSeq > 0) {
      sendJson({ t: 'resume', seq: store.lastSeq });
    }
    if (currentSub) {
      sendJson({ t: 'sub', run: currentSub.run, log: currentSub.log });
    }
  };
  sock.onmessage = (e) => {
    if (typeof e.data === 'string') {
      handleMessageText(e.data);
    }
  };
  sock.onclose = () => {
    if (ws === sock) ws = null;
    store.connState = 'amber';
    scheduleReconnect();
  };
  sock.onerror = () => {
    store.connState = 'amber';
  };
}

function scheduleReconnect() {
  if (reconnectTimer !== null) return;
  const delay = backoffMs;
  backoffMs = Math.min(5000, Math.round(backoffMs * 1.6));
  reconnectTimer = window.setTimeout(() => {
    reconnectTimer = null;
    openFreshSocket();
  }, delay);
}

function openFreshSocket() {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  const sock = new WebSocket(`${proto}//${location.host}/ws`);
  attachSocket(sock);
}

export function startWs() {
  store.setWsSubCallback(setSubscription);

  // Adopt the early inline WebSocket opened before the JS bundle loaded (Rule 16)
  if (window.__EARLY_WS__) {
    const early = window.__EARLY_WS__;
    const queued = window.__EARLY_WS_Q__ ?? [];
    window.__EARLY_WS__ = undefined;
    window.__EARLY_WS_Q__ = undefined;

    attachSocket(early);
    for (const raw of queued) {
      handleMessageText(raw);
    }
    if (early.readyState === WebSocket.OPEN) {
      if (store.lastSeq > 0) {
        sendJson({ t: 'resume', seq: store.lastSeq });
      }
      if (currentSub) {
        sendJson({ t: 'sub', run: currentSub.run, log: currentSub.log });
      }
    } else if (early.readyState >= WebSocket.CLOSING) {
      openFreshSocket();
    }
  } else {
    openFreshSocket();
  }

  // Connection freshness watchdog + messages/sec sampler (1 Hz)
  if (staleInterval === null) {
    staleInterval = window.setInterval(() => {
      store.sampleMsgsPerSec();
      const age = Date.now() - store.lastMsgAt;
      if (age > 5000) {
        store.connState = 'red';
      } else if (age > 3000 || !ws || ws.readyState !== WebSocket.OPEN) {
        store.connState = 'amber';
      } else {
        store.connState = 'ok';
      }
    }, 1000);
  }
}
