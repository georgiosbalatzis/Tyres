use url::Url;

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Only absolute https URLs or same-site relative paths pass; anything else becomes '#'.
pub fn safe_url(url: Option<&str>) -> &str {
    let Some(u) = url else {
        return "#";
    };
    if u.is_empty() {
        return "#";
    }
    if let Some(rest) = u.strip_prefix('/') {
        if !rest.starts_with('/') && !rest.starts_with('\\') {
            return u;
        }
        return "#";
    }
    match Url::parse(u) {
        Ok(parsed) if parsed.scheme() == "https" => u,
        _ => "#",
    }
}

/// JSON for an inline <script type="application/json">: "<" escaped, so data can never close the tag.
pub fn inline_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "{}".to_string())
        .replace('<', "\\u003c")
}
