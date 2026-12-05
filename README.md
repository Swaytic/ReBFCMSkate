https://github.com/user-attachments/assets/a9aeee79-64c5-4f1f-aedd-13e8b8d49a79

Want to see the showcase in 1080p 60fps? Click the YouTube link: https://www.youtube.com/watch?v=t-totiZsJFE

# ReBFCM Skate

A rewrite of Shopify's BFCM 2026 Skate game. Same streets, same tricks, now with a crew of AI skaters cruising around and online rooms so you can shred with your friends.

## What it is

ReBFCM Skate turns the BFCM 2026 Skate game into one exe you just double-click. No browser, no install: the game and a tiny built-in Firefox live inside the exe. Skate solo with the AI crew, or jump into a room online.

## Frozen in time

The live BFCM data was frozen on December 2, 2026 to preserve it. The stats show the BFCM 2026 peak minute (Friday November 27, 17:01 UTC). The game doesn't track any data anymore.

## Features

- 🛹 15 AI skaters skate around the Beach map and the Atlantis park, riding lines recorded from real players
- 🐠 In the Atlantis park they ride lines from real park sessions and throw the game's own flips and grabs
- 👀 They hang out in groups, and sometimes one tags along and copies your tricks
- 🌐 Online rooms: public or private, invite codes, a server browser, and nobody has to host
- 💾 Your progress saves to `bfcm-skate-data/save.json` next to the exe
- 🖥️ One exe, nothing to install. F11 or Alt+Enter for fullscreen

## How to build

1. Install Rust from [rustup.rs](https://rustup.rs) (just take the default options).
2. Download this repo (**Code → Download ZIP**) and unzip it.
3. Double-click **Build.bat**.
4. Grab a snack. The first build takes a few minutes. When it's done, **ReBFCM Skate.exe** is sitting right next to Build.bat.

If Windows says "Windows protected your PC", click **More info** → **Run anyway**.

## Online play

Open the **Skate with people online** panel in the game:

- **Create multiplayer room**: pick Public (shows up in the server browser) or Private (invite code only), then hit **Copy invite code** and send it to your friends.
- **Paste invite code**: copy a friend's code and press this to join their room.
- **Server browser**: see the public rooms and press **Join**.
- **Leave room**: back to single player. The room keeps going for everyone else.

Rooms run on the ReBFCM server, so nobody has to host and nothing extra gets downloaded. The AI skaters take a break while you're in a room.

## Controls

### Keyboard

| Key | What it does |
| --- | --- |
| W A S D / arrow keys | Ride and steer |
| Space | Jump (hold longer to pop higher) |
| Double-tap and hold S | Manual |
| Double-tap and hold W | Nose manual |
| E / Enter / click | Talk/Shop |
| T | Text Chat |
| F11 or Alt+Enter | Fullscreen |

### Controller

| Button | What it does |
| --- | --- |
| Left stick / D-pad | Ride and steer |
| A, B, X (✕, ○, □), bumpers or triggers | Jump (hold longer to pop higher) |
| Double-tap and hold down | Manual |
| Double-tap and hold up | Nose manual |
| Y (△) | Talk/Shop |

## Credits

- Original BFCM 2026 Skate game by Shopify
- ReBFCM Skate by Swaytic
- Runs on Firefox by Mozilla (MPL 2.0)
- Built with Rust and the `tar`, `xz2` and `winresource` crates

## Disclaimer

ReBFCM Skate is a fan project. It is not made by, affiliated with or endorsed by Shopify. The original game and its art belong to Shopify.

## License

ReBFCM Skate's code is licensed under the [GNU General Public License v3.0](LICENSE.txt).

The bundled Firefox runtime (`assets/firefox.tar.xz`) is Mozilla Firefox 161.0, licensed under the [Mozilla Public License 2.0](LICENSE-Firefox.txt). Its source code is available from Mozilla, see [LICENSE-Firefox.txt](LICENSE-Firefox.txt).
