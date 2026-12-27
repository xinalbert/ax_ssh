[简体中文](README.zh.md)

# Interface translations

The desktop embeds Fluent messages from `translations/<locale>/egui.ftl`.
The English catalog is the fallback and defines the message structure.
Each `language.json` holds the native display name and language aliases.
When adding a locale, register its catalog in `crates/axssh-app/src/app/i18n.rs`.
Preserve message IDs, variables and attributes.

```bash
cargo test -p axssh-app --lib --locked app::i18n::tests
```

The previous PO catalogs remain in Git history. The desktop no longer reads them.
