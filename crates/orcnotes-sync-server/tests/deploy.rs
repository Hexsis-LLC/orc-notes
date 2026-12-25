//! The deployment files keep the admin secret out of the image's build
//! (review #68 round 1, L4). These guard a rule that protects a secret, so
//! they check for the exact lines that keep it out.

const DOCKERIGNORE: &str = include_str!("../../../deploy/sync/Dockerfile.dockerignore");

mod given_the_image_builds_dockerignore {
    use super::*;

    fn rules() -> Vec<&'static str> {
        DOCKERIGNORE
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect()
    }

    #[test]
    fn then_it_leaves_out_every_env_file() {
        assert!(rules().contains(&"**/.env"));
    }

    #[test]
    fn then_it_leaves_out_every_suffixed_env_file() {
        assert!(rules().contains(&"**/.env.*"));
    }
}

mod given_the_compose_file {
    use std::path::Path;

    const COMPOSE: &str = include_str!("../../../deploy/sync/docker-compose.yml");

    fn build_context() -> &'static str {
        COMPOSE
            .lines()
            .find_map(|line| line.trim().strip_prefix("context:"))
            .map(str::trim)
            .expect("the compose file names a build context")
    }

    #[test]
    fn then_trust_proxy_comes_from_the_environment_defaulting_to_true() {
        assert!(
            COMPOSE.lines().any(|line| line.trim()
                == "ORCNOTES_SYNC_TRUST_PROXY: ${ORCNOTES_SYNC_TRUST_PROXY:-true}")
        );
    }

    #[test]
    fn then_its_build_context_from_its_own_folder_is_the_repository_root() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/sync");

        let context = folder
            .join(build_context())
            .canonicalize()
            .expect("the context exists");

        assert_eq!(
            context,
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .canonicalize()
                .expect("the repository root")
        );
    }
}

mod given_the_dockerfile {
    const DOCKERFILE: &str = include_str!("../../../deploy/sync/Dockerfile");

    #[test]
    fn then_every_base_image_is_pinned_by_digest() {
        let unpinned: Vec<&str> = DOCKERFILE
            .lines()
            .filter(|line| line.starts_with("FROM "))
            .filter(|line| !line.contains("@sha256:"))
            .collect();

        assert!(unpinned.is_empty(), "{unpinned:?}");
    }

    /// Writing the database afresh needs room for a temporary copy, which
    /// belongs on the volume the operator watches.
    #[test]
    fn then_sqlite_keeps_its_temporary_files_on_the_data_volume() {
        let sets = |line: &str| line.trim().trim_end_matches(" \\") == "SQLITE_TMPDIR=/data";
        assert!(DOCKERFILE.lines().any(sets));
    }
}
