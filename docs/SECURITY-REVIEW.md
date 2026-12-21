# Baymax Desktop Pet — Security Review

| | |
|---|---|
| Version reviewed | 0.1.0 |
| Date | 21 December 2026 |
| Platform | Windows 11 (64-bit), Tauri 2.13 + WebView2 |
| Status | Passed for sharing with people you know. Not yet ready for public release (see section 7). |

This document records what the app is able to do on a computer, how it was checked, what was found, what was fixed, and what is still open. Repeat the checklist in section 9 before every release, and add a new row to section 5 each time.

---

## 1. Summary

**No way was found for someone else to use this app to get into a computer.** The app does not open any network port, cannot read or write the user's files (it keeps two small files of its own), and cannot start other programs. There is nothing for an outside attacker to connect to.

**The app is offline unless the user switches the AI assistant on.** The assistant is off until the user types in their own Google Gemini API key. From then on, when the user sends a chat message, the app makes an encrypted connection to one address, `generativelanguage.googleapis.com`, and nowhere else. What the user types in the chat window is sent to Google; section 2.2 says exactly what, and what Google may do with it.

The review did find problems, and all the ones that mattered were fixed:

- **One real hole:** dropping a file or a web link onto the pet would have replaced the pet with that page. Fixed.
- **One privacy leak (affecting the person who builds the installer, not the users):** the program file contained the builder's Windows user-folder path. Fixed.
- **Several hardening gaps:** permissions wider than needed, no content security policy, unchecked input, unused commands. Fixed.

What remains is listed honestly in section 6. The biggest remaining item is outside the code: **the installer is not digitally signed**, so the people you send it to cannot prove the file really came from you.

**A security review lowers risk; it does not prove the absence of every bug.** This one covered the app's own code, its settings and its dependencies. It did not test the Windows WebView2 runtime or Tauri itself beyond checking them against public vulnerability lists.

---

## 2. What the app can and cannot do

The app is made of three parts:

- the **pet page** (the 3D Baymax, drawn by web technology inside a WebView2 window);
- the **chat page** (a second, ordinary-looking window that is only created when the user opens it);
- a small **native shell** (Rust) that owns the windows, the tray icon, the settings, the API key and the connection to Google.

Each page can only ask the shell for the things listed in its own permission file: `src-tauri/capabilities/default.json` for the pet, `src-tauri/capabilities/chat.json` for the chat. Neither page has the other's permissions (tested, section 5).

### 2.1 The pet page is allowed to

| Ability | Why it is needed |
|---|---|
| Listen for events from the shell | The menu choices "Armour", "Wave", "Sleep", and "pet was shown" |
| Read its own window's position and size | To stop the pet getting lost off-screen |
| Read the list of monitors and their sizes | Same reason |
| Move its own window | Dragging, and pulling the pet back on-screen |
| Tell the shell which part of the window is Baymax | So clicks elsewhere pass through to your other apps |
| Ask the shell to show Baymax's menu | Right-click. The page cannot add menu items or decide what they do; the menu is built and handled entirely in the shell (`src-tauri/src/menu.rs`) |

### 2.2 The AI assistant (chat window)

**Off by default.** With no API key saved, the chat window shows only an explanation and a key field, and no code path can reach the network (tested: a message sent with no key made no request).

The chat page is allowed to call seven commands and nothing else: read the status (whether a key exists, the model name, the token counts), save a key, remove the key, change the model name, send a message, start a new chat, reset the token counts. It has no window, file, event, menu or tray permissions.

