use regex::Regex;
use std::sync::LazyLock;

static SOUND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)u+h+[^\S\r\n]+huh|m{2,}[^\S\r\n]+hm+|(?:u+|a+|e+)h+m*|u+m+|e+r+m*|h+m+|m{2,}|e+m{2,}",
    )
    .unwrap()
});
fn boundary(c: char) -> bool {
    c.is_whitespace() || ",;:!?…—–".contains(c)
}
fn pause(c: char) -> bool {
    (boundary(c) || c == '.') && !matches!(c, '\n' | '\r')
}

pub fn clean(text: &str, enabled: bool) -> String {
    if !enabled {
        return text.to_owned();
    }
    let mut gaps: Vec<(usize, usize)> = vec![];
    for m in SOUND.find_iter(text) {
        let token = m.as_str();
        let left = &text[..m.start()];
        let right = &text[m.end()..];
        if token.contains(char::is_whitespace)
            || token == "ER"
            || left.chars().next_back().is_some_and(|c| !boundary(c))
            || right.chars().next().is_some_and(|c| {
                !boundary(c)
                    && !(c == '.'
                        && !right[1..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))
            })
            || (matches!(token.to_lowercase().as_str(), "mm" | "um" | "ah")
                && left.trim_end().ends_with(char::is_numeric))
        {
            continue;
        }
        let start = left.trim_end_matches(pause).len();
        let end = text.len() - right.trim_start_matches(pause).len();
        if let Some(last) = gaps.last_mut()
            && last.1 >= start
        {
            last.1 = end
        } else {
            gaps.push((start, end))
        }
    }
    let mut out = String::new();
    let mut cursor = 0;
    for (start, end) in gaps {
        out.push_str(&text[cursor..start]);
        cursor = end;
        let at_start = out.is_empty() || out.ends_with('\n');
        let at_end = end == text.len() || text[end..].starts_with(['\r', '\n']);
        let marks = text[start..end].replace("...", "");
        if !at_start {
            if let Some(c) = marks
                .chars()
                .find(|c| "?!".contains(*c))
                .or_else(|| marks.chars().find(|c| ".;:".contains(*c)))
            {
                out.push(c)
            }
            if !at_end {
                out.push(' ')
            }
        }
        if !at_end && (at_start || marks.contains(['.', '!', '?'])) {
            let mut iter = text[cursor..].chars();
            if let Some(c) = iter.next()
                && c.is_lowercase()
                && !iter.next().is_some_and(char::is_uppercase)
            {
                out.extend(c.to_uppercase());
                cursor += c.len_utf8();
            }
        }
    }
    out.push_str(&text[cursor..]);
    out
}

#[test]
fn speech_cleanup() {
    for (a, b) in [
        ("Uh uh mmm eh add the button.", "Add the button."),
        ("Er, hmm, ummm, eeh, ehm, mmmm.", ""),
        ("Can we, um... add it, eh?", "Can we add it?"),
        ("Yes. Uh, do it.", "Yes. Do it."),
        ("Um, iPhone and, ah, eBay.", "iPhone and eBay."),
        ("Uh, café ☕️, um, déjà vu.", "Café ☕️ déjà vu."),
        ("Please — um — send it, uh.", "Please send it."),
    ] {
        assert_eq!(clean(a, true), b);
        assert_eq!(clean(a, false), a);
    }
    for a in [
        "Uh-huh, uh-oh, mm-hmm, mm hmm and uh huh.",
        "Use 5 mm, 20 um, 10 Ah and ER.",
        "Keep “uh”, 'um', um_format, eh42 and https://example.com/uh.",
    ] {
        assert_eq!(clean(a, true), a)
    }
}
