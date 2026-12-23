//! PiNAS recipes: versioned, idempotent automation bundles.
//!
//! See `docs/RECIPES.md` for the specification. This crate handles the
//! *client-side* part: parsing and validating manifests, checking board
//! compatibility, rendering placeholders, and parsing script output. Execution
//! (snapshot / watchdog / apply / verify / rollback) lives in `pinas-core`.

mod builtin;
mod manifest;
mod output;
mod placeholder;

pub use builtin::{Recipe, builtin};
pub use manifest::*;
pub use output::parse_output_line;
pub use placeholder::{PlaceholderError, render};

use pinas_boards::Board;
use pinas_protocol::{Endpoint, Support};
use std::collections::BTreeMap;

/// Validate user-supplied recipe parameters, fill in defaults (with `{hostname}`
/// substituted), and return the resolved parameter map ready for script execution.
pub fn validate_and_resolve_params(
    manifest: &Manifest,
    hostname: &str,
    user_params: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut resolved = BTreeMap::new();
    for (name, spec) in &manifest.params {
        let raw = match user_params.get(name) {
            Some(v) if !v.is_empty() => v.clone(),
            _ => match &spec.default {
                Some(toml::Value::String(s)) => render(s, hostname, &BTreeMap::new())
                    .map_err(|e| format!("param `{name}` default invalid: {e}"))?,
                Some(toml::Value::Boolean(b)) => b.to_string(),
                Some(toml::Value::Integer(i)) => i.to_string(),
                Some(other) => other.to_string(),
                None => String::new(),
            },
        };
        if raw.contains(['\n', '\r', '\0']) {
            return Err(format!("param `{name}` cannot contain newline or NUL characters"));
        }
        if let Some(min) = spec.min_len
            && (spec.kind != ParamType::Secret || !raw.is_empty() || min > 0)
            && raw.len() < min
        {
            return Err(format!("param `{name}` must be at least {min} characters"));
        }
        if let Some(max) = spec.max_len
            && raw.len() > max
        {
            return Err(format!("param `{name}` must be at most {max} characters"));
        }
        match spec.kind {
            ParamType::Bool if !raw.is_empty() && raw != "true" && raw != "false" => {
                return Err(format!("param `{name}` must be `true` or `false`"));
            }
            ParamType::Int if !raw.is_empty() && raw.parse::<i64>().is_err() => {
                return Err(format!("param `{name}` must be an integer"));
            }
            ParamType::Enum if !spec.options.as_deref().unwrap_or(&[]).iter().any(|o| o == &raw) => {
                return Err(format!("param `{name}` value `{raw}` is not one of the allowed options"));
            }
            ParamType::Ipv4Cidr if !raw.is_empty() && parse_ipv4_cidr(&raw).is_none() => {
                return Err(format!("param `{name}` must be an IPv4 CIDR like 10.55.0.1/24"));
            }
            _ => {}
        }
        resolved.insert(name.clone(), raw);
    }
    Ok(resolved)
}

/// Resolve a recipe's `[[endpoints]]` templates into concrete [`Endpoint`]s.
pub fn resolve_endpoints(
    manifest: &Manifest,
    hostname: &str,
    resolved_params: &BTreeMap<String, String>,
) -> Result<Vec<Endpoint>, PlaceholderError> {
    manifest
        .endpoints
        .iter()
        .map(|tpl| {
            Ok(Endpoint {
                kind: tpl.kind,
                host: render(&tpl.host, hostname, resolved_params)?,
                port: tpl.port,
                priority: tpl.priority,
            })
        })
        .collect()
}

/// Result of checking a recipe against a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compatibility {
    /// Every requirement is met.
    Compatible,
    /// Requirements depend on the variant / carrier board; probe the device.
    Uncertain(Vec<String>),
    /// At least one requirement is definitely not met.
    Incompatible(Vec<String>),
}

