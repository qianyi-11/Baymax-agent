# Baymax Desktop Pet — Security Review

| | |
|---|---|
| Version reviewed | 0.1.0 |
| Date | 21–22 December 2026 |
| Platform | Windows 11 (64-bit), Tauri 2.13 + WebView2 |
| Status | Passed for sharing with people you know. Not yet ready for public release (see sections 6 and 7). The AI assistant has been tried once with a real Gemini key, by the owner: Google did not answer within 90 seconds. The cause was addressed but a successful real reply has not been seen yet (open item O8). |

This document records what the app is able to do on a computer, how it was checked, what was found, what was fixed, and what is still open. Repeat the checklist in section 9 before every release, and add a new row to section 5 each time.

---

## 1. Summary

**No way was found for someone else to use this app to get into a computer.** The app does not open any network port, cannot write or change the user's files (it keeps two small files of its own), reads no file of the user's except token counts from Claude Code's log files when the user opens the AI usage window (section 2.3), and cannot start other programs. There is nothing for an outside attacker to connect to.

**The app is offline unless the user switches the AI assistant on.** The assistant is off until the user types in their own Google Gemini API key. From then on, when the user sends a chat message, the app makes an encrypted connection to one address, `generativelanguage.googleapis.com`, and nowhere else. What the user types in the chat window is sent to Google; section 2.2 says exactly what, and what Google may do with it.

The review did find problems, and all the ones that mattered were fixed:

- **One real hole:** dropping a file or a web link onto the pet would have replaced the pet with that page. Fixed.
- **One privacy leak (affecting the person who builds the installer, not the users):** the program file contained the builder's Windows user-folder path. Fixed.
- **Several hardening gaps:** permissions wider than needed, no content security policy, unchecked input, unused commands. Fixed.

Adding the AI assistant brought a second round of review (findings F14 to F22). An independent reviewer found **no way for the API key to leak and no way for the AI to do anything beyond four actions on the pet itself**, and nine smaller problems, which were fixed.

The AI usage window, the only feature that reads files the app did not write, had its own independent review (findings F26 to F32). It found **no way for conversation text to reach the screen, a file or the network, and no way to crash the app**. It found one medium problem (a refresh could overrun its time limit on a damaged or huge log folder) and six smaller ones. All were fixed and tested; the counts matched an independent count of the same files exactly.

