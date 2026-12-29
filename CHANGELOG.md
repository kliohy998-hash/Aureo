# Changelog

All changes that people notice are written here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [1.5.0] - 2026-12-28

### Added

- **Updates inside the app.** A card says what is new. One tap loads the new version with its progress, checks the file and opens
  Android's installer. A download that broke off goes on where it stopped.
- **Premium results from a few words.** Swift turns a short wish into a full brief first: pages, real content, a look of its own, light
  and dark, every screen size, motion, and something in it that works. It holds for HTML, React, Vue, .NET, PHP, Flutter and Android.
- **"Build it with Swift"** over the message box, when you ask for a whole app or site in a chat.
- Free photos for websites without any key, from Openverse and Wikimedia Commons, with the names of their makers.

### Changed

- Work with a framework is now started, looked at on phone and desktop, and improved before it counts as finished. Until now only
  plain HTML pages were.
- The check of finished pages looks at both themes, the switch between them, motion and sizes of type, up to 6 times.

### Fixed

- The button "Allow all, one by one" lay over the text beneath it in Settings, Permissions.
- Photos of Vite, SvelteKit, .NET, Laravel and Django projects are saved where the framework serves them.
- "Projects", opened by Flora or a notification, showed the project that was open instead of the list.
- The check of pages took modern CSS colours, shortened texts, swipe rows and fixed bars for faults.
- The sign before a command stood on a line of its own.
- On narrow phones the actions under a reply took two rows, and menus over a chat were hard to read where a phone draws no blur.

## [1.4.1] - 2026-12-28

### Fixed

- "Use folder" opens in `Documents/YuriAI-Projects`, which is made when it is missing. Until now a person without that folder found
  only the one of the earlier name, `NyxAI-Projects`.

### Added

- Projects that are still in `Documents/NyxAI-Projects` can be moved over with one tap. Nothing is written over, projects at work
  stay until they are done, and the old folder goes once it is empty.

## [1.4.0] - 2026-12-27

### Added

- **One place for every question.** When Aureo, Swift or Flora needs your yes, a card comes in at the lower right, whatever page is
  open. Several wait one behind the other, and a card can be put away to decide later.
- **Allow or Cancel from the notification.** While the app is not on the screen, the same question comes as a notification with its
  buttons. An answer in one place takes the question away in the other. On a locked phone, only Cancel works without unlocking.
- **All permissions on the first start,** the accessibility service included. "Allow all, one by one" opens each one after the other,
  also in Settings > Permissions.

### Changed

- The cards for a yes inside the pages of the chat, Swift and Flora are gone. The one in the corner takes their place.
- Flora never presses Allow on a question of the app itself, in the app or on its notification.

## [1.3.0] - 2026-12-26

### Added

- **Flora talks with you in both directions.** One open line for the whole conversation replaces the short rounds of listening. A small
  model on the phone tells when somebody speaks, her own voice is taken out, and you can talk over her at any time.
- Correct Flora in the middle of a task. She does nothing more while you speak, and then goes on with what you said.
- Longer tasks: up to 60 rounds, with a plan of the parts.

### Fixed

- After "Hey Flora" only the first request was heard. The conversation now goes on without the name.
- With "Keep listening", words between two rounds were lost, and a question about a song or video ended the conversation.
- Flora no longer begins to talk while you are in the middle of a sentence.

## [1.2.2] - 2026-12-26

### Fixed

- "Hey Flora" lost what was said right after it, so "Hey Flora, open YouTube" did nothing. The words are now held until Flora
  listens, and after the name alone she goes on listening.
- Swift asks for access to your files when it is opened. It believed to have it already, so Android refused each file it wrote.
- A project whose name holds a character such as "?" gets a folder that Android accepts.
- When Android refuses a file, Swift says what to allow instead of trying other ways.
- When Flora is called but her accessibility service is off, a notification says so.

### Added

- "Turn off" on the notification that shows while the phone listens for "Hey Flora".

## [1.2.1] - 2026-12-26

### Fixed

- Google Play Protect blocked the installation, because Aureo 1.2.0 asked for access to notifications. This permission is gone, and
  the build stops if it ever comes back. Flora reads notifications by opening the notification panel, as before 1.2.0.

### Removed

- Answering a message straight from its notification. Flora answers in the app of the message instead.

## [1.2.0] - 2026-12-26

### Added

- **Chat:** attach PDF, Word, Excel, PowerPoint, OpenDocument, EPUB and more, up to 10 files; folders; answers of several models side
  by side; pictures made by your own providers; print or save as PDF.
