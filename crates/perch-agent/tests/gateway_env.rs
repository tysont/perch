//! Tests for corporate AI gateway env passthrough and forge-token scrubbing.

use std::collections::BTreeMap;

use perch_agent::{
    apply_agent_env, is_hard_scrubbed_env, is_scrubbed_env, is_scrubbed_env_with_passthrough,
};
use tokio::process::Command;

#[test]
fn env_passthrough_allows_gateway_tokens_but_never_forge_tokens() {
    let passthrough = vec![
        "CF_AIG_TOKEN".to_string(),
        "LITELLM_API_KEY".to_string(),
        "AWS_SESSION_TOKEN".to_string(),
        // Even if someone lists a forge token, it stays unconditionally scrubbed.
        "GITHUB_TOKEN".to_string(),
        "GITLAB_TOKEN".to_string(),
        "PERCH_GIT_TOKEN".to_string(),
    ];

    // Default scrubbing blocks custom gateway tokens.
    assert!(is_scrubbed_env("CF_AIG_TOKEN"));
    assert!(is_scrubbed_env("LITELLM_API_KEY"));
    assert!(is_scrubbed_env("AWS_SESSION_TOKEN"));

    // Passthrough permits explicitly allowlisted gateway tokens.
    assert!(!is_scrubbed_env_with_passthrough("CF_AIG_TOKEN", &passthrough));
    assert!(!is_scrubbed_env_with_passthrough("cf_aig_token", &passthrough));
    assert!(!is_scrubbed_env_with_passthrough("LITELLM_API_KEY", &passthrough));
    assert!(!is_scrubbed_env_with_passthrough("AWS_SESSION_TOKEN", &passthrough));

    // Unlisted secrets remain scrubbed.
    assert!(is_scrubbed_env_with_passthrough("RANDOM_SECRET", &passthrough));

    // Forge tokens remain unconditionally scrubbed.
    for tok in ["GITHUB_TOKEN", "GH_TOKEN", "GITLAB_TOKEN", "PERCH_GIT_TOKEN"] {
        assert!(is_hard_scrubbed_env(tok));
        assert!(is_scrubbed_env_with_passthrough(tok, &passthrough));
    }
}

#[tokio::test]
async fn apply_agent_env_injects_non_secret_gateway_url_and_blocks_forge_tokens() {
    let mut extra = BTreeMap::new();
    extra.insert(
        "ANTHROPIC_BASE_URL".into(),
        "https://gateway.internal.example/anthropic".into(),
    );
    extra.insert("GITLAB_TOKEN".into(), "should-never-appear".into());

    let mut cmd = Command::new("sh");
    cmd.args(["-c", "printf '%s|%s' \"$ANTHROPIC_BASE_URL\" \"$GITLAB_TOKEN\""]);
    apply_agent_env(&mut cmd, &[], &extra);

    let out = cmd.output().await.unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "https://gateway.internal.example/anthropic|"
    );
}
