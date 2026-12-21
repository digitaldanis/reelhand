//! Finds video links in a message and separates them from what you wrote.

use url::Url;

const HOSTS: &[&str] = &[
    "instagram.com",
    "tiktok.com",
    "youtube.com",
    "youtu.be",
    "x.com",
    "twitter.com",
    "facebook.com",
    "fb.watch",
    "reddit.com",
    "v.redd.it",
    "threads.net",
    "threads.com",
    "vimeo.com",
    "twitch.tv",
    "pinterest.com",
    "pin.it",
    "snapchat.com",
    "linkedin.com",
    "bsky.app",
];

/// Lines the apps put in front of a shared link. They are not a request.
const SHARE_PHRASES: &[&str] = &[
    "check out",
    "take a look at",
    "watch this",
    "schau dir",
    "schau mal",
    "sieh dir",
    "seht euch",
];

pub fn is_video_link(url: &Url, extra: &[String]) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    HOSTS
        .iter()
        .copied()
        .chain(extra.iter().map(String::as_str))
        .any(|h| host == h || host.strip_suffix(h).is_some_and(|rest| rest.ends_with('.')))
}

/// Returns the video links and the remaining text.
/// Links to other sites stay in the text, they are context for the agent.
pub fn split(text: &str, extra: &[String]) -> (Vec<String>, String) {
    let mut links: Vec<String> = vec![];
    let mut lines = vec![];
    for line in text.lines() {
        let mut words = vec![];
        let mut found = false;
        for word in line.split_whitespace() {
            let candidate = word.trim_matches(|c: char| "()[]<>\"',;!".contains(c));
            match Url::parse(candidate) {
                Ok(url) if is_video_link(&url, extra) => {
                    found = true;
                    let link = String::from(url);
                    if !links.contains(&link) {
                        links.push(link);
                    }
                }
                _ => words.push(word),
            }
        }
        let rest = words.join(" ");
        let lower = rest.to_lowercase();
        let boilerplate = found
            && SHARE_PHRASES.iter().any(|p| lower.starts_with(p))
            && (lower.contains("tiktok") || lower.contains("video") || lower.contains("reel"));
        if !rest.is_empty() && !boilerplate {
            lines.push(rest);
        }
    }
    (links, lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_link_and_request() {
        let (links, note) = split(
            "https://www.instagram.com/reel/ABC/?igsh=1 can you build this?\nin red please",
            &[],
        );
        assert_eq!(links, ["https://www.instagram.com/reel/ABC/?igsh=1"]);
        assert_eq!(note, "can you build this?\nin red please");
    }

    #[test]
    fn share_sheet_phrases_are_not_requests() {
        let (links, note) = split(
            "Check out Tom's video! #TikTok https://vm.tiktok.com/ZM1/",
            &[],
        );
        assert_eq!(links.len(), 1);
        assert_eq!(note, "");
        // Without a link it is a person talking.
        assert_eq!(
            split("check out this video idea", &[]).1,
            "check out this video idea"
        );
    }

    #[test]
    fn other_links_stay_with_the_text() {
        let (links, note) = split("use https://docs.rs/tokio and https://youtu.be/x", &[]);
        assert_eq!(links, ["https://youtu.be/x"]);
        assert_eq!(note, "use https://docs.rs/tokio and");
    }

    #[test]
    fn lookalike_hosts_and_schemes_are_refused() {
        for bad in [
            "https://notinstagram.com/reel/1",
            "https://instagram.com.evil.example/reel/1",
            "file:///etc/passwd",
            "http://127.0.0.1/reel",
        ] {
            assert!(!is_video_link(&Url::parse(bad).unwrap(), &[]), "{bad}");
        }
        let extra = ["clips.example".to_string()];
        assert!(is_video_link(
            &Url::parse("https://www.clips.example/1").unwrap(),
            &extra
        ));
    }
}
