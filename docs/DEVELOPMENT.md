# RelGraph 开发、构建与发布

本文记录技术实现、开发环境、从源码构建、安装包/便携版打包和发布资产。基本使用见 [README](../README.md)，详细功能与限制见 [FEATURES.md](FEATURES.md)，验证记录见 [VERIFICATION.md](VERIFICATION.md)。

## 环境与运行形态

- 面向 Windows 10/11 x64 的本地单机桌面应用，项目版本固定为 `0.1.0`。
- Rust `1.100` 工具链，edition 2024，MSVC 目标；首次构建需要访问 crates.io 下载依赖，运行时完全离线。
- 技术栈：GPUI Kit 1.1 / GPUI 0.3 负责窗口、组件和画布绘制；嵌入式 SurrealDB 4.1.4（`kv-surrealkv`）负责本地资料库；`rfd` 负责原生文件对话框。
- 仓库主页：<https://github.com/qux-bbb/relgraph>

## 源码结构

```
crates/
  relgraph-core    纯领域模型、校验、ChangeSet、投影/图谱几何、布局与视口数学、JSON 导入导出
  relgraph-store   LibraryBackend 端口、SurrealDB 适配器、后台存储线程（事务与导入校验）
  relgraph-app     GPUI 桌面界面、资料库/最近列表设置、表单与画布交互
docs/              功能细节、开发说明、验证记录与静态原型
installer/         NSIS 安装脚本
scripts/           应用图标生成、安装包构建等脚本
```

- 界面和领域层不出现 SurrealQL 或 SurrealDB SDK 类型。存储通过 `LibraryBackend` 端口接入；未来更换存储（例如 SQLite）是新增适配器、复用契约测试并通过 `.relgraph.json` 迁移资料，而不是重写界面或领域规则。
- SurrealDB 适配器在事务里检查修订号、删除不再存在的事实/人物/固定位置并写入变更，再提交；修订号不一致会回滚，因此同一资料库上的并发或过期写入不会覆盖新数据。
- 图谱是 GPUI `canvas` 手绘（背景点阵、边线/曲线/箭头、节点圆与高亮），文字标签用覆盖在画布上的普通 GPUI 元素绘制，兼顾中文字体清晰度和事件命中。
- 布局在独立线程运行并带代次号；快速切换筛选或布局时旧结果会被丢弃，不会回写过期位置。
- 关系网力导向布局位于 `crates/relgraph-core/src/layout.rs`，边线/标签绘制位于 `crates/relgraph-app/src/app/paint.rs` 与 `render.rs`。设计参数与回归断言见 [VERIFICATION.md](VERIFICATION.md)。
- 系统文件/文件夹选择对话框在独立线程运行，通过通道把结果交给 GPUI 后台轮询，避免同步系统消息循环重入 GPUI 状态。

## 开发运行与发布构建

```powershell
# 开发运行
cargo run -p relgraph-app

# 发布构建
cargo build --release -p relgraph-app
.\target\release\relgraph.exe
```

## Windows 安装包

安装包使用 NSIS 3（脚本位于 [relgraph-installer.nsi](../installer/relgraph-installer.nsi)）构建，要求 Rust 发布程序和 `makensis.exe`（默认查找 `Program Files (x86)\NSIS` 或 `Program Files\NSIS`）：

```powershell
# 重新构建 release 并生成安装包（输出到 dist\）
.\scripts\build-installer.ps1

# 已有最新 release 时只生成安装包
.\scripts\build-installer.ps1 -NoBuild

# 显式指定 makensis 路径
.\scripts\build-installer.ps1 -NoBuild -Makensis "C:\Program Files (x86)\NSIS\makensis.exe"
```

脚本读取 `Cargo.toml` 的 `workspace.package.version`，输出：

- `dist\RelGraph-<版本>-windows-x64-setup.exe`
- `dist\RelGraph-<版本>-windows-x64-SHA256.txt`

安装器特点：

- 中文安装向导，当前用户安装、不需要管理员权限；默认目录 `%LOCALAPPDATA%\Programs\RelGraph`。
- 安装 `relgraph.exe` 与 `uninstall.exe`，注册开始菜单入口、`App Paths` 和 Windows「已安装的应用」卸载项。
- 桌面快捷方式位于可选组件「桌面快捷方式」，默认勾选；完成页可勾选运行 RelGraph。
- 卸载只删除程序文件、快捷方式和安装相关注册表项，不删除 `文档\RelGraph` 或 `%LOCALAPPDATA%\RelGraph\settings.json`。
- 安装/升级前应先退出正在运行的 RelGraph；安装器不会强制终止正在运行的程序。
- 安装包和程序当前都没有代码签名。

## 便携版与发布资产

- 便携版 ZIP 使用普通 Deflate 压缩，包内目录为 `RelGraph-<版本>\relgraph.exe`；解压后直接运行，不需要安装或写入卸载信息。
- `v0.1.0` 的实际发布资产：安装包约 38.1 MiB、便携 ZIP 约 69.9 MiB、`SHA256SUMS.txt`；不再附未压缩裸 `relgraph.exe`。
- 压缩后体积明显小于约 212 MiB 的裸程序，是因为 Rust/GPUI/SurrealDB 产生的机器码、只读数据和展开表中存在大量可压缩模式；安装器使用整文件 LZMA，便携版使用兼容性更好的 Deflate ZIP。
- 版本号、tag、Release 的正式发布都需要单独确认；不要把本说明当成发布授权。

## 应用图标

- 设计母版：[app-icon.png](../crates/relgraph-app/assets/app-icon.png)（1024×1024 RGBA）。
- Windows 图标：[app-icon.ico](../crates/relgraph-app/assets/app-icon.ico)，内含 16、20、24、32、40、48、64、96、128、256 共 10 个尺寸。
- 资源脚本：[icon.rc](../crates/relgraph-app/assets/icon.rc) 把图标以资源组 ID 1 写入可执行文件；[build.rs](../crates/relgraph-app/build.rs) 在构建 Windows 目标时通过 `embed-resource` 嵌入。Windows 资源管理器直接读取可执行文件图标；GPUI 的 Windows 后端也会从当前模块加载图标 ID 1，用于窗口类、标题栏和任务栏图标。
- 重新生成资源（需要 Pillow 和 Windows 自带的 Segoe UI Black 字体）：

```powershell
python scripts/generate_app_icon.py
cargo build -p relgraph-app
```

## 内置示例与设计原型

- 示例源资产：`crates/relgraph-app/assets/sample.relgraph.json`。重新生成命令：
  `cargo run -p relgraph-core --example make_sample -- crates/relgraph-app/assets/sample.relgraph.json`
- 当前版本的真实界面截图保存在 `docs/screenshots/`（`family-tree.png`、`relationship-network.png`、`person-quick-add.png`、`quick-add-relation.png`），是从隔离临时用户配置下运行的发布版中打开的「示例 · 张氏一家」截取；截图只含示例虚构数据，裁去了系统标题栏与底部状态栏。
- 界面原型：`docs/prototype/relgraph-prototype.png` 和 `docs/prototype/index.html`。原型是设计与信息结构的静态展示，不是实际应用窗口截图；桌面程序由 Rust + GPUI 实时绘制并沿用同一套视觉语言。

## 质量检查

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p relgraph-app
cargo build --release -p relgraph-app
```

验证结果、验收边界和待手工复核项见 [VERIFICATION.md](VERIFICATION.md)。
