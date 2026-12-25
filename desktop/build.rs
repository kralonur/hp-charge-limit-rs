fn main() {
    // rust-i18n embeds the whole directory, including newly added languages.
    println!("cargo:rerun-if-changed=locales");
}
