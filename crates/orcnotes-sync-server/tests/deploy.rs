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
