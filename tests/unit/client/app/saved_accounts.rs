//! Unit tests of `src/client/app/src/saved_accounts.rs`; compiled into that module as its `tests` child.

use super::*;

fn account(login: &str, password: &str) -> Credentials {
    Credentials { login: login.into(), password: password.into() }
}

#[test]
fn written_accounts_read_back_the_same_in_their_places() {
    let mut accounts = SavedAccounts::default();
    accounts.set(0, Some(account("hero", " pass = word # ")));
    accounts.set(5, Some(account("#second", "şifre")));
    accounts.set(ACCOUNT_PLACE_COUNT, Some(account("nobody", "x")));
    assert_eq!(SavedAccounts::parse(&accounts.to_text()), accounts);
    assert_eq!(accounts.logins().collect::<Vec<_>>(), [Some("hero"), None, None, None, None, Some("#second")]);
    accounts.set(0, None);
    assert_eq!((accounts.at(0), accounts.at(5), accounts.at(9)), (None, Some(&account("#second", "şifre")), None));
}

#[test]
fn lines_that_are_no_accounts_are_skipped() {
    assert_eq!(SavedAccounts::parse("# comment\n\n0\ta\tb\n7\ta\tb\nx\ta\tb\n2\tonly-a-name\n3\t\tno-name\n"), SavedAccounts::default());
}

#[test]
fn an_accounts_file_that_is_not_there_holds_none_and_saving_makes_it() {
    let directory = std::env::temp_dir().join(format!("hyunasf-accounts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let file = AccountsFile::new(directory.join("accounts.conf"));
    let mut accounts = file.load().unwrap();
    assert_eq!(accounts, SavedAccounts::default());
    accounts.set(1, Some(account("hero", "secret")));
    file.save(&accounts).unwrap();
    assert_eq!(file.load().unwrap(), accounts);
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(file.path()).unwrap().permissions()) & 0o777, 0o600, "nobody else reads the passwords");
    std::fs::remove_dir_all(&directory).unwrap();
}
