/// Twitch API 用 OAuth トークンを正規化する。
/// 空文字・空白のみ・`OAuth ` / `Bearer ` 付きの貼り付けを扱う。
pub fn normalize_oauth_token(token: Option<String>) -> Option<String> {
    let mut t = token?.trim().to_string();
    if t.is_empty() {
        return None;
    }

    loop {
        let stripped = if t.len() >= 6 && t[..6].eq_ignore_ascii_case("oauth ") {
            t[6..].trim().to_string()
        } else if t.len() >= 7 && t[..7].eq_ignore_ascii_case("bearer ") {
            t[7..].trim().to_string()
        } else {
            break;
        };
        t = stripped;
        if t.is_empty() {
            return None;
        }
    }

    Some(t)
}

pub fn authorization_header(token: Option<&str>) -> Option<String> {
    normalize_oauth_token(token.map(str::to_string)).map(|t| format!("OAuth {t}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_001_none_and_empty() {
        assert_eq!(normalize_oauth_token(None), None);
        assert_eq!(normalize_oauth_token(Some(String::new())), None);
        assert_eq!(normalize_oauth_token(Some("   ".into())), None);
    }

    #[test]
    fn oauth_002_trim_and_strip_prefix() {
        assert_eq!(
            normalize_oauth_token(Some("  abc123  ".into())),
            Some("abc123".into())
        );
        assert_eq!(
            normalize_oauth_token(Some("OAuth mytoken".into())),
            Some("mytoken".into())
        );
        assert_eq!(
            normalize_oauth_token(Some("oauth mytoken".into())),
            Some("mytoken".into())
        );
        assert_eq!(
            normalize_oauth_token(Some("Bearer mytoken".into())),
            Some("mytoken".into())
        );
        assert_eq!(
            normalize_oauth_token(Some("OAuth OAuth nested".into())),
            Some("nested".into())
        );
    }
}
