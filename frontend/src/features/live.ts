// Live updates: an SSE stream from /api/events tells us when the server saw a
// git change; when the stream fails twice we fall back to polling /api/snapshot.
// A reload is only applied when no action is queued, the tab is visible and
// nobody is typing in a field; otherwise it stays pending and runs afterwards.

import { ApiError, api, onTokenChanged, tokenValue, type Snapshot } from "../api";
import { enqueueReload, requestRender, state, type Connection } from "../state/store";

let controller: AbortController | null = null;
let reconnectTimer: number | null = null;
let pollTimer: number | null = null;
let failures = 0;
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
  state.pendingReload = true;
  void applyPending();
}

async function applyPending(): Promise<void> {
  if (applying || !state.pendingReload || state.busy > 0 || !canApply()) {
    return;
  }
  applying = true;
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
          // 409 is "no repository open", not a failure to report.
          state.pendingReload = false;
          if (error.status === 401) {
            state.needsToken = true;
          }
        }
        return;
      }
      const current = state.snapshot;
      if (current && fresh.revision <= current.revision) {
        state.pendingReload = false;
        return;
      }
      const openDiff = current?.diff ?? null;
      state.snapshot = fresh;
      state.pendingReload = false;
      state.error = null;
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
    if ((state.snapshot?.revision ?? -1) < snapshot.revision) {
      markPending();
    }
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      state.needsToken = true;
      requestRender();
    }
    // 409 (no repo) and transient errors are not shown; the next tick retries.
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
          if (Number.isFinite(revision) && revision > (state.snapshot?.revision ?? 0)) {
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
