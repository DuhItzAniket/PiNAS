//! Recipe execution engine helpers: detail conversion, env-file builder,
//! snapshot archiving, and connection-safe watchdog scripts.

use crate::recipe_summary;
use pinas_boards::Board;
use pinas_protocol::{RecipeDetail, RecipeParamSpec, RecipeParamType};
use pinas_recipes::{ParamType, Recipe, Risk};
use pinas_ssh::shell_quote;
use std::collections::BTreeMap;

/// Convert a [`Recipe`] into its full UI detail payload (including resolved defaults).
pub fn build_recipe_detail(recipe: &Recipe, board: Option<&Board>, hostname: &str) -> RecipeDetail {
    let m = &recipe.manifest;
    let compat = board.map(|b| pinas_recipes::check_board(m, b));
    let summary = recipe_summary(recipe, compat);
    let params = m
        .params
        .iter()
        .map(|(name, spec)| {
            let default = spec.default_string(hostname);
            RecipeParamSpec {
                name: name.clone(),
                kind: match spec.kind {
                    ParamType::String => RecipeParamType::String,
                    ParamType::Secret => RecipeParamType::Secret,
                    ParamType::Bool => RecipeParamType::Bool,
                    ParamType::Int => RecipeParamType::Int,
                    ParamType::Enum => RecipeParamType::Enum,
                    ParamType::Ipv4Cidr => RecipeParamType::Ipv4Cidr,
                },
                label: spec.label.clone(),
                default,
                min_len: spec.min_len,
                max_len: spec.max_len,
                options: spec.options.clone().unwrap_or_default(),
            }
        })
        .collect();
    RecipeDetail {
        summary,
        params,
        snapshot_paths: m.snapshot.paths.clone(),
        snapshots_nm: m.snapshot.nm_connections,
        watchdog_armed: m.recipe.connection_risk == Risk::High,
    }
}

/// Build the POSIX shell snippet exporting recipe context + parameters cleanly quoted.
pub fn build_env_exports(
    recipe: &Recipe,
    run_id: &str,
    login_user: &str,
    resolved_params: &BTreeMap<String, String>,
) -> String {
    let m = &recipe.manifest.recipe;
    let mut lines = vec![
        format!("export PINAS_RECIPE_ID={}", shell_quote(&m.id)),
        format!("export PINAS_RECIPE_VERSION={}", shell_quote(&m.version)),
        format!("export PINAS_RUN_ID={}", shell_quote(run_id)),
        "export PINAS_STATE_DIR=/var/lib/pinas".to_owned(),
        format!("export PINAS_USER={}", shell_quote(login_user)),
    ];
    for (k, v) in resolved_params {
        let env_key = format!("PINAS_PARAM_{}", k.to_ascii_uppercase());
        lines.push(format!("export {env_key}={}", shell_quote(v)));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// Build a wrapper script that creates a `0600` env file, sources it, runs `body`,
/// and always removes the env file on exit (secrets never appear in argv).
pub fn wrap_step_script(env_exports: &str, body: &str, run_id: &str) -> String {
    let safe_id = run_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "");
    let env_eof = format!("PINAS_ENV_EOF_{safe_id}");
    let body_eof = format!("PINAS_BODY_EOF_{safe_id}");
    let env_file = format!("/tmp/pinas-env-{safe_id}.sh");
    let body_file = format!("/tmp/pinas-body-{safe_id}.sh");
    let body_norm = body.replace("\r\n", "\n");
    format!(
        "#!/bin/bash\n\
         set -uo pipefail\n\
         ENV_FILE={env_file}\n\
         BODY_FILE={body_file}\n\
         cleanup() {{ rm -f \"$ENV_FILE\" \"$BODY_FILE\"; }}\n\
         trap cleanup EXIT\n\
         umask 077\n\
         cat <<'{env_eof}' > \"$ENV_FILE\"\n\
         {env_exports}\n\
         {env_eof}\n\
         chmod 600 \"$ENV_FILE\"\n\
         cat <<'{body_eof}' > \"$BODY_FILE\"\n\
         {body_norm}\n\
         {body_eof}\n\
         chmod 700 \"$BODY_FILE\"\n\
         # shellcheck disable=SC1090\n\
         . \"$ENV_FILE\"\n\
         bash \"$BODY_FILE\"\n"
    )
}

/// Build a root script that snapshots declared paths + optional NM connections into
/// `/var/lib/pinas/rollback/<run_id>/snapshot.tar.gz`.
pub fn build_snapshot_script(recipe: &Recipe, run_id: &str) -> String {
    let safe_id = run_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "");
    let mut paths: Vec<String> = recipe.manifest.snapshot.paths.clone();
    if recipe.manifest.snapshot.nm_connections
        && !paths.iter().any(|p| p == "/etc/NetworkManager/system-connections")
    {
        paths.push("/etc/NetworkManager/system-connections".to_owned());
    }
    let quoted_paths = paths.iter().map(|p| shell_quote(p)).collect::<Vec<_>>().join(" ");
    format!(
        "#!/bin/bash\nset -euo pipefail\n\
         DIR=/var/lib/pinas/rollback/{safe_id}\n\
         mkdir -p \"$DIR\"\n\
         EXISTING=()\n\
         for p in {quoted_paths}; do\n\
           [ -e \"$p\" ] && EXISTING+=(\"$p\")\n\
         done\n\
         if [ \"${{#EXISTING[@]}}\" -gt 0 ]; then\n\
           tar -czf \"$DIR/snapshot.tar.gz\" \"${{EXISTING[@]}}\"\n\
         fi\n"
    )
}

