# Understanding speech

Many videos explain things out loud. Without this, your agent only sees pictures and the caption.

## On your computer

Free and private. Install [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and download one of its models, then:

```toml
[transcribe]
mode = "local"
model_path = "/home/me/models/ggml-large-v3-turbo.bin"
```

## With an API

Works with OpenAI and everything compatible to it. The sound of every video is sent there.

```toml
[transcribe]
mode = "api"
api_url = "https://api.openai.com/v1"
api_model = "whisper-1"
```

Put the key into `secrets.toml` as `transcribe_api_key`, or into the variable `REELHAND_TRANSCRIBE_API_KEY`.

If transcription fails, the agent still gets the pictures and is told that the sound is missing.
