use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn cli_inherits_only_credentials_bound_to_the_selected_host() {
    let dir = std::env::temp_dir().join(format!("deck-scope-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for (provider, program, token, host, other) in [
        (
            "github",
            "gh",
            "GH_ENTERPRISE_TOKEN",
            "GH_HOST",
            "GITLAB_TOKEN",
        ),
        (
            "gitlab",
            "glab",
            "GITLAB_TOKEN",
            "GITLAB_HOST",
            "GH_ENTERPRISE_TOKEN",
        ),
    ] {
        let path = dir.join(program);
        fs::write(
            &path,
            format!(
                r#"#!/usr/bin/python3
import sys,os
assert '{other}' not in os.environ
assert 'GLAB_DEBUG_HTTP' not in os.environ
assert 'GH_DEBUG' not in os.environ
assert ('{token}' in os.environ)==(sys.argv[sys.argv.index('--hostname')+1]=='bound.example.org')
print('[]')
"#
            ),
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        for server in ["bound.example.org", "other.example.org"] {
            let result = Command::new(env!("CARGO_BIN_EXE_forge-deck"))
                .env_clear()
                .env("HOME", &dir)
                .env("PATH", &dir)
                .env(token, "placeholder")
                .env(other, "placeholder")
                .env(host, "bound.example.org")
                .env("GH_DEBUG", "api")
                .env("GLAB_DEBUG_HTTP", "1")
                .args(["--provider", provider, "--host", server, "--check"])
                .output()
                .unwrap();
            assert!(result.status.success(), "{provider} {server}");
        }
    }
    for key in [
        "GITLAB_URI",
        "GITLAB_URL",
        "GITLAB_API_HOST",
        "CI_SERVER_HOST",
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_forge-deck"))
            .env_clear()
            .env("HOME", &dir)
            .env("PATH", &dir)
            .env("GITLAB_TOKEN", "placeholder")
            .env(key, "different.example.org")
            .args(["--provider", "gitlab", "--check"])
            .output()
            .unwrap();
        assert!(result.status.success(), "{key}");
    }
    fs::remove_dir_all(dir).unwrap();
}
