#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_form_encodes_credentials_and_uses_client_credentials_grant() {
        let form = build_sentinelhub_oauth_form("client id", "s+e&cret").unwrap();
        let fields: std::collections::HashMap<_, _> =
            url::form_urlencoded::parse(form.as_bytes()).into_owned().collect();
        assert_eq!(fields.get("grant_type").map(String::as_str), Some("client_credentials"));
        assert_eq!(fields.get("client_id").map(String::as_str), Some("client id"));
        assert_eq!(fields.get("client_secret").map(String::as_str), Some("s+e&cret"));
    }

    #[test]
    fn rejects_empty_oauth_credentials_without_echoing_them() {
        assert_eq!(
            build_sentinelhub_oauth_form("", "secret"),
            Err(SentinelHubOAuthError::MissingCredentials)
        );
        assert_eq!(
            build_sentinelhub_oauth_form("client", ""),
            Err(SentinelHubOAuthError::MissingCredentials)
        );
    }
}
