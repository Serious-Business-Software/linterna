use xtask::gate::remote::{TRUSTED_REF, TRUSTED_URL, ls_remote_args};

#[test]
fn the_trusted_lookup_authenticates_through_a_fixed_helper_only() {
    let args = ls_remote_args();
    // The empty helper clears any inherited helper list; then the GitHub CLI helper is the only one, so a private
    // canonical repository is readable while global and system git config stay ignored.
    assert_eq!(
        args,
        vec![
            "-c",
            "credential.helper=",
            "-c",
            "credential.helper=!gh auth git-credential",
            "ls-remote",
            TRUSTED_URL,
            TRUSTED_REF,
        ]
    );
}
