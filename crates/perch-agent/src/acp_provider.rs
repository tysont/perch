//! Config-driven ACP (Agent Client Protocol) provider implementing
//! `AgentProvider`, enabling any ACP-compatible agent CLI (such as OpenCode,
//! `pi --acp`, or custom internal agents) to plug into Perch via `config.toml`
//! alone without modifying Rust code.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::apply_agent_env;
use crate::provider::{
    AgentCapabilities, AgentProvider, ProviderDiscovery, ProviderError, ProviderFuture, ProviderId,
};

const DISCOVER_TIMEOUT: Duration = Duration::from_secs(10);

/// Configuration for a generic config-driven ACP agent provider.
#[derive(Debug, Clone)]
pub struct AcpProviderConfig {
    pub id: ProviderId,
    pub display_name: String,
    pub binary: PathBuf,
    pub args: Vec<String>,
    pub models: Vec<String>,
    pub env_passthrough: Vec<String>,
    pub env: BTreeMap<String, String>,
}

/// Generic ACP-compatible agent provider configured under `[agent.providers.<id>]`.
pub struct AcpProvider {
    config: AcpProviderConfig,
}

impl AcpProvider {
    pub fn new(config: AcpProviderConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &AcpProviderConfig {
        &self.config
    }

    /// Build a `Command` ready to spawn the ACP subprocess with `apply_agent_env`
    /// applied (gateway `env_passthrough` and `env` honored; forge tokens always
    /// scrubbed).
    pub fn build_command(&self) -> Command {
        let mut cmd = Command::new(&self.config.binary);
        cmd.args(&self.config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        apply_agent_env(&mut cmd, &self.config.env_passthrough, &self.config.env);
        cmd
    }
}

impl AgentProvider for AcpProvider {
    fn id(&self) -> &ProviderId {
        &self.config.id
    }

    fn display_name(&self) -> &str {
        &self.config.display_name
    }

    fn capabilities(&self) -> AgentCapabilities {
        AgentCapabilities::INTERACTIVE_ASK
            | AgentCapabilities::WORK_EDIT
            | AgentCapabilities::STRUCTURED_REVIEW
    }

    fn discover(&self) -> ProviderFuture<'_, Result<ProviderDiscovery, ProviderError>> {
        Box::pin(async move {
            let mut cmd = Command::new(&self.config.binary);
            cmd.arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            apply_agent_env(&mut cmd, &self.config.env_passthrough, &self.config.env);

            let version = match tokio::time::timeout(DISCOVER_TIMEOUT, cmd.output()).await {
                Ok(Ok(out)) if out.status.success() => {
                    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    (!text.is_empty()).then_some(text)
                }
                _ => None,
            };

            Ok(ProviderDiscovery {
                id: self.config.id.clone(),
                display_name: self.config.display_name.clone(),
                version,
                models: self.config.models.clone(),
                capabilities: self.capabilities(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn acp_provider_discovers_binary_version_and_applies_gateway_env() {
        let dir = tempfile::tempdir().unwrap();
        let script_path = dir.path().join("fake-pi");
        std::fs::write(
            &script_path,
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"pi 1.7.0\"; exit 0; fi\nprintf '%s|%s' \"$ANTHROPIC_BASE_URL\" \"$GITLAB_TOKEN\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&script_path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script_path, perms).unwrap();
        }

        let mut env = BTreeMap::new();
        env.insert(
            "ANTHROPIC_BASE_URL".into(),
            "https://gateway.internal.example/anthropic".into(),
        );
        env.insert("GITLAB_TOKEN".into(), "must-be-blocked".into());

        let provider = AcpProvider::new(AcpProviderConfig {
            id: ProviderId::new("pi"),
            display_name: "Pi".into(),
            binary: script_path,
            args: vec!["--acp".into()],
            models: vec!["claude-opus-4-7".into()],
            env_passthrough: vec!["CF_AIG_TOKEN".into()],
            env,
        });

        let disc = provider.discover().await.unwrap();
        assert_eq!(disc.id.as_str(), "pi");
        assert_eq!(disc.version.as_deref(), Some("pi 1.7.0"));
        assert_eq!(disc.models, vec!["claude-opus-4-7"]);

        let mut cmd = provider.build_command();
        cmd.stdin(Stdio::null());
        let out = cmd.output().await.unwrap();
        assert!(out.status.success());
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "https://gateway.internal.example/anthropic|"
        );
    }
}
