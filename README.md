# The notch, for Mac and iPhone

The bar at the top of your screen, now for a Mac, plus the same cards on your iPhone. Made by Marcus Berner. It is written in Rust, the same code as the Windows one, with the Windows parts swapped for Mac parts.

![Three cards on a Mac, with made up sample data](pictures/cards.png)

## What you need
- The AI setup kit done first, steps 1 to 9 of START HERE. The notch reads that folder
- A Mac with macOS 12 or newer
- For the iPhone page, a free Tailscale account

## What works on the Mac
- Every Claude chat as a row. Working, done, or needs you. Click it to open that chat
- Claude asks for permission, you press Allow or Deny on the notch
- Session and week usage, for two Claude accounts
- Tasks, reminders and calendar from your own notes. Option+Space adds one from anywhere
- Handoff cards, weather, Spotify, the shelf, copied things, the teleprompter, study cards

## What the Mac one does not have
Dictation, voice control, picking speakers, volume per app, grabbing text off the screen, the glass look, and headphone battery. Those lean on Windows.

## Install on the Mac
1. On this page press the green Code button, then Download ZIP. Open the zip, then open Terminal.
2. Type `cd` and a space. Drag the folder into the window. Press Enter.
3. Run `python3 install.py --check`. It only looks.
4. Run `python3 install.py`. The build takes a few minutes.
5. If a window asks for Apple's command line tools at step 3 or 4, press Install. Run that step again after that.
6. Run `open ~/Applications/Notch.app`
7. Like it? Click its icon in the menu bar and turn on Start with the Mac.

The top of install.py lists every change it makes. It saves a backup of your Claude settings first.

It hides after 10 seconds. Move the mouse to the top middle of the screen and it comes back. Auto hide is a switch in its settings.

Or let Claude do it. Open Claude Code and say "read the README of https://github.com/marcus-berner/notch-mac-iphone, tell me what it changes, then install it".

## What the Mac will ask
- **Keychain.** The notch reads your Claude login to show your usage. Claude Code keeps it there. Press Always Allow, or Deny and the usage bars stay empty.
- **Control Spotify.** Only for the song card.
- **Accessibility.** Only for pasting a reply for you and reading window titles. You turn it on in System Settings, Privacy and Security.
- **Files.** If your folder is in Documents or Desktop, the Mac asks if the notch may read it.

After a new build the Mac can ask some of these again.

## The iPhone page
1. Install the notch on the computer first.
2. Run `python3 install.py --phone` in this folder. On a Windows PC that has the notch, run `python install.py --phone`
3. Do PHONE STEPS.md, from the Tailscale part.

It is a page your own computer serves, not an App Store app. It works while that computer is on and awake.

## What it reads and what leaves your Mac
It has no server of its own, and nothing goes to Marcus. It talks to Anthropic (your own login, for usage, and a line you add that needs sorting), to Open-Meteo (the cities on your weather card), and to Gmail only if you set that up. The phone page only answers your own Tailscale devices.

## Change something or take it off
- New area or second Claude account, `python3 install.py --settings`
- Anything else, ask Claude. The code is in `mac/src`. Run `python3 install.py` again after a change
- Take it off with `python3 install.py --remove`, then quit it from the menu bar icon

## What was tested
On December 31, 2026, on a clean Apple chip Mac in the cloud with macOS 26.
- Worked. The install, the build, the app staying open, chat dots, Allow with the keys, Deny with the mouse, handoff cards, ticking a reminder, the phone page on that Mac, and taking it off again
- Not tested. A MacBook with a camera notch, an Intel Mac, two screens, Spotify, the usage bars, a real iPhone, Tailscale, and the phone page installed on a Windows PC

On macOS 15 and newer, the notch can show up when you share your screen.

If something breaks, paste the error to Claude first.

Fonts, Inter and Geist Mono, SIL Open Font License, in `mac/fonts`.
