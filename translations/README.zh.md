[English](README.md)

# 界面翻译

使用 `translations/<locale>/egui.ftl` 中的 Fluent 消息。英文目录是回退和消息结构的基准。
每个语言目录的 `language.json` 声明原生语言名及语言别名。添加语言时在
`crates/axssh-app/src/app/i18n.rs` 登记 Fluent 目录；保留消息 ID、变量和属性。

```bash
cargo test -p axssh-app --lib --locked app::i18n::tests
```

旧版 PO 目录保留在 Git 历史中；桌面程序不再读取它们。
