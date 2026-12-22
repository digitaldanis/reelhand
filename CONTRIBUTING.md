# Contributing

Thanks for helping! For anything bigger, open an issue first so we can talk about it.

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

The tests need ffmpeg. They use no accounts and no network. On Windows, run them from Git Bash.

| Want to add | Look at |
|---|---|
| a messenger | `src/channels/`, implement `Channel` |
| an agent | `src/agents/`, implement `Agent` |
| better watching | `src/watch/` |
| a language | `src/text.rs` |

`reelhand try ./clip.mp4 "build me this"` runs everything without a messenger. With `REELHAND_HOME=/tmp/somewhere` it stays away from your real settings.

Never put tokens, real messages or account ids into code, tests or issues. CI looks for credentials.