| Question | Answer |
|---|---|
| What is sent to Google? | The text the user types in the chat window, the earlier messages of the same chat (at most the last 20 exchanges), a fixed instruction telling the model to behave as Baymax, and the list of four actions below. Sent only when the user presses Send. |
| What is never sent? | Files, the screen, the clipboard, the cursor position, the user's name, the PC's name, the token counts, anything typed outside the chat window. The app does not read most of these at all. |
| Where does it go? | One fixed address, `https://generativelanguage.googleapis.com`, over HTTPS with certificate checking by Windows. Redirects are not followed. The release program refuses any non-HTTPS address. |
| Who makes the connection? | Only the native shell (`src-tauri/src/gemini.rs`). The pages' content policy still forbids them from connecting anywhere. |
| Where is the API key? | In Windows Credential Manager, under the name `BaymaxDesktopPet/gemini-api-key`. Not in a file, not in the installer, not in the settings. It is sent only to Google, in a request header (never in the web address). No command gives it back to a page: once saved it cannot be displayed again, only replaced or removed. |
| What can the AI do? | Reply with text, and ask for one of **four fixed actions on Baymax himself**: wave, sleep or wake, armour on or off, size small / medium / large. Each is a fixed function in the shell with its argument checked. Anything else the model asks for is refused (tested with a reply that asked to run a command). |
| What can the AI not do? | Run commands, start programs, open websites, read or write files, see the screen, read the clipboard, change any setting other than the pet's size, or reach the API key. There is no code for any of these, so no instruction, however cleverly worded, can make it happen. |
| How are replies shown? | As plain text. Anything that looks like HTML or script is displayed as characters, not run (tested). |
| What is kept? | The conversation is held in memory and is gone when the app exits or "New chat" is pressed. Only token counts are saved to disk. |

