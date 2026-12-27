# Scheibe 13 — Betrieb: LAN, Token, Host-Prüfung, Container (Plan)

Datum: 2026-12-27. Basis: `main` bei `703902d` (v0.3.1). Planerische Grundlage:
`docs/analysis/2026-12-26-commitsmith-server-client.md` („Betrieb, Schutz,
Grenzen“).

Ziel: Der Server darf ausdrücklich im LAN laufen — aber nur mit Token und
Host-Prüfung — und ist als Container beschreibbar (Reverse Proxy/TLS bleibt
davor). Default bleibt `127.0.0.1:8787` ohne Token; bestehendes Verhalten und der
JSON-Vertrag bleiben unverändert.

## Entwurf

- **Flags:** `--host <ip>` (Default `127.0.0.1`), `--token-file <pfad>`,
  `--allowed-host <name>` (mehrfach; Hostnamen, unter denen der Server im LAN
  angesprochen wird). Der Token wird getrimmt gelesen; leere/fehlende Datei ist
  ein Startfehler.
- **Regel am Start:** Nicht-Loopback-Bindung ohne `--token-file` → Abbruch mit
  klarer Meldung („binding 0.0.0.0 is not loopback: pass --token-file <path>“).
- **API-Schutz:** Ist ein Token gesetzt, verlangt jedes `/api/*` außer
  `/api/health` `Authorization: Bearer <token>`; sonst `401` mit JSON
  `{"error":"unauthorized: a bearer token is required"}` und
  `WWW-Authenticate: Bearer`. Vergleich konstantzeitig, Schema case-insensitiv.
  Das statische PWA-Shell bleibt frei (keine Repo-Daten); die PWA bekommt ein
  Token-Feld in der Kopfzeile (`localStorage`), das den Header mitschickt.
- **Host-Prüfung (DNS-Rebinding):** Nur bei Nicht-Loopback-Bindung. Erlaubt sind
  `localhost`, IP-Literale (z. B. `192.168.1.20`) und die `--allowed-host`-Namen;
  sonst `403` JSON `{"error":"host not allowed"}`. Loopback-Bindung: keine
  Prüfung (Tests und bisheriges Verhalten unberührt).
- **Kein TLS im Server:** README zeigt Reverse Proxy (Caddy) und `localhost` +
  SSH-Tunnel; PWA im Secure Context nur über HTTPS oder localhost.
- **Container:** `Dockerfile` (Node-Build der PWA, Rust-Release-Build des
  Servers, schlankes Debian-Runtime mit `git`, Nicht-root-Benutzer, `web/` neben
  dem Binary), `.dockerignore`, README-Abschnitt mit `docker run`/Compose
  (Token als Datei gemountet, Repos als Volumes).
- **Nicht in dieser Scheibe:** Auto-Discovery, Multiuser, TLS-Terminierung im
  Server, Repo-Split.

## Review-Fokus

1. Sicherheit: Token nur konstantzeitig verglichen, nie geloggt/ausgegeben;
   `/api/health` einzige offene API-Route; unbekannte `/api/*`-Pfade antworten
   bei aktivem Token 401, nicht 404 (kein Routen-Leak); Loopback-Default
   unverändert; 0.0.0.0 ohne Token startet nicht.
2. Host-Prüfung: greift nur jenseits von Loopback, akzeptiert `localhost`,
   IP-Literale (v4/v6, mit Port) und `--allowed-host` (case-insensitiv),
   lehnt fremde Hostnamen und fehlenden Host ab; Test pinnt das.
3. Bestehende Verträge: JSON-Form aller Fehler, alle bisherigen Tests grün ohne
   Anpassung (außer der frühere Test, der `--host` als unbekannt pinnte).
4. PWA: Token-Feld sendet Bearer, 401 zeigt die Servermeldung, kein `innerHTML`.
5. Container/Doku: Dockerfile plausibel (nicht ausführbar ohne Daemon auf dem
   Host — ehrlich als ungeprüft kennzeichnen), README nennt Flags, Grenzen und
   Reverse-Proxy-Beispiel.

## Tasks

- [x] **Task 1 — Access-Modul (core-frei, server).** `crates/commitsmith-server/src/guard.rs`:
  `Access { token: Option<String>, allowed_hosts: Vec<String> }`, `host_ok`,
  `token_ok`, `read_token`, `same_secret`; Unit-Tests (Host-Fälle, Token-Fälle,
  Datei lesen/leer/fehlt).
- [x] **Task 2 — Router & Flags.** `routes::router_with_access(manager, web,
  &access, enforce_hosts)` mit Token-Middleware auf `/api` (Health frei) und
  Host-Middleware außen; `router_with_web` bleibt als Zugang ohne Schutz.
  `main.rs`: `--host`, `--token-file`, `--allowed-host`, Startprüfung
  (`Access`-Planung als testbare Funktion), Startzeile nennt Bindung + Auth.
- [x] **Task 3 — HTTP-Tests.** 401/403/200-Matrix inkl. `/api/health` offen,
  unbekannter API-Pfad mit Token 401, Host-Fälle, bestehende Tests unverändert.
- [x] **Task 4 — PWA-Token.** `api.ts` (`token` aus `localStorage`, Header),
  `main.ts` (Token-Feld in der Kopfzeile, speichert + `boot()`),
  `style.css`; `npm run build`.
- [x] **Task 5 — Container & Doku.** `Dockerfile`, `.dockerignore`, README
  „Betrieb“ (LAN/Token/Host/Caddy/Container), Moduldoku `lib.rs`/`routes.rs`.
- [x] **Task 6 — Gate, PR, Review, Fixes.** fmt/clippy/`cargo test --quiet`/
  `npm run build`; read-only Review; Befunde abarbeiten; Merge/Release nur nach
  Marc.

