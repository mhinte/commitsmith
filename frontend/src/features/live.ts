// Live updates: an SSE stream from /api/events tells us when the server saw a
// git change; when the stream fails twice we fall back to polling /api/snapshot.
// A reload is only applied when no action is queued, the tab is visible and
// nobody is typing in a field; otherwise it stays pending and runs afterwards.

import { ApiError, api, onTokenChanged, tokenValue, type Snapshot } from "../api";
import { enqueueReload, observeExternal, requestRender, state, type Connection } from "../state/store";

let controller: AbortController | null = null;
let reconnectTimer: number | null = null;
let pollTimer: number | null = null;
let failures = 0;
let pollFailures = 0;
let eventSeq = 0;
let applying = false;
let started = false;

function setConnection(connection: Connection): void {
  if (state.connection !== connection) {
    state.connection = connection;
    requestRender();
  }
}

function canApply(): boolean {
  if (document.visibilityState !== "visible") {
    return false;
  }
  const active = document.activeElement;
  return !(
    active instanceof HTMLInputElement ||
    active instanceof HTMLTextAreaElement ||
    active instanceof HTMLSelectElement
  );
}

function markPending(): void {
  eventSeq += 1;
  state.pendingReload = true;
  void applyPending();
}

async function applyPending(): Promise<void> {
  if (applying || !state.pendingReload || state.busy > 0 || !canApply()) {
    return;
  }
  applying = true;
  const seq = eventSeq;
  try {
    await enqueueReload(async () => {
      if (!state.pendingReload) {
        return;
      }
      let fresh: Snapshot;
      try {
        fresh = await api.snapshot();
      } catch (error) {
        if (error instanceof ApiError && (error.status === 409 || error.status === 401)) {
          // 409 is "no repository open": another tab closed the session, so the
          // old snapshot goes away instead of staying on screen as if alive.
          if (seq === eventSeq) {
            state.pendingReload = false;
          }
          if (error.status === 401) {
            state.needsToken = true;
          } else if (state.snapshot !== null) {
            state.snapshot = null;
            requestRender();
          }
        }
        return;
      }
      // A newer event arrived while this fetch was running: keep it pending
      // and let the next pass fetch the newer state.
      if (seq !== eventSeq) {
        return;
      }
      const current = state.snapshot;
      const repoChanged = (current?.repo?.path ?? null) !== (fresh.repo?.path ?? null);
      if (!repoChanged && current && fresh.revision <= current.revision) {
        state.pendingReload = false;
        return;
      }
      const openDiff = repoChanged ? null : (current?.diff ?? null);
      observeExternal(fresh, repoChanged);
      state.snapshot = fresh;
      state.pendingReload = false;
      state.needsToken = false;
      // An open diff is re-read with the same switches after an external change.
      if (openDiff && fresh.files.some((file) => file.path === openDiff.path)) {
        try {
          state.snapshot = await api.action({
            action: "diff",
            path: openDiff.path,
            staged: openDiff.staged,
            context: state.diffContext,
            ignore_whitespace: state.diffIgnoreWhitespace,
          });
        } catch {
          // The file changed again; the next event reloads it.
        }
      }
    });
  } finally {
    applying = false;
    requestRender();
    if (state.pendingReload) {
      void applyPending();
    }
  }
}

function clearTimers(): void {
  if (reconnectTimer !== null) {
    window.clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }
  if (pollTimer !== null) {
    window.clearInterval(pollTimer);
    pollTimer = null;
  }
}

function startPolling(): void {
  if (pollTimer !== null) {
    return;
  }
  setConnection("polling");
  void poll();
  pollTimer = window.setInterval(() => void poll(), 3000);
}

async function poll(): Promise<void> {
  try {
    const snapshot = await api.snapshot();
    pollFailures = 0;
    if (pollTimer !== null) {
      setConnection("polling");
    }
    const current = state.snapshot;
    const repoChanged = (current?.repo?.path ?? null) !== (snapshot.repo?.path ?? null);
    if (repoChanged || (current?.revision ?? -1) < snapshot.revision) {
      markPending();
    }
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      state.needsToken = true;
      setConnection("offline");
      if (pollTimer !== null) {
        window.clearInterval(pollTimer);
        pollTimer = null;
      }
      requestRender();
      return;
    }
    pollFailures += 1;
    if (pollFailures >= 2) {
      // The indicator must not claim "Polling" while every request fails.
      setConnection("offline");
    }
  }
}

async function connect(): Promise<void> {
  if (controller) {
    return;
  }
  const abort = new AbortController();
  controller = abort;
  try {
    const headers: Record<string, string> = {};
    const token = tokenValue();
    if (token) {
      headers.authorization = `Bearer ${token}`;
    }
    const response = await fetch("/api/events", {
      headers,
      signal: abort.signal,
      cache: "no-store",
    });
    if (response.status === 401) {
      // No retry loop: entering/changing the token restarts the stream.
      state.needsToken = true;
      setConnection("offline");
      requestRender();
      return;
    }
    if (!response.ok || !response.body) {
      throw new Error(`event stream ${response.status}`);
    }
    failures = 0;
    if (pollTimer !== null) {
      window.clearInterval(pollTimer);
      pollTimer = null;
    }
    setConnection("live");
    // No replay on the bus: after a (re)connect fetch the snapshot once so
    // changes missed before subscribing or while the stream was down count.
    markPending();
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    for (;;) {
      const { value, done } = await reader.read();
      if (done) {
        break;
      }
      buffer += decoder.decode(value, { stream: true });
      let index: number;
      while ((index = buffer.indexOf("\n\n")) >= 0) {
        const block = buffer.slice(0, index);
        buffer = buffer.slice(index + 2);
        let event = "message";
        let data = "";
        for (const rawLine of block.split("\n")) {
          const line = rawLine.replace(/\r$/, "");
          if (line.startsWith("event:")) {
            event = line.slice(6).trim();
          } else if (line.startsWith("data:")) {
            data = line.slice(5).trim();
          }
        }
        if (event !== "changed") {
          continue;
        }
        try {
          const parsed = JSON.parse(data) as { revision?: unknown };
          const revision = Number(parsed.revision);
          if (Number.isFinite(revision)) {
            // Do not compare revisions here: a new session starts at 0/1, and
            // only applyPending knows whether the repo changed.
            markPending();
          }
        } catch {
          // A malformed event is ignored; the next change tells us again.
        }
      }
    }
    throw new Error("event stream ended");
  } catch {
    if (abort.signal.aborted) {
      return;
    }
    failures += 1;
    if (failures >= 2) {
      startPolling();
    } else {
      setConnection("offline");
    }
    const delay = Math.min(5000, 800 * 2 ** Math.min(failures, 3));
    if (reconnectTimer === null) {
      reconnectTimer = window.setTimeout(() => {
        reconnectTimer = null;
        void connect();
      }, delay);
    }
  } finally {
    if (controller === abort) {
      controller = null;
    }
  }
}

function restart(): void {
  controller?.abort();
  controller = null;
  clearTimers();
  failures = 0;
  setConnection("offline");
  void connect();
}

export function startLive(): void {
  if (started) {
    return;
  }
  started = true;
  onTokenChanged(restart);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") {
      void applyPending();
    }
  });
  document.addEventListener("focusout", () => {
    window.setTimeout(() => void applyPending(), 0);
  });
  window.setInterval(() => void applyPending(), 1500);
  void connect();
}