**What Google may do with the messages** (from Google's Gemini API terms, read on 21 December 2026; they can change):

- On the **free plan**, Google may use what is sent and received to improve its products, and human reviewers may read it. The chat window says this before a key can be saved.
- On the **paid plan**, Google says it does not use the content this way.
- The terms state the API is for people aged 18 or over, and they limit use of the free plan in the European Economic Area, Switzerland and the UK.

### 2.3 The app cannot

- Read, create, change or delete the user's files. The only files it touches are its own two (see below).
- Start programs or run commands.
- Connect to anything other than Google's Gemini address, and only when the user has added a key and sends a message.
- Read the keyboard (outside its own chat box), the clipboard, the screen, the microphone or the camera.
- See or control other windows.
- Update itself (there is no auto-updater).

### 2.4 What it does read

- **The mouse cursor position**, about 25 times a second while the pet is visible. This is how it knows whether the cursor is over Baymax (catch the click) or over empty space (let the click through). The position is compared and thrown away; it is never stored, logged or sent. See `src-tauri/src/click_through.rs`.
- **Its own window position and the monitor layout**, when the pet is moved or shown.

Nothing else.

### 2.5 What it writes

- **A settings file**, `%APPDATA%\com.baymax.desktoppet\settings.json`, about 50 bytes, for example `{"size":"medium","model":"gemini-3.8-flash"}`. It is written when you pick a size or change the model. The pages cannot read or write it; only the shell does (`src-tauri/src/settings.rs`).
- **A token-count file**, `usage.json` in the same folder: total requests and tokens, and the same per day for the last 60 days. Numbers and dates only; no message text. It is written after each reply (`src-tauri/src/usage.rs`).
- **One Windows Credential Manager entry**, `BaymaxDesktopPet/gemini-api-key`, only if the user saves a key. "Remove key" in the chat window's Settings deletes it. It can also be seen and deleted in Windows under Control Panel → Credential Manager → Windows Credentials.
- Both files are treated as untrusted when read back. A missing, damaged, oversized or hand-edited file is ignored and the defaults are used. The size must be one of three fixed words. The model name must be short and made only of small letters, digits, dots and dashes, so it cannot change which address is contacted (tested with `../../evil?key=1`).
- Uninstalling leaves these two small files behind unless "delete application data" is ticked in the uninstaller. **The uninstaller does not remove the Credential Manager entry**: use "Remove key" before uninstalling, or delete it in Credential Manager.

---

## 3. How it was checked

| Method | What it covers |
|---|---|
| Manual review of every source file and setting | Permissions, commands, content loading, native code |
| Independent second review (separate reviewer, not shown the first review's conclusions) | Same scope, to catch what one reviewer misses. It also traced behaviour into the Tauri, wry and tao library source code |
| `npm audit` | Known vulnerabilities in JavaScript dependencies |
| `cargo audit` (RustSec advisory database) | Known vulnerabilities in Rust dependencies |
| Scan of the production JavaScript bundle | Development-only code, risky constructs, unexpected web addresses |
| Scan of the release program file | Personal file paths |
| Automated unit tests (Rust) | Navigation guard, input validation for clickable regions |
| Running the real app on Windows | Window, click-through, armour, behaviour after the fixes |
| A stand-in Gemini service on the same PC (development build only) | The whole assistant path without a real key: what is sent, the four actions, hostile replies, HTML in replies, rate limits, token counting |
| One real request to Google with a made-up key | That the encrypted connection works and Google's "bad key" answer is understood. No real key was used at any point in testing |

---

## 4. Findings

Severity: **Medium** = should not be shipped; **Low** = worth fixing, limited impact; **Info** = good to know.

### 4.1 Fixed

| # | Severity | Finding | What was done |
|---|---|---|---|
| F1 | Medium | **Dropping a file or link on the pet replaced it with that page.** Windows' web view navigates to whatever is dropped on it unless told otherwise, and the app had switched that protection off. The page that loaded could not call any app command, but it would have run in a borderless always-on-top window. | Drop handling is back to the safe default (drops are swallowed). A navigation guard was added: the window refuses to load anything except the app's own bundled page (`is_app_page` in `src-tauri/src/lib.rs`). |
| F2 | Medium (privacy of the builder) | **The program file contained the builder's Windows user-folder path** (160 times), e.g. `C:\Users\<name>\.cargo\...`. Anyone with the file could read the name. | New build script `scripts/build-installer.mjs` rewrites those paths, then scans the finished program and **fails the build** if any personal path is left. Always build with `npm run installer`. |
| F3 | Low | **No Content Security Policy.** If hostile script ever ran inside the page, nothing would have stopped it contacting any website. | A strict policy is set in `src-tauri/tauri.conf.json`: scripts and styles only from the app itself, no connections except to the app's own files, no frames, plugins, fonts, media or workers. |
| F4 | Low | **Permissions far wider than needed.** The catch-all `core:default` let the page read the cursor position, find user folders, remove the tray icon (the only way to exit), create menus and more. | Replaced with exactly the seven built-in permissions the app uses (section 2). The app's two own commands were added as named permissions later (F13), making nine. |
| F5 | Low | **Unchecked input.** The page could send the shell an unlimited list of "clickable regions" with any numbers. | At most 16 regions are accepted; anything not a sensible positive-size rectangle is dropped. |
| F6 | Low | **An invisible square could block clicks.** Before the page had loaded, or if it failed to load, the whole transparent window swallowed mouse clicks in the middle of the screen. | Until the page reports where Baymax is, the entire window lets clicks through. The pet stays reachable from the tray. |
| F7 | Info | **An unused "quit" command** was available to the page. | Removed. Exit is handled only by the menu, inside the shell. |
| F8 | Info | **Browser shortcut keys worked** on the pet (Ctrl+R reload, Ctrl+P print). | Disabled. |
| F9 | Low | **Silent start-up failure.** If the app could not start (for example WebView2 missing) it simply vanished. | A message box now explains that Baymax could not start. |
| F10 | Low | **Sounds could pile up** and play all at once if the armour was first toggled from the tray. | Sounds are skipped while audio is still paused by the browser engine. |
| F11 | Low | **The pet could stay off-screen** after a monitor change while hidden, and a window bigger than the screen kept snapping back when dragged. | The position is re-checked each time the pet is shown from the tray; an oversized window is centred. |
| F12 | Low | **Stale armour state** if the 3D model was unloaded mid-transformation. | Unloading now always returns Baymax to the normal form. |
| F13 | Info | **The app's own commands were not permission-gated** the way the built-in ones are (was open item O5). Any page shown in the window could have called them. | Both commands are now declared in `src-tauri/build.rs` and must be granted by name in the capability file. Tested both ways: without the grant they are refused; with it they work. |

### 4.2 Checked and found clean

- **No remote content.** The page loads only files that are compiled into the program. No web requests, no external links, no `eval`, no HTML injection in the app's code. The 3D model has no external references.
- **Assets cannot be swapped.** The page and the model are inside the exe, not loose files next to it.
- **No development leftovers in the release.** The debug handle, the development trigger and the hot-reload hook are all absent from the production bundle. Developer tools are not included in release builds.
- **Native code.** One small `unsafe` block (reading the cursor position); reviewed and sound. No crash paths from page input.
- **Dependencies.** No known vulnerabilities (section 5).

---

## 5. Test record

| Date | Check | Result |
|---|---|---|
| 21 Dec 2026 | `npm audit` (all JavaScript dependencies) | 0 vulnerabilities |
| 21 Dec 2026 | `cargo audit` (378 Rust crates against 1,667 advisories) | 0 vulnerabilities |
| 21 Dec 2026 | Production bundle scan: `__baymax`, `__pet`, development trigger, hot-reload hook, `eval(`, `new Function(`, `localStorage`, `document.cookie`, `WebSocket`, `XMLHttpRequest`, `localhost` | 0 occurrences each |
| 21 Dec 2026 | Production bundle scan: web addresses | Only library documentation links and XML namespace names; none are ever contacted |
| 21 Dec 2026 | Rust unit tests (`npm run test:rust`) | 6 passed: navigation guard allows only the app's page and refuses websites, `file:`, `data:`, `javascript:` and look-alike hosts; region validation drops invalid values and caps the count |
| 21 Dec 2026 | TypeScript check and production build | Passed |
| 21 Dec 2026 | Off-screen recovery logic (8 cases, including a window larger than the screen) | All correct |
| 21 Dec 2026 | Real window after fixes (development build): transparent, on top, 400×400 | Passed |
| 21 Dec 2026 | Click-through after fixes: cursor on belly and head caught; above head, beside arm and in corner passed through | Passed |
| 21 Dec 2026 | Armour assembly and disassembly after fixes, real window | Passed; no permission errors logged |
| 21 Dec 2026 | Release program and installer scanned for the builder's user-folder path (plain and UTF-16 text) | 0 occurrences (was 160 before the fix); the paths now read `~\.cargo\...` |
| 21 Dec 2026 | Release program started with the strict content policy and reduced permissions active | Passed: pet drawn, no error notice (so the 3D model loaded), window 400×400, on top |
| 21 Dec 2026 | Click-through in the release program | Passed: cursor on belly caught, cursor in corner passed through. This also proves the page can still talk to the shell under the new policy |
| 21 Dec 2026 | Installer built with `npm run installer` | 5.23 MB, SHA-256 `b1a47b7abd5ab210bd7465b7b2fc5f60ab4aea898d0c872eb9ac30db6f0bef23` (this build only; the fingerprint changes with every build) |
| 21 Dec 2026 | Click handling after the change to "single click bounces, double-click toggles armour" (preview): single, double, click during transformation, drag, click on empty space | All correct |
| 21 Dec 2026 | Release program and installer scanned for 8 identifiers of the builder: user-folder name, Windows login name, computer name, account email, email domain, git name, git email, any `C:\Users\` path (plain and UTF-16) | 0 occurrences of each, in both files |
| 21 Dec 2026 | 3D model file checked for metadata | Technical data only (assembly offsets, units, material names). No author, no file paths, no photo metadata in the textures |
| 21 Dec 2026 | File properties of the program and installer | Company "baymax", product "Baymax Desktop Pet", no copyright line, not signed |
| 21 Dec 2026 | Rebuilt installer (window 300×300), release program started | Passed: pet drawn, click-through correct. SHA-256 `6897d43056170947daa9adf85ae4ef8c47824cd41d2cae21df71dadbc410758f` |
| 21 Dec 2026 | Rust unit tests after adding the menu and settings | 11 passed. New: a valid settings file is read; empty, non-JSON, wrong-type, unknown-size and cut-off files all give the defaults; unknown fields are ignored; menu ids map only to the three sizes |
| 21 Dec 2026 | Wave and sleep, frame by frame in the preview, round and armoured forms | Passed. After a wave the armoured arm's pieces return exactly to their places (0 drift); starting a transformation mid-wave cancels the wave cleanly; sleep is refused during a transformation; a click, a wave or the armour wakes him |
| 21 Dec 2026 | Right-click menu in the real window (development build), opened and operated by window messages, without moving the mouse | Passed: menu lists Armour, Wave, Sleep, Size (Small / Medium / Large), Show, Hide, Exit. Wave, Sleep, Hide, Show and Exit each did what they say |
| 21 Dec 2026 | Size choices in the real window | Passed: Large 400×400, Medium 300×300, Small 230×230 (logical pixels). Baymax stays in the same spot on screen, the tick moves to the chosen size, and the settings file is updated |
| 21 Dec 2026 | Size remembered across a restart | Passed: closed on Small, started again on Small, centred. The window stays hidden until it has its saved size |
| 21 Dec 2026 | Click-through at the Small size | Passed: belly and head caught; above head, corner and beside arm passed through |
| 21 Dec 2026 | Command gating: build with the commands declared but not granted | Passed (as a refusal): the page could not set clickable regions and could not open the menu. With the two grants added, both work |
| 21 Dec 2026 | `npm audit`, `cargo audit` (378 crates, 1,667 advisories), TypeScript check, after the menu work | 0 vulnerabilities; check passed. No new dependencies were added |
| 21 Dec 2026 | Production bundle scan repeated, plus the new development triggers (`pet:wave`, `pet:click`) | 0 occurrences each |
| 21 Dec 2026 | New release program and installer scanned for the same 8 identifiers of the builder | 0 occurrences of each, in both files |
| 21 Dec 2026 | **Release** program: right-click menu, wave, armour on, wave in armour, armour off, click-through, Exit | Passed. This is the first time the armour transformation was confirmed in the release program |
| 21 Dec 2026 | Installer built with `npm run installer` | 5.24 MB, SHA-256 `b91190594523b2beebc527126cff96795b3f10fd3dd24ec0cd5eea239c73c416` |
| 21 Dec 2026 | Rust unit tests after adding the assistant | 45 passed. New: Gemini replies are read correctly (text, action requests, hidden "thinking" left out, blocked replies, token counts); service errors (bad key, limit reached, unknown model, server unreachable) each map to a plain message; the key travels in a header and never in the address; an unsafe model name is never sent; key text with spaces, line breaks or non-ASCII is refused; token counts add up, roll over by day, drop days older than 60 and survive a damaged file; chat window placement stays on screen |
| 21 Dec 2026 | One real request to Google's Gemini address with a made-up key (development build) | Passed: encrypted connection made, Google answered "key not valid", the app reported "bad key". No real key was used |
| 21 Dec 2026 | Chat page in the browser preview with a scripted stand-in: setup screen, a too-short key, chat, action labels, limit and bad-key messages, Settings, reset counts, remove key (with confirmation) | Passed; no console errors |
| 21 Dec 2026 | **A reply containing HTML and script** (`<b>`, `<img onerror=…>`, `<script>`), preview and real window | Shown as plain characters. No element was created and nothing ran |
| 21 Dec 2026 | Development build against a stand-in Gemini service on the same PC: what the app sends | Passed: `POST /v1beta/models/<model>:generateContent`; key present in the `x-goog-api-key` header and absent from the address; the Baymax instruction and exactly four actions declared (wave, set_sleeping, set_armour, set_size); earlier turns of the chat included |
| 21 Dec 2026 | The four actions asked for by the stand-in, real window | Passed: he waved, put armour on and off, slept and woke, went Large (400×400) and back to Medium (300×300) with the size saved; the chat showed what he did under each reply |
| 21 Dec 2026 | **Hostile reply**: the stand-in asked to run `calc.exe`, to set size "gigantic" and to sleep with a non-boolean value | All three refused ("unknown action", "size must be small, medium or large", "asleep must be true or false"). Calculator did not start. Baymax did not change |
| 21 Dec 2026 | Limit reached (the stand-in answered 429) | Plain message shown; the failed message was not added to the chat history |
| 21 Dec 2026 | No key saved, message sent | Refused inside the app; **0 requests** reached the stand-in |
| 21 Dec 2026 | Key storage | Saving created one Windows Credential Manager entry; "remove key" deleted it; no key text in `settings.json` or `usage.json`. Only a made-up test key was used, under a separate development entry name |
| 21 Dec 2026 | New chat | The next request carried 1 turn instead of the earlier history |
| 21 Dec 2026 | Model name `../../evil?key=1` | Refused; setting unchanged. A valid name was saved and used in the next request |
| 21 Dec 2026 | Token meter | Counts matched the stand-in's numbers, were still there after a restart, and "reset" returned them to zero |
| 21 Dec 2026 | **Permission separation, probed from inside each window** | Pet window: all assistant commands refused. Chat window: assistant commands allowed; the pet's menu command, window position, window close and the (absent) shell plugin all refused |
| 21 Dec 2026 | Chat window: close button, reopen from the menu | Closing hides it and the app keeps running; reopening shows it beside Baymax, on screen |
| 21 Dec 2026 | `npm audit`; `cargo audit` (402 crates, 1,667 advisories) after adding the HTTP library `ureq` (about 18 new crates on Windows, using Windows' own TLS) | 0 vulnerabilities |
| 21 Dec 2026 | Production pages scanned: development triggers (`chat:do`, `__pet`, `pet:*`), the preview stand-in, hot-reload hook, `eval(`, `new Function(`, `localStorage`, `document.cookie`, `WebSocket`, `XMLHttpRequest`, `localhost`, `127.0.0.1`, any Google address | 0 occurrences each. The pages contain no web address at all; `innerHTML` appears only inside the React library, never in the app's code |
| 21 Dec 2026 | Release program scanned for the development-only test switches (`BAYMAX_DEV_API_BASE`, the development credential name, `http://127.0.0.1`) | 0 occurrences each. The only service address in it is `generativelanguage.googleapis.com` |
| 21 Dec 2026 | Release program and installer scanned for the builder's identifiers (user-folder name, login name, computer name, account email domain, git name, any `C:\Users\` path; plain and UTF-16) | 0 occurrences of each, in both files |
| 21 Dec 2026 | Source files scanned for the same identifiers and for key-shaped text | Clean, apart from the Blender work file in `assets-source/`, which is excluded from uploads by `.gitignore` |
| 21 Dec 2026 | **Release** program: menu with the new Chat entry, wave, sleep, chat window opens showing the explanation and key field, closing it hides it, Exit | Passed. With no key saved the program held **no network connection and no listening port** |

### Not tested by hand

These were fixed in code and reviewed, but nobody has tried them on a real machine yet:

- **The assistant with a real Gemini key** (open item O8). No real key was used in any test.
- Sending a chat message in the **release** program. It was tested in the development build; the release program was checked up to the key screen, and its connection code was tested separately (see the record).
- Typing and clicking in the chat window with a real keyboard and mouse. The real window was driven by development-only test hooks; buttons were clicked in the browser preview.
- The chat window on a display with scaling other than 100%, and next to a pet on a second monitor.
- Dropping a file or link onto the pet (F1). The guard is unit-tested; the drop itself is not.
- Ctrl+R and Ctrl+P on the pet (F8).
- The start-up failure message box (F9).
- Sounds (F10): no errors, but not listened to.
- The tray icon's menu. It is the same menu object as the right-click menu, which was tested, but the tray icon itself was not clicked.
- A real right-click, double-click and drag with a physical mouse. The right-click was tested by sending the window the same messages a mouse produces (so the user's cursor was never moved); double-click and drag were tested in the browser preview only.
- A second monitor. (The pet itself has now been run at both 100% and 150% display scaling.)
- Installing with the installer on a second PC.

---

## 6. Open items

| # | Severity | Item | Plan |
|---|---|---|---|
| O1 | Medium (trust) | **The installer is not digitally signed.** Windows shows a "Windows protected your PC" warning, PCs with Smart App Control block it completely, and recipients cannot verify the file came from you. Someone who intercepts or re-hosts the file could alter it. | Share from one place only and publish the SHA-256 fingerprint that `npm run installer` prints. For a public release, buy a code-signing certificate. |
| O2 | Low | **Snap-back while dragging.** If you drag the pet past the screen edge and pause while still holding the mouse button, it can jump back and jitter. | Fix with the interaction rework. Deliberately not fixed by reading the mouse-button state globally, to avoid adding input-monitoring code. |
| O3 | Low, unconfirmed | **Dragging might stop working** after a very fast press-flick-release, until restart. Seen only in code reading. | Try to reproduce by hand; fix if real. |
| O4 | Low | **Pop-up windows are not explicitly blocked.** No app code opens one, and the content policy stops injected script, so there is no known way to trigger this. | Add an explicit block when the window is next reworked. |
| O8 | Medium (untested) | **The assistant has never been run with a real Gemini key.** Everything was tested against a stand-in that follows Google's published format, plus one real request with a made-up key. A real reply could differ in ways the stand-in does not show. | The owner tries it with their own key: a normal reply, each of the four actions, the token meter against the numbers in Google AI Studio. |
| O9 | Low | **The uninstaller leaves the saved API key** in Windows Credential Manager. | Use "Remove key" first. Consider removing it from the uninstaller in a later version. |
| O10 | Info | **Google's free-plan limits are not known to the app.** It reports a limit only when Google refuses a request. | Acceptable; the token meter shows local counts. |
| O6 | Info | **Idle cost while hidden is unmeasured.** The cursor check slows to about twice a second, but whether the 3D view stops drawing is not verified. | Measure in the optimisation phase. |
| O7 | Info | **A display-scaling change while the pet is visible** does not trigger the on-screen check. Showing it from the tray does. | Minor; fix in the optimisation phase. |

---

## 7. Things outside the app's control

- **WebView2.** The pet's page runs in Microsoft's WebView2 runtime, the same engine as the Edge browser. It is updated by Windows, not by this app. Like Edge, the runtime may contact Microsoft on its own schedule. The app keeps a small cache folder for it at `%LOCALAPPDATA%\com.baymax.desktoppet\`; the app itself writes nothing there.
- **Installing.** If a PC does not have WebView2 (rare on Windows 10 and 11), the installer downloads it from Microsoft. This is the only time anything is downloaded.
- **Smart App Control and antivirus.** An unsigned program that watches the cursor position and sits on top of other windows can be flagged by security software. That is expected for an unsigned pet app and is another reason to sign a public release.
- **Google.** Once the user switches the assistant on, what they type in the chat is handled by Google under Google's terms (section 2.2). The app cannot control what Google does with it, how long it is kept, or what limits apply. The API key belongs to the user's Google account: anyone who gets the key can use that account's quota, so it should be treated like a password. If a key is ever exposed, delete it in Google AI Studio and create a new one.
- **Other programs on the same Windows account.** Windows Credential Manager protects the key from other users of the PC and keeps it out of plain files, but a program already running as the same user can ask Windows for it. That is true of every app that stores a credential this way. It is far better than a file, and not a defence against malware already on the PC.
- **Where the file comes from.** The app can only be as trustworthy as the copy people receive. See O1.
- **The character.** Baymax is a Disney character. This is a legal matter, not a security one, but it limits where the app can be published.

---

## 8. Rules for future features

The app is safe today mainly because it can do so little. Each new feature below changes that, so decide these before building.

### System monitoring (CPU, memory, battery, network speed)

- Read-only. Numbers only; never process names, window titles, file names or network addresses unless there is a clear reason and the user has switched it on.
- Read in the native shell and send only the finished numbers to the page.
- Nothing leaves the computer.

### AI assistant (built; these rules stay in force)

- This is the riskiest feature, because it needs the internet and handles what the user types.
- **Off by default.** The user switches it on and supplies their own API key.
- The key is stored in Windows Credential Manager, never in a plain file and never inside the installer. No command may return it to a page.
- The pages must not talk to the AI service directly. The native shell makes the request to **one fixed address**, and the content policy stays as strict as it is now.
- AI replies are shown as plain text, never as HTML.
- Tell the user clearly, before they switch it on, that what they type is sent to the AI company.
- **Change from the first version of this rule:** the assistant was to reply with text only. It may now also ask for four actions on Baymax himself (wave, sleep, armour, size). This was accepted because each is cosmetic, fixed in code, takes only a checked yes/no or one of three words, and touches nothing outside the pet. The size is the only setting it can change.

### AI actions on the PC (next phase, not built)

An assistant that can act on the computer can be tricked by text it reads into acting for someone else. So:

- Every action is a **fixed function in the shell** with checked arguments. Never a general "run this command", "open this path" or "fetch this address".
- Anything that touches the PC outside the pet (opening an app or a website, setting a timer) needs the user to press **Allow** each time, in a prompt drawn by the app that shows exactly what will happen. The AI cannot press it.
- Apps and websites come from a short list the user can see, not from free text written by the model.
- The assistant must never be given the content of files, web pages, the clipboard or the screen. With nothing untrusted to read, it has nothing that can trick it.
- No action may read or reveal the API key, change the assistant's own rules, or switch off a prompt.

### Settings and saved position

- Store only in the app's own folder, through the shell, with every value checked when read back (a damaged or edited file must not break the app). The size setting already follows this; a saved position must too (and must be checked against the current monitors before it is used).
- Every new command a page can call must be added to `src-tauri/build.rs` and granted by name in that page's capability file only.

### Never add without a new security review

- The Tauri `shell`, `fs`, `http`, `process` or `updater` plugins.
- A second network address, or any way for the address to come from a setting, a file or the AI.
- Any permission ending in `:default` (they are bundles; grant single permissions instead).
- Loading any page, script, model or image from the internet.
- Auto-start with Windows without asking the user first.

---

## 9. Checklist before every release

1. `npm run audit:all` — no known vulnerabilities in JavaScript or Rust dependencies.
2. `npm run test:rust` — all tests pass.
3. `npm run installer` — build succeeds and prints **"Privacy check passed"**.
4. Open `src-tauri/capabilities/default.json` and `chat.json` — only single permissions, nothing ending in `:default`, nothing new that this document does not explain, and no assistant command granted to the pet's window.
5. Open `src-tauri/tauri.conf.json` — the content policy (`csp`) is still set and has not been loosened.
6. Install on a PC that is **not** the development PC. Check: the pet appears, clicks outside it reach other apps, right-clicking Baymax and right-clicking his tray icon both open the menu, every menu item works, "Exit Application" really closes it (no `baymax-desktop-pet.exe` left in Task Manager).
7. Drop a file and a browser link onto the pet. Nothing should happen.
7a. Open the chat with no key saved: only the explanation and the key field appear. With a key: send a message, ask for a wave, check the token meter moves, press "Remove key" and confirm the entry is gone from Windows Credential Manager.
7b. Search the project for your own API key before publishing the source. It must not be in any file.
8. Uninstall. Check the program folder is gone.
9. Write down the installer's SHA-256 fingerprint and publish it next to the download.
10. Add a row to the test record in section 5.

---

## 10. Publishing without exposing yourself

### What is inside the installer

Only these, and nothing else:

- the program (`baymax-desktop-pet.exe`), which contains the pet's page, the chat page, the 3D model and the icons;
- an uninstaller;
- on PCs that lack it, a small Microsoft downloader for WebView2.

**Nothing from the builder's laptop is included**: no documents, no source code, no project folder, no accounts, no settings, **no API key** (the key lives in Windows Credential Manager on the PC where it was typed, and the build never reads it). The scans in section 5 confirm that the builder's user name, login name, computer name, email and file paths do not appear anywhere in the program or the installer.

### What can still identify you

The file is clean; the *way it is published* is where identity can show.

| Where | What people could see | How to control it |
|---|---|---|
| The download page (GitHub, Google Drive, a website) | The name of the account that uploaded it. Google Drive shows the owner's name and often their email. | Publish from an account whose public name you are happy to show. Avoid sharing from a personal Google Drive. |
| The source code, if you publish it | Every saved change ("commit") records a name and email. | Set a neutral name and GitHub's private "noreply" email before the first commit. This project is not under git yet, so nothing is recorded so far. |
| A code-signing certificate | The legal name of the certificate owner is shown to every user. This is the point of signing. | Signing and anonymity pull in opposite directions: choose trust (signed, your name or company visible) or anonymity (unsigned, Windows warning). |
| A website domain | Domain registration records. | Use the registrar's privacy option, or use a hosted page instead of your own domain. |

### Recommended way to publish

1. Build with `npm run installer` and keep the SHA-256 fingerprint it prints.
2. Put the installer on a **GitHub Releases** page, from an account with a neutral public name. This gives one stable download link, a visible history, and GitHub shows the file's fingerprint.
3. Write the fingerprint on the download page so people can check their copy.
4. Say plainly on the page what the app does and does not do (section 2 of this document), and that Windows will show a warning because the file is unsigned.
5. Only ever link to that one page. Do not send the file around through chats or other sites, where it could be swapped for an altered copy.

For a wider public release, add a code-signing certificate so the Windows warning goes away. It is the only thing that removes it.
