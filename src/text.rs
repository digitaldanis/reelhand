//! Reelhand's own messages. Everything else is said by the agent.

#[derive(Clone, Copy)]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub fn parse(code: &str) -> Self {
        if code.to_lowercase().starts_with("de") {
            Self::De
        } else {
            Self::En
        }
    }

    fn pick(self, en: impl Into<String>, de: impl Into<String>) -> String {
        match self {
            Self::En => en.into(),
            Self::De => de.into(),
        }
    }

    pub fn paired(self, name: &str) -> String {
        self.pick(
            format!(
                "Hi {name}! 🤝 We're connected. I'm an automated assistant.\n\n{}",
                self.help()
            ),
            format!(
                "Hi {name}! 🤝 Wir sind verbunden. Ich bin ein automatischer Assistent.\n\n{}",
                self.help()
            ),
        )
    }

    pub fn help(self) -> String {
        self.pick(
            "Send me a reel, a TikTok or any video. I watch it and tell you what I saw.\n\
             Write something with it (\"build me this\") and I open a new chat and get going.\n\
             After that, just keep writing.\n\n\
             /chats – all chats\n/use 3 – switch to chat 3\n/new … – new chat without a video\n\
             /agent codex – use another agent for new chats\n/skip – forget videos I'm holding\n\
             /status – what's going on\n/stop – stop working",
            "Schick mir ein Reel, ein TikTok oder irgendein Video. Ich schau's mir an und sag dir, was ich gesehen habe.\n\
             Schreib was dazu („bau mir das“), dann mach ich einen neuen Chat auf und leg los.\n\
             Danach einfach weiterschreiben.\n\n\
             /chats – alle Chats\n/use 3 – zu Chat 3 wechseln\n/new … – neuer Chat ohne Video\n\
             /agent codex – anderer Agent für neue Chats\n/skip – wartende Videos vergessen\n\
             /status – was läuft gerade\n/stop – Arbeit stoppen",
        )
    }

    pub fn watching(self) -> String {
        self.pick("👀 Watching…", "👀 Schau ich mir an …")
    }

    pub fn watched(self, summary: &str) -> String {
        self.pick(
            format!("✅ Watched it.\n\n{summary}\n\nWant something done with it? Just write."),
            format!("✅ Angeguckt.\n\n{summary}\n\nSoll ich was damit machen? Schreib einfach."),
        )
    }

    pub fn ready(self) -> String {
        self.pick(
            "✅ Got it. What should I do with it?",
            "✅ Hab ich. Was soll ich damit machen?",
        )
    }

    pub fn video_failed(self, error: &str) -> String {
        self.pick(
            format!("😕 I couldn't load that video.\n{error}"),
            format!("😕 Das Video konnte ich nicht laden.\n{error}"),
        )
    }

    pub fn chat_opened(self, id: u64, title: &str, agent: &str) -> String {
        self.pick(
            format!("🛠 New chat #{id} with {agent}: {title}"),
            format!("🛠 Neuer Chat #{id} mit {agent}: {title}"),
        )
    }

    pub fn failed(self, id: u64, error: &str) -> String {
        self.pick(
            format!("⚠️ #{id} didn't work.\n{error}"),
            format!("⚠️ #{id} hat nicht geklappt.\n{error}"),
        )
    }

    pub fn stopped(self, id: u64) -> String {
        self.pick(format!("⏹ #{id} stopped."), format!("⏹ #{id} gestoppt."))
    }

    pub fn timed_out(self, id: u64, minutes: u64) -> String {
        self.pick(
            format!("⏱ #{id} took longer than {minutes} minutes, so I stopped it. Write to continue."),
            format!("⏱ #{id} hat länger als {minutes} Minuten gebraucht, ich hab's gestoppt. Schreib einfach, dann geht's weiter."),
        )
    }

    pub fn files_on_disk(self, files: &str) -> String {
        self.pick(
            format!("📎 On your computer:\n{files}"),
            format!("📎 Auf deinem Rechner:\n{files}"),
        )
    }

    pub fn no_chats(self) -> String {
        self.pick(
            "No chats yet. Send me a video!",
            "Noch keine Chats. Schick mir ein Video!",
        )
    }

    pub fn no_such_chat(self) -> String {
        self.pick(
            "I can't find that chat. /chats shows all of them.",
            "Den Chat finde ich nicht. /chats zeigt alle.",
        )
    }

    pub fn switched(self, id: u64, title: &str) -> String {
        self.pick(
            format!("You're in #{id} now: {title}"),
            format!("Du bist jetzt in #{id}: {title}"),
        )
    }

    pub fn agent_set(self, agent: &str) -> String {
        self.pick(
            format!("New chats use {agent} from now on."),
            format!("Neue Chats laufen ab jetzt mit {agent}."),
        )
    }

    pub fn agent_unknown(self, known: &str) -> String {
        self.pick(
            format!("I know these agents: {known}"),
            format!("Ich kenne diese Agenten: {known}"),
        )
    }

    pub fn skipped(self, count: usize) -> String {
        self.pick(
            format!("Forgot {count} video(s)."),
            format!("{count} Video(s) vergessen."),
        )
    }

    pub fn status(self, working: usize, waiting: usize) -> String {
        self.pick(
            format!("{working} chat(s) working, {waiting} video(s) waiting for your message."),
            format!("{working} Chat(s) in Arbeit, {waiting} Video(s) warten auf deine Nachricht."),
        )
    }

    pub fn nothing_to_stop(self) -> String {
        self.pick("Nothing is running.", "Es läuft gerade nichts.")
    }
}