impl Compatibility {
    /// True unless definitely incompatible.
    pub fn is_offerable(&self) -> bool {
        !matches!(self, Compatibility::Incompatible(_))
    }
}

/// Check whether `manifest` can run on `board` (static check; the device's actual
/// arch and OS are verified again at plan time).
pub fn check_board(manifest: &Manifest, board: &Board) -> Compatibility {
    let mut hard = Vec::new();
    let mut soft = Vec::new();
    for cap in &manifest.requires.capabilities {
        match board.supports(*cap) {
            Support::Yes => {}
            Support::No => hard.push(format!("{} does not support `{cap}`", board.name)),
            Support::Depends => soft.push(format!("`{cap}` on {} depends on the variant", board.name)),
        }
    }
    if let Some(arches) = &manifest.requires.arch
        && !arches.iter().any(|a| board.can_run(*a))
    {
        let wanted: Vec<_> = arches.iter().map(|a| a.as_str()).collect();
        hard.push(format!("{} cannot run {}", board.name, wanted.join("/")));
    }
    if !hard.is_empty() {
        Compatibility::Incompatible(hard)
    } else if !soft.is_empty() {
        Compatibility::Uncertain(soft)
    } else {
        Compatibility::Compatible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinas_boards::BoardDb;

    fn recipe(id: &str) -> &'static Recipe {
        builtin().iter().find(|r| r.manifest.recipe.id == id).unwrap()
    }

    #[test]
    fn all_builtin_recipes_validate() {
        assert!(!builtin().is_empty());
        for r in builtin() {
            let issues = r.validate();
            assert!(issues.is_empty(), "{}: {issues:?}", r.manifest.recipe.id);
        }
    }

    #[test]
    fn usb_gadget_compat() {
        let db = BoardDb::builtin();
        let m = &recipe("usb-gadget-ethernet").manifest;
        assert_eq!(check_board(m, db.get("pi-zero-2-w").unwrap()), Compatibility::Compatible);
        assert!(matches!(check_board(m, db.get("pi-3-b").unwrap()), Compatibility::Incompatible(_)));
        assert!(matches!(check_board(m, db.get("cm4").unwrap()), Compatibility::Uncertain(_)));
    }

    #[test]
    fn hotspot_needs_wifi() {
        let db = BoardDb::builtin();
        let m = &recipe("wifi-access-point").manifest;
        assert_eq!(check_board(m, db.get("pi-5").unwrap()), Compatibility::Compatible);
        assert!(!check_board(m, db.get("pi-zero").unwrap()).is_offerable());
    }

    #[test]
    fn zeroclaw_not_on_armv6() {
        let db = BoardDb::builtin();
        let m = &recipe("zeroclaw-install").manifest;
        assert!(!check_board(m, db.get("pi-zero-w").unwrap()).is_offerable());
        assert_eq!(check_board(m, db.get("pi-zero-2-w").unwrap()), Compatibility::Compatible);
    }

    #[test]
    fn resolves_params_and_endpoints() {
        let m = &recipe("wifi-access-point").manifest;
        let user = BTreeMap::from([("password".into(), "SuperSecret123".into())]);
        let params = validate_and_resolve_params(m, "RP", &user).unwrap();
        assert_eq!(params.get("ssid").unwrap(), "RP-AP");
        assert_eq!(params.get("address").unwrap(), "192.168.4.1/24");
        let eps = resolve_endpoints(m, "RP", &params).unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].host, "192.168.4.1");
        assert!(validate_and_resolve_params(m, "RP", &BTreeMap::new()).is_err());

        let wc = &recipe("wifi-client").manifest;
        let open_wifi = BTreeMap::from([("ssid".into(), "CafeGuest".into())]);
        let wp = validate_and_resolve_params(wc, "RP", &open_wifi).unwrap();
        assert_eq!(wp.get("hidden").unwrap(), "false");
        assert_eq!(wp.get("password").unwrap(), "");
    }
}
