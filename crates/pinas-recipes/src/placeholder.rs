use crate::manifest::{ParamSpec, ParamType, parse_ipv4_cidr};
use std::collections::BTreeMap;

/// Errors from placeholder rendering.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaceholderError {
    /// `{` without a matching `}`.
    #[error("unclosed placeholder")]
    Unclosed,
    /// Unknown placeholder name.
    #[error("unknown placeholder `{{{0}}}`")]
    Unknown(String),
    /// `{param.x_ip}` used on a value that is not `a.b.c.d/n`.
    #[error("`{0}` is not an IPv4 CIDR value")]
    NotCidr(String),
}

/// Render `{hostname}`, `{param.<name>}` and `{param.<name>_ip}` placeholders.
pub fn render(
    template: &str,
    hostname: &str,
    params: &BTreeMap<String, String>,
) -> Result<String, PlaceholderError> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('}').ok_or(PlaceholderError::Unclosed)?;
        let key = &after[..end];
        out.push_str(&resolve(key, hostname, params)?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn resolve(key: &str, hostname: &str, params: &BTreeMap<String, String>) -> Result<String, PlaceholderError> {
    if key == "hostname" {
        return Ok(hostname.to_owned());
    }
    let Some(name) = key.strip_prefix("param.") else {
        return Err(PlaceholderError::Unknown(key.to_owned()));
    };
    if let Some(v) = params.get(name) {
        return Ok(v.clone());
    }
    if let Some(base) = name.strip_suffix("_ip")
        && let Some(v) = params.get(base)
    {
        return parse_ipv4_cidr(v)
            .map(|(ip, _)| ip.to_string())
            .ok_or_else(|| PlaceholderError::NotCidr(v.clone()));
    }
    Err(PlaceholderError::Unknown(key.to_owned()))
}

/// Static check that every placeholder in `template` refers to a declared param.
pub(crate) fn check_refs(
    template: &str,
    params: &BTreeMap<String, ParamSpec>,
) -> Result<(), PlaceholderError> {
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let end = after.find('}').ok_or(PlaceholderError::Unclosed)?;
        let key = &after[..end];
        if key != "hostname" {
            let name = key.strip_prefix("param.").ok_or_else(|| PlaceholderError::Unknown(key.to_owned()))?;
            let ok = params.contains_key(name)
                || name
                    .strip_suffix("_ip")
                    .and_then(|b| params.get(b))
                    .is_some_and(|p| p.kind == ParamType::Ipv4Cidr);
            if !ok {
                return Err(PlaceholderError::Unknown(key.to_owned()));
            }
        }
        rest = &after[end + 1..];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders() {
        let params = BTreeMap::from([("address".to_owned(), "192.168.4.1/24".to_owned())]);
        assert_eq!(render("{hostname}-AP", "RP", &params).unwrap(), "RP-AP");
        assert_eq!(render("{param.address_ip}", "RP", &params).unwrap(), "192.168.4.1");
        assert_eq!(render("{param.address}", "RP", &params).unwrap(), "192.168.4.1/24");
        assert_eq!(render("plain", "RP", &params).unwrap(), "plain");
        assert!(matches!(render("{nope}", "RP", &params), Err(PlaceholderError::Unknown(_))));
        assert_eq!(render("{hostname", "RP", &params), Err(PlaceholderError::Unclosed));
    }
}
