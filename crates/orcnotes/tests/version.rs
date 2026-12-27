mod support;

mod given_the_built_cli {
    use super::*;

    #[test]
    fn when_asked_for_its_version_then_it_prints_the_package_version() {
        let env = support::Env::without_skill();

        let run = env.ok(&["--version"]);

        assert!(run.stdout.contains(env!("CARGO_PKG_VERSION")));
    }
}
