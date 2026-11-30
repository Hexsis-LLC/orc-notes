mod given_the_core_crate {
    #[test]
    fn then_its_version_is_the_package_version() {
        assert_eq!(orcnotes_core::VERSION, env!("CARGO_PKG_VERSION"));
    }
}