Screen time and the glance bubble (findings F33 to F40) had their own independent review. Screen time is **off until the user turns it on**, and then notes only which program is in front and whether the screen is on: **never window titles or contents**. Nothing is sent anywhere and the assistant cannot see it. The review found one medium problem (the bubble could get stuck on screen, and keep reading Claude Code's logs while stuck) and five smaller ones. All were fixed and tested.

What remains is listed honestly in section 6. The biggest remaining item is outside the code: **the installer is not digitally signed**, so the people you send it to cannot prove the file really came from you.

**A security review lowers risk; it does not prove the absence of every bug.** This one covered the app's own code, its settings and its dependencies. It did not test the Windows WebView2 runtime or Tauri itself beyond checking them against public vulnerability lists.

---

## 2. What the app can and cannot do

The app is made of four parts:

- the **pet page** (the 3D Baymax, drawn by web technology inside a WebView2 window);
- the **chat page** (a second, ordinary-looking window that is only created when the user opens it);
- the **usage page** (a third small window, "Screen time & AI usage", also only created when the user opens it);
- the **glance bubble** (a fourth, tiny window shown above Baymax when the cursor rests on him for 3 seconds; it never takes the keyboard and clicks pass through it);
- a small **native shell** (Rust) that owns the windows, the tray icon, the settings, the API key, the connection to Google, the reading of Claude Code's logs and, if the user turns it on, the screen-time count.

Each page can only ask the shell for the things listed in its own permission file: `src-tauri/capabilities/default.json` for the pet, `chat.json` for the chat, `usage.json` for the usage window, `glance.json` for the bubble. No page has another's permissions (tested, section 5).

### 2.1 The pet page is allowed to

| Ability | Why it is needed |
|---|---|
| Listen for events from the shell | The menu choices "Armour", "Wave", "Sleep", and "pet was shown" |
| Read its own window's position and size | To stop the pet getting lost off-screen |
| Read the list of monitors and their sizes | Same reason |
| Move its own window | Dragging, and pulling the pet back on-screen |
| Tell the shell which part of the window is Baymax | So clicks elsewhere pass through to your other apps |
| Ask the shell to show Baymax's menu | Right-click. The page cannot add menu items or decide what they do; the menu is built and handled entirely in the shell (`src-tauri/src/menu.rs`) |
| Ask the shell to put the glance bubble away | Any press on Baymax hides it until the cursor leaves him. The command takes no input and can only hide it |

### 2.2 The AI assistant (chat window)

**Off by default.** With no API key saved, the chat window shows only an explanation and a key field, and no code path can reach the network (tested: a message sent with no key made no request).

The chat page is allowed to call eight commands and nothing else: read the status (whether a key exists, the model name, the token counts), save a key, remove the key, change the model name, send a message, stop waiting for an answer, start a new chat, reset the token counts. It has no window, file, event, menu or tray permissions.

| Question | Answer |
|---|---|
| What is sent to Google? | The text the user types in the chat window, the earlier messages of the same chat (at most the last 20 exchanges), a fixed instruction telling the model to behave as Baymax, the list of four actions below, and two fixed settings (a limit on the reply's length, and a request to keep the model's "thinking" short so answers come sooner). Sent only when the user presses Send. |
| What is never sent? | Files, the screen, the clipboard, the cursor position, the user's name, the PC's name, the token counts, anything typed outside the chat window. The app does not read most of these at all. |
| Where does it go? | One fixed address, `https://generativelanguage.googleapis.com`, over HTTPS with certificate checking by Windows. Redirects are not followed. The release program refuses any non-HTTPS address. |
| Who makes the connection? | Only the native shell (`src-tauri/src/gemini.rs`). The pages' content policy still forbids them from connecting anywhere. |
| Where is the API key? | In Windows Credential Manager, under the name `BaymaxDesktopPet/gemini-api-key`. Not in a file, not in the installer, not in the settings. It is sent only to Google, in a request header (never in the web address). No command gives it back to a page: once saved it cannot be displayed again, only replaced or removed. |
| What can the AI do? | Reply with text, and ask for one of **four fixed actions on Baymax himself**: wave, sleep or wake, armour on or off, size small / medium / large. Each is a fixed function in the shell with its argument checked. Anything else the model asks for is refused (tested with a reply that asked to run a command). |
| What can the AI not do? | Run commands, start programs, open websites, read or write files, see the screen, read the clipboard, change any setting other than the pet's size, or reach the API key. There is no code for any of these, so no instruction, however cleverly worded, can make it happen. |
| What does Stop do? | It stops the app waiting. The reply, if Google still sends one, is thrown away: it is not shown, not remembered, and none of its actions are carried out. The request already sent cannot be recalled, so Google has still received that message, and any tokens it used are still counted. |
| How long does the app wait? | 15 seconds to connect and 90 seconds in total, then it gives up and says which of the two happened. |
| How are replies shown? | As plain text. Anything that looks like HTML or script is displayed as characters, not run (tested). |
| What is kept? | The conversation is held in memory and is gone when the app exits or "New chat" is pressed. Only token counts are saved to disk. |

**What Google may do with the messages** (from Google's Gemini API terms, read on 21 December 2026; they can change):

- On the **free plan**, Google may use what is sent and received to improve its products, and human reviewers may read it. The chat window says this before a key can be saved.
- On the **paid plan**, Google says it does not use the content this way.
- The terms state the API is for people aged 18 or over, and they limit use of the free plan in the European Economic Area, Switzerland and the UK.

### 2.3 The AI usage window

Opened from the menu ("Screen time & AI usage…"). It shows screen time (section 2.4) if the user has turned it on, and token counts for Claude Code and for Baymax's own chat. This is the only feature that reads files the app did not write, so it is described in full.

The usage page is allowed to call **three commands and nothing else**: "give me the current numbers" (no input, so the page cannot choose what is read), "turn screen time on or off" (one yes/no) and "delete screen time" (no input). The page has no assistant, window, file, event, menu or tray permissions. Each command also checks for itself that the caller is the usage window, in case the permission file is ever changed by mistake.

| Question | Answer |
|---|---|
| What is read? | Claude Code's own log files: `.claude\projects\<project>\<session>.jsonl` and `...\<session>\subagents\<agent>.jsonl` inside the user's home folder. Nothing else in that folder (saved tool output, notes, images) and nothing outside it. |
| Who chooses the folder? | The code. It is the home folder Windows reports plus a fixed name. No page, setting, file content or AI reply can change it. |
| Can a link in that folder lead the reader elsewhere? | No. Links and junctions are never followed, including one in place of `.claude` or `projects` themselves. A file is opened in a way that never follows a link, and what was actually opened is checked to be an ordinary file before anything is read (tested with junctions pointing outside the folder). |
| What is in those files? | **The user's whole Claude Code conversations**, as well as the numbers. This is why the next rows matter. |
| What is kept? | For each AI reply: four token counts, the model's name, the time, and a number made from the reply's id so that a reply logged twice is counted once. Each line passes through memory once while the numbers are found; the conversation text and ids are not stored. The paths of the log files being followed are held in memory while the window is open and are never shown or sent. Nothing is written to disk. When the window closes, everything that was read is cleared from memory. |
| What reaches the page? | Totals (last hour, today, last 7 days), today's totals per model, and how long ago the newest reply was. Model names are limited to letters, digits, dot, dash and underscore; anything else is shown as "other". |
| Is anything sent? | No. The usage window has no network ability, and the assistant cannot ask for these numbers: they are never part of what is sent to Google. |
| Is anything changed? | No. Files are opened for reading only. Nothing in that folder is created, changed or deleted. |
| When does it read? | Only while the usage window is open **and on screen** (every 3 seconds), or while the glance bubble is showing (every second). Each file is read once; afterwards only what has been added. The window has no minimise button; if Windows minimises it another way, the shell opens no file until it is shown again. Closing the window stops the reading; what was read is forgotten 10 minutes after neither the window nor the bubble has been on screen. A user who never opens the window and never rests the cursor on Baymax never has these files read. |
| What if the files are damaged or hostile? | They belong to another program, so they are treated as untrusted. A line over 16 MB is passed over without being kept in memory. Each refresh stops after about a third of a second wherever it has got to (in the middle of a file, of an over-long line, or of the search for files) and carries on from there next time. The number of files, folder entries, replies and model names is capped; if a cap is reached, the window says the numbers are incomplete instead of showing them as exact. Any line that is not exactly the expected shape is ignored. |
| How accurate is it? | It matched an independent count of the same files exactly (section 5). It is a count of what Claude Code logged on **this PC**; it is not Anthropic's billing, and use on other devices or in the Claude website is not included. |

### 2.4 Screen time and the glance bubble

**Off by default.** Nothing below is collected until the user presses "Turn on screen time" in the usage window. "Turn off" stops it at once; "Delete history" removes everything recorded, on disk and in memory.

| Question | Answer |
|---|---|
| What is looked at? | Every 5 seconds, while it is on: (1) whether the display is on, as Windows reports it; (2) whether the PC is locked or a sign-in or permission screen is showing; (3) which program owns the window in front. For (3) the shell asks Windows for that program's file path, with the least access Windows offers, and turns it into a name: the "File description" its maker put in the program (for example "Google Chrome"), or else the file name. Windows' shared host for Microsoft Store apps is counted as "Windows app". The name of a program is looked up once and remembered; while the same window stays in front, Windows is not asked again. |
| What is never looked at? | **Window titles** (they hold web page names, document names and message text), anything inside any window, what is typed, the screen's contents, web addresses, and programs' command lines. There is no code that reads any of these. |
| What is kept? | Per day: seconds the screen was on and unlocked, and seconds per app name. At most 60 app names a day (the rest go into "Other apps"), names cut to 40 characters and limited to letters, digits, spaces and a few punctuation marks, 7 days. The file path of a program is used only to find its name and is never stored. |
| Where? | `%APPDATA%\com.baymax.desktoppet\screen_time.json`, written at most once a minute and on Exit. A few kilobytes. |
| Who can see it? | The usage window (today's apps, the last 7 days) and the glance bubble (today's total and the top app). **The assistant cannot**: none of it is ever part of what is sent to Google, and the assistant has no action that reads, changes or turns on screen time. Nothing is sent anywhere. |
| What if the file is damaged or edited? | It is treated as untrusted: a file over 256 KB is ignored; dates must be real dates, numbers are capped at 25 hours a day, names are cleaned and capped as above, and days older than a week are dropped. |
| What does it cost? | Measured in the development build: about 0.4 s of processor time a minute, one small file write a minute, no reads. With screen time off: nothing. |

**The glance bubble.** After the cursor has rested on Baymax for 3 seconds a small window appears above him, showing today's screen time and top app (if screen time is on), Claude Code's tokens today (if its logs are on this PC) and Baymax's own chat tokens today. It is created without the right to take focus, shown without activating it, and clicks pass straight through it, so it cannot catch typing or clicks meant for other apps (tested: the window in front stayed the same). It goes when the cursor leaves Baymax, when he is pressed or dragged, or when he is hidden. Its page may call one command, "give me the bubble's numbers", which takes no input and answers nothing while the bubble is hidden; the page asks only while it is showing.

### 2.5 The app cannot

- Create, change or delete the user's files. The only files it writes are its own (see below).
- Read the user's files, with the one exception above: token counts from Claude Code's logs, while the usage window or the glance bubble is on screen.
- Start programs or run commands.
- Connect to anything other than Google's Gemini address, and only when the user has added a key and sends a message.
- Read the keyboard (outside its own chat box), the clipboard, the screen, the microphone or the camera.
- Read other windows' titles or contents, or control other windows. (With screen time on, it does learn **which program** is in front; see 2.4.)
- Update itself (there is no auto-updater).

### 2.6 What it does read

- **Claude Code's log files**, only while the usage window or the glance bubble is on screen, for the numbers described in section 2.3.
- **With screen time on:** the display's on/off state, whether the PC is locked, and the program in front with its description (section 2.4).
- **The mouse cursor position**, about 25 times a second while the pet is visible. This is how it knows whether the cursor is over Baymax (catch the click) or over empty space (let the click through). The position is compared and thrown away; it is never stored, logged or sent. See `src-tauri/src/click_through.rs`.
- **Its own window position and the monitor layout**, when the pet is moved or shown.

Nothing else.

### 2.7 What it writes

- **A settings file**, `%APPDATA%\com.baymax.desktoppet\settings.json`, about 70 bytes, for example `{"size":"medium","model":"gemini-3.8-flash","screenTime":false}`. It is written when you pick a size, change the model or turn screen time on or off. Screen time is on only if the file says exactly `true`. The pages cannot read or write it; only the shell does (`src-tauri/src/settings.rs`).
- **A token-count file**, `usage.json` in the same folder: total requests and tokens, and the same per day for the last 60 days. Numbers and dates only; no message text. It is written after each reply (`src-tauri/src/usage.rs`).
- **A screen-time file**, `screen_time.json` in the same folder, only if screen time has been turned on (section 2.4).
- **One Windows Credential Manager entry**, `BaymaxDesktopPet/gemini-api-key`, only if the user saves a key. "Remove key" in the chat window's Settings deletes it. It can also be seen and deleted in Windows under Control Panel → Credential Manager → Windows Credentials.
- All these files are treated as untrusted when read back. A missing, damaged, oversized or hand-edited file is ignored and the defaults are used. The size must be one of three fixed words. The model name must be short and made only of small letters, digits, dots and dashes, so it cannot change which address is contacted (tested with `../../evil?key=1`).
- Uninstalling leaves these small files behind unless "delete application data" is ticked in the uninstaller. **The uninstaller does not remove the Credential Manager entry**: use "Remove key" before uninstalling, or delete it in Credential Manager.

---

## 3. How it was checked

| Method | What it covers |
|---|---|
| Manual review of every source file and setting | Permissions, commands, content loading, native code |
| Independent second review (separate reviewer, not shown the first review's conclusions) | Same scope, to catch what one reviewer misses. It also traced behaviour into the Tauri, wry and tao library source code |
| Independent review of the assistant code (separate reviewer, given the intended design and asked to find where the code breaks it) | Key handling, the network path, what the AI and the page can cause, files, permissions, development-only code. It traced behaviour into the ureq, Tauri and wry library source code. It read the code; it did not run it |
| Independent review of the AI usage reader (separate reviewer, read-only, asked to find any way the log files could leak, crash the app, slow it down or be used to reach other files) | `claude_usage.rs`, `usage_window.rs`, the usage page and its permission file. It traced permission handling into the Tauri source. It read the code; it did not run it. Its findings are F26–F32 |
| Independent review of screen time and the glance bubble (separate reviewer, read-only, not shown my conclusions, asked to find any way titles or contents could be read, data could leak or outlive its 7 days, the assistant could reach it, the bubble could take input, or the code could crash, stall or keep working while hidden) | `screen_time.rs`, `glance_window.rs`, the hover logic in `click_through.rs`, the new pages and permission files, and the wiring. It read the code; it did not run it. Its findings are F33–F39 |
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
| F14 | Low-Medium (privacy) | **Reloading the chat window hid the conversation, but it was still being sent.** After a reload (F5, or Refresh in the page's menu) the window looked empty while the shell still remembered up to 20 exchanges and sent them to Google with the next message. "New chat" was greyed out, so the user could not clear it. | The chat page now tells the shell to forget the conversation every time it loads, so what is remembered can never be more than what is on screen. Browser shortcut keys are disabled in the chat window and the page's own menu is removed (text boxes keep theirs, for pasting). Tested: after a reload the next request carried 1 turn. |
| F15 | Low-Medium (privacy) | **Removing the key while Baymax was answering did not fully stop that answer**, and in one case put the "forgotten" exchange back into memory. | Clearing the chat or removing the key now cancels any answer on its way: nothing more is sent for it and it is never remembered. Tested: key removed mid-answer, then the next chat carried 1 turn. |
| F16 | Low | **Proxy settings in environment variables were honoured.** With `HTTPS_PROXY` set, the connection would have gone through that proxy. The content stayed encrypted to Google, but the proxy would have seen that the app was contacting Google, which contradicted "one address only". | Proxy variables are now ignored; the app connects straight to Google. |
| F17 | Low (hardening) | **The page guard accepted look-alike addresses**: the app's internal address on any port, or with `https`. No way to reach such a page was found, but one on another port would have been treated as the app and given the chat commands. | Only the exact internal address is accepted. Unit tests added for the look-alikes. |
| F18 | Low (development only) | **The test hooks on the development server could be called by any web page** open in a browser on the developer's PC while `tauri dev` was running, and one hook passed a key in a web address. Not present in the released program. | The hooks now require a header that web pages cannot send, and the key hook was removed. |
| F19 | Low | **Two settings changes at the same moment could overwrite each other** (a menu click and the assistant), leaving the file wrong or damaged (which resets it to defaults). | The file is now written while the settings are locked. |
| F20 | Low | **Token counts from the network were added without overflow protection.** | Saturating addition; unit test with the largest possible numbers. |
| F21 | Low | **Two pieces of text from the service were shown without limits**, and nothing enforced that an error message could not quote the key. Both were shown as plain text, so nothing could run. | The block reason is cut to one short line; the key is removed from any error text before it is shown. Unit tests added. |
| F22 | Info | **Wording promised slightly more than the code guarantees**: "not put in a file" (Windows itself stores the credential on disk, encrypted) and "only this code can read it" (another program running as the same user can ask Windows for it). | The on-screen notice and the comments now say what is true. Section 7 explains the limit. |

| F23 | Low (usability) | **A real request waited the full 90 seconds with nothing on screen but "Baymax is thinking…", and the message did not say what had happened.** Reported by the owner on first use with a real key. The network and the connection code were checked and were not at fault (see the test record): Google's newer models "think" before answering, at a medium level by default. | Requests now ask for the lowest thinking level Google documents for this model. A model that refuses that setting gets one retry without it. The chat shows the seconds passed and a Stop button. "Could not connect in time" and "did not answer within 90 seconds" are now separate messages, and the second suggests a faster model. |
| F24 | Low | **Opening the app twice started two pets.** Both shared one settings file and one token-count file and could overwrite each other's changes. Found on the owner's PC, where two copies were running. | The app now marks itself as running with a named Windows object (per sign-in session, nothing on disk, no network port). A second copy shows the first one and exits. Tested in the development and release programs. |
| F26 | Medium | **A refresh of the usage numbers could run far longer than its time limit**, holding the lock the next refresh waits for. An over-long line with no end yet was read again in full on every refresh with no time check; the search for log files was outside the limit and ran every 3 seconds; and every known file was reopened on every refresh, newest first, so on a huge folder older files might never be reached. Needs a damaged or very large log folder; Claude Code's normal logs did not trigger it. | Every loop now checks the time, including while passing over an over-long line and while searching. Where it stopped is remembered and the next refresh carries on from there, taking files in turn. The search runs every 30 seconds instead of every 3, unchanged files are skipped, and quiet files are looked at every 15 seconds. Tested with a 16 MB unfinished line (read once, then resumed) and a deadline in the middle of a line; on this PC's real logs the longest refresh measured 351 ms. |
| F27 | Low | **The check that a log file was not a link happened before the file was opened**, so a program running as the same user could swap a file for a link in between. `.claude` itself was not checked, and unusual file names (device names) were not ruled out. | Files are now opened in a way that never follows a link, and the opened file itself is checked to be an ordinary file. Each of `.claude` and `projects` must be a real folder, and the folder's full literal path is used. Tested with junctions in place of a project, a `subagents` folder, `.claude` and `projects`. |
| F28 | Low | **Changing the PC's clock could lose replies until restart**, and a file replaced by another of the same or greater length was not noticed. | A reply's time no longer has an upper bound when it is stored (future times are left out only when totals are made, so they count once the clock is right). A clock set back or forward by a day starts the count again from the files. A file whose creation time changes is read again from the start. Tested. |
| F29 | Low | **Limits were silent.** The file limit was applied before sorting (so it could drop the newest files), and reaching any limit showed lower numbers as if they were exact. | Files are sorted newest first, then limited. If any limit is reached the window says so ("some files were left out"). |
| F30 | Low | **The 13th model name renamed a slot to "other"**, relabelling earlier replies, and names were never forgotten. | Up to 200 names are kept and unused ones are dropped; the window shows the 8 largest by name and the rest together as "other", without losing a reply (tested with 600 names). |
| F31 | Low | **"Today" and "last 7 days" could be an hour off** on days the clock changes for summer time. | Local midnight is now asked of Windows for each day. |
| F32 | Low (inferred by the reviewer, confirmed by test) | **The window kept reading while minimised.** Measured: hundreds of file operations every few seconds while minimised. Also: what was read (including the paths of the log files) stayed in memory after the window closed, and a failure mid-refresh would have shown "not found" until restart. | The window has no minimise button, and the shell itself refuses to read while the window is minimised or hidden, whatever the page asks: measured 0 file operations while minimised, reading again when shown, and 0 after closing. Closing clears everything read from memory. A failed refresh starts the count again. The command also checks that its caller is the usage window, in addition to the permission file. |
| F33 | Medium | **The glance bubble could get stuck on screen.** Showing it runs on a separate thread (the first time it also creates the window), while hiding acted at once; a hide that arrived in between was lost. The bubble would then stay on top of the desktop, even after "Hide Baymax", and its page kept asking for numbers every second, so Claude Code's logs went on being read and were never cleared from memory. | A "wanted" flag is cleared by every hide and checked by the showing thread before and after it shows the window, which hides it again if needed. As a backstop, the cursor loop hides the bubble whenever it is up but not meant to be, including when Baymax is hidden. |
| F34 | Low | **Turned-off screen time kept old history on disk.** Old days were dropped in memory when the app started, but the file was only rewritten while recording, and the "Delete history" button disappeared once the last 7 days were empty. App names could stay on disk indefinitely, against the "7 days" promise. | The file is rewritten at start-up whenever old days were dropped, and old days are dropped again at each midnight, recording or not. "Delete history" shows whenever anything is stored. |
| F35 | Low | **A slow program lookup could freeze the pet's menu.** The 5-second count held its lock while asking Windows for the program's description (which reads the program file) and while saving; "Turn off", "Delete history" and Exit waited for that lock on the main thread. A program on a dropped network drive could stall them. | The lookup now runs without the lock, and the two commands run off the main thread. Time measured just before "Delete history" is not added back afterwards. |
| F36 | Low | **A wrong clock could wipe the week.** Adding time dropped every day more than 6 days before the clock's date; a clock that said 2099 for a moment at start-up would have deleted all history within a minute. | Days are dropped only when the date moves on by exactly one day (midnight), or at start-up when the clock is plausible (not before the newest saved day, not more than a year after it). Tested with jumps to 2099 and back to 2025. |
| F37 | Low | **Unaligned read in the description lookup.** The text a program's version information points to was read as an array of 16-bit characters with only its bounds checked; a damaged resource could point at an odd address. | Each character is now read unaligned, after the same bounds check. |
| F38 | Low | **The bubble's page could run two refresh loops** (a "shown" notice arriving while a request was on its way), reading the logs twice as often while shown. | Only one request is ever in flight; a notice that arrives meanwhile triggers one more request afterwards. |
| F39 | Info | The power-change callback did not check the kind of event before reading its data; Windows sends only one kind there, but it is now checked. A comment wrongly said programs running as administrator cannot be asked for their name (only protected system programs refuse). Names in scripts that use combining marks (for example Thai or Devanagari) lose those marks when cleaned: cosmetic. A program with no description is recorded under its file name, which for a home-built program may be a private project name. | Check added, comment corrected; the rest noted here and in section 2.4. |
| F40 | Low (found in testing) | **The hidden bubble page asked for its numbers every second**, costing a little file activity while nothing was shown (measured: about 2 operations a second, against 0 for the installed copy). Separately, the screen-time file was saved every 30 seconds and the program in front was looked up afresh every 5 seconds. | The page now asks only after the shell says it is shown, and stops as soon as the answer is "hidden". The file is saved once a minute and on Exit, and while the same window stays in front its program is not looked up again. Measured afterwards: no reads while idle, one small write a minute; with screen time off, nothing. |
| F25 | Low (found while testing this change) | **Menus could pile up.** With the new "click opens the menu", clicking Baymax while his menu was open asked for another menu each time; they opened one after another as each was closed. Also, a menu opened while another app was in use could not be closed with Escape. | Only one menu can be open or pending. A click that closes the menu makes him hop but does not open it again. If the user clicks another app before the menu appears, it is not opened. The pet's window takes focus before the menu is shown, as Windows requires for a menu to close properly. |

### 4.2 Checked and found clean

- **The API key (independent review).** Never returned to a page; stored only in Credential Manager; not logged; sent in a header, never in an address; only to the one fixed host; not forwarded on redirects; key text is checked on save and on load so it cannot split a request header.
- **What the AI can cause (independent review).** Only the four actions, each with a strictly typed argument; unknown names refused; at most 4 requests and 4 actions per reply; one message at a time; message length, history length and reply size all bounded.
- **Permissions (independent review).** The pet window has no assistant commands; the chat window has only those; all nine app commands are permission-gated; the page guard and the content policy both apply to the chat window; new windows are denied.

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
| 21 Dec 2026 | Independent review of the assistant code | Nothing serious. No path for the key to reach a page, file, log, address or other host; no way for the AI or the page to cause anything beyond the four actions. Nine smaller findings fixed (F14 to F22), two noted as open (O11, O12) |
| 21 Dec 2026 | Rust unit tests after the review fixes | 49 passed. New: look-alike app addresses refused; huge token counts do not overflow; a key quoted in an error is removed; a block reason is cut to one line; clearing the chat abandons an answer in flight |
| 21 Dec 2026 | Fixes re-tested against the stand-in service | Passed: after a chat page reload the next request carried 1 turn (F14); key removed mid-answer, exchange not remembered (F15); a test hook called without the required header was refused with 403 (F18) |
| 21 Dec 2026 | One real request to Google with a made-up key, **release-mode code** (HTTPS only, proxy variables ignored, no test switch) | Passed: Google answered "key not valid" |
| 21 Dec 2026 | Final release program and installer: identifier scan, test-switch scan, production page scan (all as above) | 0 occurrences each |
| 21 Dec 2026 | Final **release** program: chat window opens with the corrected notice, wave from the menu, Exit; no key saved | Passed. No network connection and no listening port; no Credential Manager entry left by testing |
| 21 Dec 2026 | Installer built with `npm run installer` | 5.46 MB, SHA-256 `8344fa1bc50dc49565338fc8046e3a4052090f40b93136c4a5c4c57d084271cf` |

| 21 Dec 2026 | Owner's first use with a real key (installed build of 15:22) | **Failed:** "what is oop" got no answer within 90 seconds. The token counts file showed 0 requests, so no reply of any kind arrived |
| 21 Dec 2026 | Why: Windows proxy settings and proxy variables; a request to Google's address with a made-up key; a deliberately slow HTTPS answer (9.5 s) through the app's own connection code (temporary test, removed) | No proxy. Google answered the made-up key in 0.5 s. The slow answer was received correctly. So the PC, the network and the connection code are sound; the wait was on Google's side (F23) |
| 21 Dec 2026 | Google's documentation for the model's thinking setting, read on this date | `gemini-3.8-flash` thinks at a medium level by default; the lowest level it accepts is "low"; thinking cannot be switched off for it |
| 21 Dec 2026 | Rust unit tests after these changes | 52 passed. New: the request carries the low thinking level and can be rebuilt without it; a refusal of that setting is told apart from other errors; the two kinds of timeout read differently; one message at a time unless the first is stopped, and a stopped answer finishing late does not disturb the next one |
| 21 Dec 2026 | Chat page in the browser preview: slow answer, Stop, new message straight after, late answer, 90-second message | Passed: seconds counted, Stop shown; after Stop a note appears and the late answer is not shown; the timeout message offers Settings. No console errors |
| 21 Dec 2026 | Development build against the stand-in service | Passed: every request carried thinking level "LOW"; a model that refused it got exactly one retry without it and later messages to that model skipped it; Stop pressed 1.5 s into a 5 s answer let the next message go out at once, and the stopped exchange was not in the history sent afterwards |
| 21 Dec 2026 | Click behaviour in the real window (development and release programs), by posted mouse messages | Passed: menu closed 0.25 s after a click, open about 1 s after; clicking Baymax twice more while it was open left one menu, and none reappeared after closing; a double-click toggled the armour and opened no menu; right-click still opens it |
| 21 Dec 2026 | Second launch while one copy runs (development and release programs), with the first copy hidden | Passed: the second copy exited by itself and the first became visible |
| 21 Dec 2026 | Permissions: the new "stop" command | Granted to the chat window only (`capabilities/chat.json`); takes no input and can only abandon the answer in progress |
| 21 Dec 2026 | Release program and installer: identifier scan, test-switch scan, production page scan (all as above) | 0 occurrences each. No network connection from the release program with the chat unused |
| 21 Dec 2026 | Installer built with `npm run installer` | 5.46 MB, SHA-256 `2f1afad32b2005ebf453edfe97c1f3c8de162a7f00825d53a43d180e0584e56b` |
| 21–22 Dec 2026 | **AI usage window.** Claude Code's log format, studied on the owner's PC (field names only; no conversation text was read out) | Each reply is one line with a time, an id, a model name and four token counts. The same reply often appears on several lines and in more than one file; some later copies are all zeros. This is why replies are counted once by id, keeping the largest numbers |
| 22 Dec 2026 | Rust unit tests after the review fixes (F26–F32) | 76 passed. New for the usage reader: times and dates, odd and hostile lines (wrong types, too-big numbers, repeated keys, 50,000-deep nesting), model-name cleaning, each reply counted once, hour/day/week split, overflow, 600 model names, unused names forgotten, new lines only, an enormous line passed over, an enormous unfinished line read once and resumed, deadlines (also mid-line), Claude Code's folder layout only, a changed clock, a missing folder, 40 files all reached, junctions as a project, as `subagents`, as `.claude` and as `projects` all refused. A link to a file could not be created on this PC (needs Developer Mode), so that test only checked that a folder is refused |
| 22 Dec 2026 | The reader against this PC's real logs (release build), compared with an independent count written separately in Python | **Exact match** for today and the last 7 days on all six numbers (replies and four token counts and total) and per model. First full read 0.5 s over 36 files; longest single refresh 351 ms; a later refresh 0.2 ms |
| 21 Dec 2026 | Permissions, probed in the running development build (temporary probe, removed) | The pet page and the chat page were refused `ai_usage`; the usage page was allowed `ai_usage` only and refused the assistant commands, the pet's commands, closing windows and listening to events |
| 22 Dec 2026 | Usage window in the real development build, by posted window messages | Opens from the menu beside Baymax; shows live numbers; no minimise or maximise button; file operations: hundreds per few seconds while shown, **0 while minimised**, reading again when shown, **0 after closing**; Baymax keeps running after it is closed; reopening reads the logs again from the start; no connection to any other machine |
| 22 Dec 2026 | Usage page in the browser preview: normal, not found, still reading, nothing this week, partial, error | All render; only the intended preview error in the console |
| 22 Dec 2026 | `npm audit`, `cargo audit` (402 crates) | 0 vulnerabilities. No new dependencies; one more Windows feature of an existing library (time zones) |
| 22 Dec 2026 | Release program, installer and production pages: identifier scan, test-switch scan, development-code scan | 0 occurrences each. The usage page's code names one command, `ai_usage`; the pet page does not name it |
| 22 Dec 2026 | Installer built with `npm run installer` | 5.49 MB, SHA-256 `488f88ee46795a4a086d1153d4e0b09d07f1f513229ec23990c279bf49b83ecb` |
| 22 Dec 2026 | **Screen time and the glance bubble.** Rust unit tests after the review fixes (F33–F40) | 98 passed. New: exact dates, name cleaning (including HTML-like and empty names, and ".exe" descriptions), time per day and app, a week kept, 60 apps then "Other apps" without losing time, caps, a saved file read back, an edited file cleaned, too many apps in a file, a clock jumping to 2099 and back, a file read with a wrong clock, days dropped at midnight with nothing recorded, this PC answering; the hover rules: 3 seconds to appear, a short rest shows nothing, slipping off for a moment does not hide it, a press puts it away until the cursor leaves, a drag keeps it away, a move without a press restarts the 3 seconds, hiding the pet hides it; screen time off unless the settings file says exactly `true` |
| 22 Dec 2026 | New clicks in the real development build, by posted mouse messages | One click: a hop and **no menu**. Right-click: the menu, with "Screen time & AI usage…". Double-click: armour off, and on again (a double-click during the take-off animation is ignored, as before) |
| 22 Dec 2026 | Screen time in the real development build: turned on by a posted click in the usage window | The setting was saved; time was counted and written to `screen_time.json` (a date, seconds and app names only); the window showed today's total, the apps and the week; "Turn off" saved the setting and stopped the count |
| 22 Dec 2026 | Glance bubble in the real development build. The cursor was never moved: when the user had not touched mouse or keyboard for 10 seconds, the test moved the development pet under the resting cursor for 6 seconds, then back | Appeared 3–3.5 s after the cursor came to rest; showed real numbers; **the window in front did not change** (no focus taken); clicks pass through it (transparent to the mouse), it cannot be activated, and it is topmost; hidden again once Baymax was no longer under the cursor. Run again after the review fixes, with screen time off: same, showing "Screen time is off" |
| 22 Dec 2026 | Idle cost, development build | Screen time on: about 0.4 s of processor time a minute; after F40, no file reads while idle and one small write a minute. Screen time off and windows closed: **0 file operations** in 30 s |
| 22 Dec 2026 | Screen time and bubble pages in the browser preview: off, on, deleting (two clicks), empty; bubble with screen time on, off, logs still being read, light and dark | All render; no console errors |
| 22 Dec 2026 | `npm audit`, `cargo audit` (402 crates) | 0 vulnerabilities. No new dependencies; three more Windows features of an existing library (file version information, power notifications, desktops) |
| 22 Dec 2026 | Release program, installer and production pages: identifier scan, development-code scan | 0 personal identifiers. The only development string is the dev-server address `localhost:1420`, which Tauri copies from `tauri.conf.json` into every build; the release navigation guard refuses it (unit-tested). The bubble's page names one command (`glance_data`); the usage page names `ai_usage`, `screen_time_set_enabled` and `screen_time_clear`; the pet page names `show_pet_menu` and `dismiss_glance` |
| 22 Dec 2026 | Installer built with `npm run installer` | 5.51 MB, SHA-256 `e3c4cf0792e26f152fa1161d1e9d2ab74479ae865faccb245532a669a4616b5f` (superseded by the next row) |
| 22 Dec 2026 | New app icon (Baymax's armoured head, cropped from a still of the film), also set as the installer's own icon, which until now was the installer tool's default | Checked byte for byte: the program and the installer contain all six sizes of the new icon and none of the old. (Changing only the icon files did not rebuild the program's icon; the settings change did. After changing icons, check this or rebuild from clean.) Identifier and development-code scan: 0 hits. Installer 5.69 MB, SHA-256 `abff9932f775900133a97a39ad64cd19a1a033070ff3caadac584e28f440509e` |

### Not tested by hand

These were fixed in code and reviewed, but nobody has tried them on a real machine yet:

- **A successful reply from the real Gemini service** (open item O8). The only real key ever used is the owner's own, typed by the owner; their first try timed out. Whether the low thinking level makes the real service answer quickly has not been seen yet.
- The new click behaviour and the Stop button with a real mouse. They were driven by posted mouse messages and development-only test hooks.
- Sending a chat message in the **release** program. It was tested in the development build; the release program was checked up to the key screen, and its connection code was tested separately (see the record).
- Typing and clicking in the chat window with a real keyboard and mouse. The real window was driven by development-only test hooks; buttons were clicked in the browser preview.
- The chat window on a display with scaling other than 100%, and next to a pet on a second monitor.
- Dropping a file or link onto the pet (F1). The guard is unit-tested; the drop itself is not.
- Ctrl+R and Ctrl+P on the pet (F8).
- The start-up failure message box (F9).
- Sounds (F10): no errors, but not listened to.
- Screen time and the glance bubble in the **release** program (development build only, for the same reason as the next item), and over a whole day: midnight, sleep and wake, locking, the display turning off. These are covered by unit tests and by reading Windows' documentation, not watched happening.
- Resting a **real** mouse on Baymax. The bubble was tested by moving the development pet under a resting cursor.
- The F33 fix (a hide arriving while the bubble is being created). The race is too short to cause on purpose; the fix was checked by reading and by the backstop.
- The AI usage window in the **release** program. It was tested in the development build only, because a second copy of Baymax hands over to the installed one the owner keeps running.
- The usage numbers on a PC without Claude Code ("not found" was checked in the preview and by a unit test), and with a folder large enough to reach a limit (the "partial" note was checked in the preview only).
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
| O8 | Medium (untested) | **No successful reply from the real Gemini service has been seen yet.** Everything was tested against a stand-in that follows Google's published format, plus real requests with a made-up key. The owner's one real attempt got no answer in 90 seconds (F23). The fix follows Google's documentation but is unproven against the real service, and a real reply could differ in ways the stand-in does not show. | The owner installs the new build and tries again with their own key: a normal reply, each of the four actions, the token meter against the numbers in Google AI Studio. If it is still slow, try a "lite" model in Settings and note the seconds shown. Showing the answer as it is written (streaming) is a possible later improvement. |
| O14 | Info | **The log folder is checked once per search, not held open.** A program running as the same user could swap `.claude\projects` for a link between the check and a folder listing, or place a hard link to another file in the folder. At worst the window would show token counts taken from that other file; nothing is shown except numbers and nothing leaves the PC. Such a program can already read those files itself. | None. |
| O15 | Info | **Screen time shows which program, not what was done in it.** A browser counts as one app however many sites were visited, and Microsoft Store apps running in Windows' shared host are all "Windows app". Telling them apart would mean reading window titles, which this feature promises not to do. | None, by design. |
| O16 | Info | **The hidden bubble keeps a small web view in memory** for the rest of the session once it has been shown. It does no work while hidden. | Could be closed after a few minutes unused, in the optimisation phase. |
| O13 | Info | **The "already running" mark can be set by any program running as the same user**, which would stop Baymax from starting. It cannot be used to read or change anything. A program in that position could already close Baymax directly. | None. |
| O9 | Low | **The uninstaller leaves the saved API key** in Windows Credential Manager. | Use "Remove key" first. Consider removing it from the uninstaller in a later version. |
| O10 | Info | **Google's free-plan limits are not known to the app.** It reports a limit only when Google refuses a request. | Acceptable; the token meter shows local counts. |
| O11 | Low | **The chat can say Baymax did something he skipped.** The shell reports an action as done once it has asked the pet, but the pet ignores some requests (for example "sleep" while the armour is still assembling). Also, if Google returns an error after an action already ran, the chat shows only the error. Nothing unsafe; the label can be wrong. | Have the pet confirm each action before it is reported. |
| O12 | Info | **Asking the AI for any action shows Baymax again if he was hidden**, and "set size" changes the saved size. Both are intended, and are the only effects outside the four movements. | None. |
| O6 | Info | **Idle cost while hidden is unmeasured.** The cursor check slows to about twice a second, but whether the 3D view stops drawing is not verified. | Measure in the optimisation phase. |
| O7 | Info | **A display-scaling change while the pet is visible** does not trigger the on-screen check. Showing it from the tray does. | Minor; fix in the optimisation phase. |

---

## 7. Things outside the app's control

- **WebView2.** The pet's page runs in Microsoft's WebView2 runtime, the same engine as the Edge browser. It is updated by Windows, not by this app. Like Edge, the runtime may contact Microsoft on its own schedule. The app keeps a small cache folder for it at `%LOCALAPPDATA%\com.baymax.desktoppet\`; the app itself writes nothing there.
- **Installing.** If a PC does not have WebView2 (rare on Windows 10 and 11), the installer downloads it from Microsoft. This is the only time anything is downloaded.
- **Smart App Control and antivirus.** An unsigned program that watches the cursor position and sits on top of other windows can be flagged by security software. That is expected for an unsigned pet app and is another reason to sign a public release.
- **Claude Code's log files.** They are written by another program, in a format its maker can change at any time without notice. If it changes, the usage window may show nothing or wrong numbers until the app is updated; it cannot cause harm, because unexpected lines are skipped. The files themselves hold the user's conversations in plain text and are readable by every program the user runs. That is how Claude Code stores them; this app neither causes nor can prevent it.
- **Google.** Once the user switches the assistant on, what they type in the chat is handled by Google under Google's terms (section 2.2). The app cannot control what Google does with it, how long it is kept, or what limits apply. The API key belongs to the user's Google account: anyone who gets the key can use that account's quota, so it should be treated like a password. If a key is ever exposed, delete it in Google AI Studio and create a new one.
- **Other programs on the same Windows account.** Windows Credential Manager protects the key from other users of the PC and keeps it out of plain files, but a program already running as the same user can ask Windows for it. That is true of every app that stores a credential this way. It is far better than a file, and not a defence against malware already on the PC.
- **Where the file comes from.** The app can only be as trustworthy as the copy people receive. See O1.
- **The character.** Baymax is a Disney character, and the app icon is cropped from a still of the Disney film. This is a legal matter, not a security one, but it limits where the app can be published: fine to try out with friends, but replace the icon with original artwork (and expect questions about the character) before any public release.

---

## 8. Rules for future features

The app is safe today mainly because it can do so little. Each new feature below changes that, so decide these before building.

### Screen time (built; these rules stay in force)

- Off until the user turns it on; turning it off stops collection at once.
- Never read window titles, window contents, web addresses, command lines or keystrokes. Program name and seconds only.
- Never give screen-time data to the assistant, and never let the assistant turn it on.
- Kept on this PC only, at most 7 days, deletable from the window.
- Adding anything finer (per website, per document) needs a new review; it would mean reading titles, which this feature promised not to do.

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

### Usage monitor (built; these rules stay in force)

- The folder that is read is fixed in the code. Never let a page, a setting or the AI name a path.
- Links and junctions are never followed.
- Keep numbers only. No conversation text, path, project name or id may be stored, shown, logged or returned to a page.
- **Never give these numbers, or anything else read from those files, to the assistant.** What goes to Google stays exactly as section 2.2 says.
- Read-only, and only while the usage window is open.
- Adding another tool's logs (for example another AI coding tool) means another fixed folder and another review of what those files contain.
- Reading usage from a website by signing in as the user (ChatGPT, Gemini, Claude) must never be added: it would mean handling the user's logins and breaking those sites' terms.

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
4. Open `src-tauri/capabilities/default.json`, `chat.json` and `usage.json` — only single permissions, nothing ending in `:default`, nothing new that this document does not explain, no assistant command granted to the pet's or the usage window, and the usage command granted to the usage window only.
5. Open `src-tauri/tauri.conf.json` — the content policy (`csp`) is still set and has not been loosened.
6. Install on a PC that is **not** the development PC. Check: the pet appears, clicks outside it reach other apps, right-clicking Baymax and right-clicking his tray icon both open the menu, every menu item works, "Exit Application" really closes it (no `baymax-desktop-pet.exe` left in Task Manager).
7. Drop a file and a browser link onto the pet. Nothing should happen.
7a. Open the chat with no key saved: only the explanation and the key field appear. With a key: send a message, ask for a wave, check the token meter moves, press "Remove key" and confirm the entry is gone from Windows Credential Manager.
7b. Search the project for your own API key before publishing the source. It must not be in any file.
7c. Open "AI usage…": numbers appear (or "not found" on a PC without Claude Code), they change while Claude Code is in use, and closing the window leaves Baymax running.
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
| The source code, if you publish it | Every saved change ("commit") records a name and email. | The project is a git repository, and its first commit already records the name set in git on the builder's PC. Before publishing the source, set a neutral name and GitHub's private "noreply" email, and publish a fresh history rather than this one. |
| A code-signing certificate | The legal name of the certificate owner is shown to every user. This is the point of signing. | Signing and anonymity pull in opposite directions: choose trust (signed, your name or company visible) or anonymity (unsigned, Windows warning). |
| A website domain | Domain registration records. | Use the registrar's privacy option, or use a hosted page instead of your own domain. |

### Recommended way to publish

1. Build with `npm run installer` and keep the SHA-256 fingerprint it prints.
2. Put the installer on a **GitHub Releases** page, from an account with a neutral public name. This gives one stable download link, a visible history, and GitHub shows the file's fingerprint.
3. Write the fingerprint on the download page so people can check their copy.
4. Say plainly on the page what the app does and does not do (section 2 of this document), and that Windows will show a warning because the file is unsigned.
5. Only ever link to that one page. Do not send the file around through chats or other sites, where it could be swapped for an altered copy.

For a wider public release, add a code-signing certificate so the Windows warning goes away. It is the only thing that removes it.
