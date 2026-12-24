use crate::manifest::{Manifest, ParamType, Risk, is_kebab, is_semver, is_snake, parse_ipv4_cidr};
use crate::placeholder;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// A recipe with its manifest and embedded scripts.
#[derive(Debug, Clone)]
pub struct Recipe {
    /// Parsed manifest.
    pub manifest: Manifest,
    /// Script path (relative to recipe dir) → content.
    pub scripts: BTreeMap<&'static str, &'static str>,
}

impl Recipe {
    /// Static validation. Returns a list of human-readable problems (empty = valid).
    pub fn validate(&self) -> Vec<String> {
        let m = &self.manifest;
        let mut issues = Vec::new();

        if !is_kebab(&m.recipe.id) {
            issues.push(format!("id `{}` must be kebab-case", m.recipe.id));
        }
        if !is_semver(&m.recipe.version) {
            issues.push(format!("version `{}` must be x.y.z", m.recipe.version));
        }
        if m.recipe.connection_risk == Risk::High && m.snapshot.is_empty() {
            issues.push("connection_risk = high requires a non-empty [snapshot]".into());
        }

        for (name, p) in &m.params {
            if !is_snake(name) {
                issues.push(format!("param `{name}` must be snake_case"));
            }
            if p.kind == ParamType::Secret && p.default.is_some() {
                issues.push(format!("secret param `{name}` must not have a default"));
            }
            if p.kind == ParamType::Enum && p.options.as_ref().is_none_or(|o| o.is_empty()) {
                issues.push(format!("enum param `{name}` needs `options`"));
            }
            if p.kind == ParamType::Ipv4Cidr
                && let Some(toml::Value::String(d)) = &p.default
                && parse_ipv4_cidr(d).is_none()
            {
                issues.push(format!("param `{name}` default `{d}` is not a.b.c.d/n"));
            }
            if let (Some(min), Some(max)) = (p.min_len, p.max_len)
                && min > max
            {
                issues.push(format!("param `{name}` has min_len > max_len"));
            }
        }

        for (step, s) in m.steps.iter() {
            let body = self.scripts.get(s.script.as_str());
            match body {
                None => issues.push(format!("{step}: script `{}` not found", s.script)),
                Some(b) if !b.starts_with("#!/bin/bash") => {
                    issues.push(format!("{step}: `{}` must start with #!/bin/bash", s.script))
                }
                Some(b) if b.contains('\r') => {
                    issues.push(format!("{step}: `{}` has CRLF line endings", s.script))
                }
                _ => {}
            }
        }

        for ep in &m.endpoints {
            if let Err(e) = placeholder::check_refs(&ep.host, &m.params) {
                issues.push(format!("endpoint host `{}`: {e}", ep.host));
            }
        }
        issues
    }
}

macro_rules! builtin_recipe {
    ($dir:literal) => {{
        let manifest_text = include_str!(concat!("../../../recipes/", $dir, "/recipe.toml"));
        let manifest = Manifest::parse(manifest_text)
            .unwrap_or_else(|e| panic!("built-in recipe {} is invalid: {e}", $dir));
        let scripts = BTreeMap::from([
            ("scripts/check.sh", include_str!(concat!("../../../recipes/", $dir, "/scripts/check.sh"))),
            ("scripts/apply.sh", include_str!(concat!("../../../recipes/", $dir, "/scripts/apply.sh"))),
            ("scripts/verify.sh", include_str!(concat!("../../../recipes/", $dir, "/scripts/verify.sh"))),
            ("scripts/rollback.sh", include_str!(concat!("../../../recipes/", $dir, "/scripts/rollback.sh"))),
        ]);
        Recipe { manifest, scripts }
    }};
}

/// Recipes shipped with this build.
pub fn builtin() -> &'static [Recipe] {
    static RECIPES: OnceLock<Vec<Recipe>> = OnceLock::new();
    RECIPES.get_or_init(|| {
        vec![
            builtin_recipe!("usb-gadget-ethernet"),
            builtin_recipe!("wifi-access-point"),
            builtin_recipe!("wifi-client"),
            builtin_recipe!("samba-share"),
            builtin_recipe!("nfs-export"),
            builtin_recipe!("zeroclaw-install"),
        ]
    })
}