- **Swift:** installs the Android app it built and looks at it; checks the whole project with its compilers after changes; your own
  automatic steps; a memory for each project; find and replace in all files; coloured code in the editor.
- **Flora:** reads and answers notifications; routines that start with charging, battery, headphones, Wi-Fi or a place; "Hey Flora",
  off by default; "Show Flora how" makes a routine from what you do once.
- **Source control:** failed GitHub Actions explained and fixed by Swift, issues handed to Swift, pull requests reviewed and merged,
  APK builds on GitHub with one tap, and GitLab for clone, pull, push and merge requests.
- **Learning and documents:** quiz questions come back after some days; words of made files can be changed by hand; own templates.
- **Memory:** "My files", in which chats look things up. Only facts that fit a request go to the model.
- **Terminal and Market:** sizes of all tools and a warning when space is short, "Update all", a copy of the Linux system, and browser
  sign-in for connections.
- **App:** automatic backups with a password, "Free up space", a notice about new versions, a crash log, Stop and Reply in
  notifications, widgets for Flora and routines, and a layout for tablets.

### Changed

- Commands in chats ask first by default. It can be changed under Behaviour.
- Aureo is left out of Google's automatic phone backup, because it could not be restored without its keys.
- Pages over a page stay readable on phones that cannot blur the background.

### Fixed

- The app closed on Android 7 when it wanted to show a notification.
- A message from work in the background could end the app.
- Commands that would delete a person's own files are recognised in more forms.
- Copies of finished builds stayed on the phone for good.

## [1.1.0] - 2026-12-26

### Added

- Swift builds with the technology you ask for: Android apps in Kotlin up to the finished APK, React with Vite, Next.js, Vue,
  Svelte, Angular, .NET 10, Flutter, React Native, desktop programs and more. Eight new skills and four new starters.
- Android apps, Flutter and REA in the Market. .NET is version 10 and Kotlin 2.2 now.
- REA (Reverse Engineer Anything): Swift can look inside apps, packages and web bundles you may examine, explain how a feature
  works and build a version of its own.
- Skills and rules that projects bring for Claude Code, Codex, Cursor, Gemini and Copilot are used.
- An APK Swift made opens from its card. Android asks before it installs.
- A button over the message box stops all commands that run in the background.

### Changed

- Swift no longer answers a request for an app with a web page.
- Compiled code is built or tested before Swift says that it is done.

### Fixed

- npm, Vite, Gradle, .NET and others failed for projects in the phone's shared storage, because links and programs do not work
  there. They run in a copy inside of Linux now.
- Pages of React, Angular, Flutter and similar projects were opened without their server, and faults were reported that were none.
- Stop reached only one of several helpers at work, and left builds in the background running.
- Work that Flora had stopped went on in the background, and commands that outlived the work could not be stopped.
- Commands left running by another conversation of a project were not shown.

## [1.0.0] - 2026-12-26

The first public release.

### Added

- **Aureo**, a chat for any OpenAI-compatible or Anthropic provider with your own key. There are 29 presets, and when one
  model fails the next one goes on. It searches the web, remembers facts, draws diagrams and charts, makes PDF, Word,
  Excel and PowerPoint files, and builds roadmaps with quizzes.
- **Swift**, a coding agent that works on real projects on the phone, with explorer, preview, source control, GitHub,
  46 skills and a design kit for websites.
- **Flora**, which operates the phone by voice or text in English and Hindi, with routines and clear limits.
- A terminal with Ubuntu, without root, and a market of languages and tools.
- The app's own voice in English and Hindi, which runs on the phone.
- Memory, backups, usage figures, light and dark themes, a widget and shortcuts.

[Unreleased]: https://github.com/mukeshjena/Aureo/compare/v1.5.0...HEAD
[1.5.0]: https://github.com/mukeshjena/Aureo/compare/v1.4.1...v1.5.0
[1.4.1]: https://github.com/mukeshjena/Aureo/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/mukeshjena/Aureo/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/mukeshjena/Aureo/compare/v1.2.2...v1.3.0
[1.2.2]: https://github.com/mukeshjena/Aureo/compare/v1.2.1...v1.2.2
[1.2.1]: https://github.com/mukeshjena/Aureo/compare/v1.2.0...v1.2.1
[1.2.0]: https://github.com/mukeshjena/Aureo/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/mukeshjena/Aureo/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/mukeshjena/Aureo/releases/tag/v1.0.0