## Beispielaufrufe (Doku)

```
# LAN mit Token
commitsmith-server --host 0.0.0.0 --port 8787 --token-file ~/.config/commitsmith/token \
    --allowed-host unraid.lan --repos "~/repos/a,~/repos/b"
# lokal wie bisher
commitsmith-server --repo ~/repos/demo
```

## Umsetzung (27.12.)

- **guard.rs:** `Access::open()`, `Access::new(token, allowed_hosts, bind)`,
  `token_ok` (Bearer, Schema case-insensitiv, konstantzeitig via `same_secret`),
  `host_ok` (Loopback ungeprüft; sonst `localhost`, IP-Literale inkl. `[::1]`,
  `--allowed-host` case-insensitiv), `read_token` (trim, leer/Leerzeichen drin →
  Fehler), 6 Unit-Tests.
- **routes.rs:** `router_with_access(manager, web, &access)`; Token-Middleware
  auf dem `/api`-Nest (Health frei, unbekannte Pfade und `/api`/`/api/` → 401),
  Host-Middleware außen (403 `host not allowed`); `router_with_web` bleibt
  offener Loopback-Modus. 2 neue HTTP-Tests (10 gesamt).
- **main.rs:** `--host` (Default 127.0.0.1), `--token-file`, `--allowed-host`
  (wiederholbar); `access_for()` erzwingt Token jenseits Loopback (Exitcode 2
  mit Hinweis auf `--token-file`), Startzeile nennt `bearer token required` /
  `host check on`. Tests für Flags und Startprüfung.
- **PWA:** Token-Feld (Passwort, `data-focus=token`) in der Kopfzeile, Token in
  `localStorage` (`commitsmith.token`), `api.ts` schickt `Authorization: Bearer`;
  `boot()` löscht ein altes Banner (Smoke-Fund: 401-Banner blieb nach
  Token-Eingabe stehen).
- **Dockerfile/.dockerignore:** Node-Build der PWA, Rust-Release-Build des
  Servers, Debian-Runtime mit `git`, uid 1000, `web/` neben dem Binary, CMD
  `--host 0.0.0.0 --repos /repos --token-file /run/secrets/commitsmith-token`.
  **Nicht gebaut** (auf dem Host läuft kein Docker-Daemon) — als ungeprüft
  gekennzeichnet.
- **README:** „Betrieb im LAN“ (Token, Host-Prüfung, Caddy, SSH-Tunnel,
  Container mit Compose-Beispiel), Server-Absatz und PWA-Absatz angepasst.
- **Smoke:** LAN-Start mit Token-Datei auf `0.0.0.0:8795`: health 200 ohne
  Token, repos 401 (mit `WWW-Authenticate: Bearer`) / 200 mit Token, Shell 200,
  `Host: evil.example` 403, IP-Host 200, `/api/nope`, `/api`, `/api/` ohne Token
  401; `--host 0.0.0.0` ohne Token → Exit 2 mit Meldung; Browser: 401-Banner →
  Token eingeben → Repos laden, Öffnen → Formular (rev 0), Token bleibt nach
  Reload (localStorage).

## Review-Fixes (Verdict: approve with comments; 0 kritische, 3 wichtige Befunde)

- **Token-Datei header-sicher:** `read_token` akzeptiert nur noch sichtbares
  ASCII (RFC-6750-Zeichen: Buchstaben, Ziffern, `- . _ ~ + / =`); Umlaute/BOM
  werden mit klarer Meldung abgelehnt (vorher: Start ok, jeder Request 401).
  Die PWA prüft das Token-Feld genauso, bevor sie speichert. Tests für Umlaut,
  BOM und erlaubte Sonderzeichen.
- **Host-Normalisierung strenger:** `[addr]`/`[addr]:port` nur mit gültigem
  IPv6-Literal (Junk hinter `]` wird abgelehnt), abschließender Punkt (FQDN)
  wird akzeptiert; Tests dafür.
- **Container-Doku ehrlich + Git-Voraussetzungen:** Dockerfile-Kopf und README
  sagen jetzt klar „nicht gebaut/ausgeführt, nicht in der CI“ (statt des
  falschen Daemon-Grunds). README nennt Git-Identität (`user.name/email`),
  Ownership/`safe.directory` (`--user "$(id -u):$(id -g)"`, `~/.gitconfig`
  mounten) und wie `--allowed-host` das Image-CMD ersetzt.
- **Nits umgesetzt:** `Access` mit redigiertem `Debug` (Token nie in `{:?}`);
  Loopback-Regel an einer Stelle (`guard::for_binding`, aus `main` verschoben,
  inkl. `::`/`::1`-Fällen); `/api//health`-Schlupfloch geschlossen (Health-
  Ausnahme über `OriginalUri` exakt `/api/health`) und getestet; 401/403 mit
  `Cache-Control: no-store`; statisches Shell mit CSP (`default-src 'self'`),
  `Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff` (Inline-
  Style im Vorschau-Titel durch CSS-Klasse ersetzt); `boot()` läuft jetzt in
  derselben Promise-Kette wie Aktionen (`openRepoNow`/`bootNow`), damit
  Token-Speichern und Klick nicht rennen; README sagt „konstantzeitig bei
  gleicher Länge“; Tests für 405/OPTIONS ohne Token (401), 405 mit Token,
  Shell/Asset unter falschem Host (403 + no-store), `/api//health`, CSP-Header.
- **Nicht umgesetzt (Nits):** Docker-Build-Caching (Layer-Schnitt) und
  HEALTHCHECK (bräuchte curl im Image); Token-Feld bleibt immer sichtbar.
