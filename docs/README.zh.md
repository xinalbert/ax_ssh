[English](README.md) · [项目首页](../README.zh.md)

# AxSSH 文档导航

这里汇总 AxSSH 稳定的使用和工程文档。英文页面使用 `name.md`，对应的中文页面
使用 `name.zh.md`。

## 使用 AxSSH

英文与简体中文指南覆盖完整功能；其它语言提供与 README badge 对应的简明指南。

| 语言 | 指南 |
| --- | --- |
| English | [完整英文指南](usage.md) |
| 简体中文 | [完整使用指南](usage.zh.md) |
| 繁體中文 | [簡明使用指南](usage.zh-TW.md) |
| 日本語 | [簡易ガイド](usage.ja.md) |
| 한국어 | [빠른 사용 안내](usage.ko.md) |
| Deutsch | [Kurzanleitung](usage.de.md) |
| Español | [Guía breve](usage.es.md) |
| Français | [Guide rapide](usage.fr.md) |
| Português (Brasil) | [Guia rápido](usage.pt-BR.md) |
| Русский | [Краткое руководство](usage.ru.md) |
| Українська | [Короткий посібник](usage.uk.md) |
| English (United Kingdom) | [英式英语简明指南](usage.en-GB.md) |

## 参与开发

- [架构说明](architecture.zh.md)：所有权边界、事件流、传输安全契约和分阶段范围
- [开发说明](development.zh.md)：工具链、常用命令、修改规则和验证边界
- egui 迁移的实施顺序、交付范围与验收条件。 [egui 迁移计划](egui-migration/plan.zh.md)
- [行为覆盖率](coverage.zh.md)：可重复的 LCOV 测量及控制器/worker 测试边界

## 项目记录

- CSI/SGR、DEC VT、xterm、OSC 和 Unicode 的兼容矩阵、实施及验证记录。[Base 终端兼容性计划](project-implementation-tracker/notes/base/plan.md)
- [项目实施记录](project-implementation-tracker/current.md)：当前工作、决策、风险和验证状态
- [环境审计](project-env-audit/current.md)：仓库、依赖和本地工具链证据
