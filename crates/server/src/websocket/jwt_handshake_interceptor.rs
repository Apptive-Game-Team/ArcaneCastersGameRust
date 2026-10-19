//! The `/ws` handshake needs a valid JWT in the `token` query parameter.

use crate::auth::config::jwt_provider::JwtProvider;

const QUERY_TOKEN_KEY: &str = "token";

/// Java splits the query on `&` and `=` and takes the first `token=<value>` pair that has
/// exactly two parts.
pub fn get_jwt(query: Option<&str>) -> Option<&str> {
    query?.split('&').find_map(|param| {
        let mut pair = param.split('=');
        match (pair.next(), pair.next(), pair.next()) {
            (Some(QUERY_TOKEN_KEY), Some(value), None) if !value.is_empty() => Some(value),
            _ => None,
        }
    })
}

pub async fn before_handshake(jwt_provider: &JwtProvider, query: Option<&str>) -> bool {
    let Some(token) = get_jwt(query) else {
        return false;
    };
    jwt_provider.get_authentication(token).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_token_parameter_like_java() {
        assert_eq!(get_jwt(Some("token=a.b.c")), Some("a.b.c"));
        assert_eq!(get_jwt(Some("x=1&token=a.b.c")), Some("a.b.c"));
        assert_eq!(get_jwt(Some("token=a=b")), None);
        assert_eq!(get_jwt(Some("token=")), None);
        assert_eq!(get_jwt(None), None);
    }
}
