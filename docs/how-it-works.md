# How it works

## From message to chat

1. A channel (`src/channels/`) delivers a message. Unknown senders are dropped, unless the message is a valid pairing code.
2. Links to video sites become videos. Everything else you wrote is the request. Other links stay in the text.
3. Each video is prepared in the background, immediately.
4. If you wrote nothing, Reelhand waits 15 seconds for a message. Then your agent describes the video, read-only.
5. If you did write something, `src/engine.rs` decides where it goes:
   - a reply goes to the chat or video you replied to
   - a message with a video opens a new chat for that video
   - a message after videos opens a new chat for them. Several count as one bundle if they came within 5 minutes
   - otherwise it continues the current chat

Messages in the same chat are worked on one after another. Different chats run side by side, two at a time by default.

## What the agent sees

```text
~/reelhand/0003-build-me-this/      the agent works here
├── videos/v12/
│   ├── VIDEO.md                    length, source, caption, table of times
│   ├── SUMMARY.md                  what it told you before
│   ├── sheets/01.jpg …             six frames each, for the overview
│   ├── frames/001.jpg …            single frames, for small text and details
│   ├── transcript.txt              what is said
│   └── video.mp4                   the original, for agents that can open it
└── outbox/                         files in here are sent to your phone
```

There is one frame per second, at least 8 and at most 36. Longer videos are sampled evenly.

## Where things are stored

| | Linux | macOS | Windows |
|---|---|---|---|
| Settings, tokens | `~/.config/reelhand/` | `~/Library/Application Support/reelhand/` | `%APPDATA%\reelhand\` |
| State, watched videos | `~/.local/share/reelhand/` | same as above | same as above |
| Chats | `~/reelhand/` | `~/reelhand/` | `%USERPROFILE%\reelhand\` |

`REELHAND_HOME` puts settings and state into a folder of your choice. Nothing is deleted automatically; watched videos in `videos/` can be removed at any time.

All settings are explained in [`config.example.toml`](../config.example.toml).

## Start it with your computer

**Windows:** press Win+R, open `shell:startup` and create a shortcut there with the target `%LOCALAPPDATA%\Programs\reelhand\reelhand.exe run`.

**Linux:**

`~/.config/systemd/user/reelhand.service`:

```ini
[Unit]
Description=Reelhand

[Service]
ExecStart=%h/.local/bin/reelhand run
Environment=PATH=%h/.local/bin:%h/.cargo/bin:/usr/local/bin:/usr/bin:/bin
Restart=on-failure
RestartSec=10

[Install]
WantedBy=default.target
```

```sh
systemctl --user enable --now reelhand
```