/// Build a root script that installs a rollback helper and arms a 3-minute watchdog timer.
pub fn build_arm_watchdog_script(recipe: &Recipe, run_id: &str) -> String {
    let safe_id = run_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "");
    let rb_body = recipe.scripts.get("scripts/rollback.sh").copied().unwrap_or("#!/bin/bash\nexit 0\n");
    let rb_eof = format!("PINAS_RB_EOF_{safe_id}");
    let nm_reload = if recipe.manifest.snapshot.nm_connections { "nmcli con reload || true" } else { "" };
    format!(
        "#!/bin/bash\nset -euo pipefail\n\
         DIR=/var/lib/pinas/rollback/{safe_id}\n\
         mkdir -p \"$DIR\"\n\
         cat <<'{rb_eof}' > \"$DIR/rollback.sh\"\n\
         {rb_body}\n\
         {rb_eof}\n\
         chmod 700 \"$DIR/rollback.sh\"\n\
         cat <<'PINAS_RESTORE_EOF' > \"$DIR/restore.sh\"\n\
         #!/bin/bash\n\
         set -uo pipefail\n\
         DIR=\"$(dirname \"$0\")\"\n\
         if [ -f \"$DIR/snapshot.tar.gz\" ]; then\n\
           tar -xzf \"$DIR/snapshot.tar.gz\" -C / || true\n\
         fi\n\
         bash \"$DIR/rollback.sh\" || true\n\
         {nm_reload}\n\
         PINAS_RESTORE_EOF\n\
         chmod 700 \"$DIR/restore.sh\"\n\
         systemd-run --unit=pinas-rollback-{safe_id} --on-active=180 \"$DIR/restore.sh\"\n"
    )
}

/// Build a root script to disarm the watchdog timer after verified commit.
pub fn build_disarm_watchdog_script(run_id: &str) -> String {
    let safe_id = run_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "");
    format!(
        "#!/bin/bash\nset -uo pipefail\n\
         systemctl stop pinas-rollback-{safe_id}.timer 2>/dev/null || true\n\
         systemctl reset-failed pinas-rollback-{safe_id}.service pinas-rollback-{safe_id}.timer 2>/dev/null || true\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_detail_and_wrapped_env_script() {
        let recipe =
            pinas_recipes::builtin().iter().find(|r| r.manifest.recipe.id == "wifi-access-point").unwrap();
        let detail = build_recipe_detail(recipe, None, "RP");
        assert!(detail.watchdog_armed);
        assert!(detail.snapshots_nm);
        let ssid = detail.params.iter().find(|p| p.name == "ssid").unwrap();
        assert_eq!(ssid.default.as_deref(), Some("RP-AP"));

        let params =
            BTreeMap::from([("ssid".into(), "Aniket's AP".into()), ("password".into(), "s3cr3t".into())]);
        let env = build_env_exports(recipe, "abc-123", "aniket", &params);
        assert!(env.contains("PINAS_PARAM_SSID='Aniket'\\''s AP'"));
        assert!(env.contains("PINAS_PARAM_PASSWORD=s3cr3t"));
        let wrapped = wrap_step_script(&env, "#!/bin/bash\necho ok\n", "abc-123");
        assert!(wrapped.contains("umask 077"));
        assert!(wrapped.contains("trap cleanup EXIT"));
        assert!(wrapped.contains("chmod 600"));
    }
}
