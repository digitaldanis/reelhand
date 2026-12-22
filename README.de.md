<div align="center">

<a href="https://digitaldanis.github.io/reelhand/de/"><img src="assets/demo.webp" alt="Reelhand-Demo: Ein Reel wird im Chat mit einem KI-Agenten geteilt, der daraus eine Webseite zum Malen baut" width="100%"></a>

# Reelhand

### Schick Instagram-Reels und TikToks an deinen KI-Agenten.<br>Er schaut sie an und baut, was du willst.

**[Webseite](https://digitaldanis.github.io/reelhand/de/)** · **[Ausprobieren, was er gebaut hat](https://digitaldanis.github.io/reelhand/life.html)** · **[English](README.md)**

</div>

Du scrollst, siehst was Geiles, denkst *„will ich haben“*, speicherst es und schaust es nie wieder an.

**Jetzt teilst du es mit deinem Agenten, wie mit einem Kumpel.** Reelhand gibt **Claude Code**, **ChatGPT (Codex)** und **Gemini (Antigravity)** ein Postfach für Videos. Dein Agent schaut sich das Reel an, sagt dir, was er gesehen hat, und wenn du schreibst *„kannst du mir sowas bauen?“*, macht er einen neuen Chat auf und baut es auf deinem Rechner.

Die Animation oben ist ein echter Durchlauf mit gekürzten Nachrichten: vom Clip zur fertigen Webseite in **2 Minuten 6 Sekunden**.

## 🚀 Installieren

Du brauchst [ffmpeg](https://ffmpeg.org/download.html), [yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) und einen Agenten, bei dem du [angemeldet bist](docs/agents.md).

**Windows** (PowerShell)

```powershell
winget install Gyan.FFmpeg yt-dlp.yt-dlp
irm https://raw.githubusercontent.com/digitaldanis/reelhand/main/install.ps1 | iex
```

**macOS und Linux** (ffmpeg und yt-dlp vorher installieren, am Mac mit `brew install ffmpeg yt-dlp`)

```sh
curl -fsSL https://raw.githubusercontent.com/digitaldanis/reelhand/main/install.sh | sh
```

**Sofort ausprobieren**, ganz ohne Messenger:

```sh
reelhand try "https://www.tiktok.com/@…/video/…" "bau mir das"
```

**Handy verbinden:**

```sh
reelhand init    # stellt ein paar Fragen
reelhand run     # laufen lassen
reelhand pair    # in einem zweiten Terminal: zeigt einen Code, den schickst du deinem Agenten
```

## 📱 Von wo du teilen kannst

- **Instagram:** Dein Agent bekommt ein eigenes Konto, du schickst ihm Reels per DM. [Anleitung, 10 Minuten](docs/instagram.md) (Englisch)
- **Telegram:** Dein Agent ist ein Bot. Teilen geht aus TikTok, YouTube Shorts, Instagram, X, Reddit und mehr. [Anleitung, 2 Minuten](docs/telegram.md) (Englisch)

## 🔒 Ist das sicher?

Fremde bekommen keine Antwort, bis sie einen Einmal-Code schicken, den du erstellt hast. Beim Angucken führen die eingebauten Agenten keine Befehle aus. Beim Bauen gelten die Schutzfunktionen deines Agenten. Ein Restrisiko bleibt, lies deshalb einmal [Security](docs/security.md) (Englisch).

## 🚦 Stand

Links angucken, bauen und ändern lassen ist mit Claude Code unter Linux echt ausprobiert, die Abläufe werden unter Windows, macOS und Linux automatisch getestet. Die Postfächer für Telegram und Instagram sowie Codex und Antigravity sind nach offizieller Doku gebaut, aber noch nicht mit echten Konten ausprobiert. [Erzähl mir, wie es lief](https://github.com/digitaldanis/reelhand/issues/new/choose)!

Alles Weitere steht in der [englischen README](README.md). Gefällt dir die Idee? Lass einen ⭐ da.
