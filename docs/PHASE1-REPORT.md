# Phase 1 交付记录

日期：2026-12-04（Asia/Shanghai）。基线：原始 `prd.md` v1.3，34599 字节，保持不变。初始目录只有该文件，没有覆盖任何现有项目文件。

## 实现范围

已建立 PRD 第 14 节目录。完成 Tauri 2 + React + TypeScript + Rust、Tailwind、四页面框架、浅深主题、托盘后台常驻、可配置全局快捷键、独立透明字幕窗口、受控 IPC / 定向事件、窗口 capabilities、统一错误与 tracing 日志、SQLite 初始迁移及损坏保留恢复。

Overlay 默认置顶且 `focused(false)` / `focusable(false)`，支持拖动、右下角缩放、背景透明度、字体/字号/行距设置；锁定调用 `set_ignore_cursor_events(true)` 并禁用缩放。空状态明确标注尚无字幕。解锁入口不依赖被穿透的窗口。

未实现或调用 Qwen、音频采集、OCR、划词/文字翻译或任何其他云厂商。没有假字幕、模拟会话或伪造 fixture。翻译相关操作明确禁用或提示 Phase 2 尚未接入。

目录和依赖原因见根目录 README，完整新增文件清单见 `FILES.txt`。两个依赖锁文件均已生成。

## pnpm install

通过，退出码 0。最终输出：`Already up to date`、`Lockfile passes supply-chain policies`、`Done in 69ms using pnpm v12.25.1`。完整输出见 `install.txt`。

首次沙箱执行不能写入系统 pnpm 缓存；通过执行权限机制重试成功。最初 Vite 6 的 esbuild 安装脚本需显式允许；最终依赖更新为当前稳定版本，已不依赖该构建脚本，临时许可配置已移除。

## pnpm typecheck

通过，退出码 0。输出 `$ tsc --noEmit`，无诊断。见 `typecheck.txt`。

## pnpm build

通过，退出码 0。Vite 8.4.1：`2220 modules transformed`、`built in 389ms`。产物 HTML 0.39 kB、CSS 10.27 kB、JS 252.57 kB（gzip 78.45 kB）。见 `frontend-build.txt`。

## cargo fmt --check

通过，退出码 0，无格式差异输出。命令通过 `--manifest-path src-tauri/Cargo.toml` 从根目录运行。

## cargo clippy

通过，退出码 0。使用更严格命令 `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`，最终输出 `Finished dev profile ... in 19.54s`，见 `clippy.txt`。

## cargo test

通过，退出码 0：`4 passed; 0 failed`，测试覆盖无效字幕参数、快捷键解析/重复校验、幂等迁移/设置读写、损坏数据库原文件保留及重建。main 和 doc-tests 各 0 项。完整输出见 `cargo-test.txt`。

本机默认工具链为 Rust 1.100.1 / `x86_64-pc-windows-gnu`，首次模板动态库链接遇到 `export ordinal too large: 99950`；桌面应用已改为仅生成所需 `rlib`，测试随后通过。失败记录保存在 `cargo-test-initial-gnu-failure.txt`。GNU 测试链接仍输出 `.rsrc merge failure: multiple non-default manifests` 警告；没有隐藏该输出。正式 Windows 开发建议采用 README 所列 MSVC 工具链。

## Windows Tauri build

命令：`pnpm tauri build`。首次成功，退出码 0：`Finished release profile ... in 4m 47s`、`Finished 1 bundle`，生成 5.07 MiB NSIS 安装包。完整输出保留在 `tauri-build-first.txt`，最终源文件复建记录见 `tauri-build.txt`。GNU release 链接也有相同 manifest 合并警告，应用仍成功构建并实际启动；建议后续在 MSVC 环境复核。

产物：`src-tauri/target/release/linguadesk.exe`；`src-tauri/target/release/bundle/nsis/LinguaDesk_0.1.0_x64-setup.exe`。

最终源码复建成功，退出码 0，release 耗时 34.23s，`Finished 1 bundle`；最终安装包 5.08 MiB（5,322,522 字节）。SHA-256：`3BC3C8D9D21E1B732057F3AED16F35C61E21E81B5E96C1369DC9184838DEF8E3`。本次内置前端构建也通过（2220 modules，307ms）。

## 自动桌面冒烟检查

使用 computer-use 对本机实际 release 程序操作，确认：主窗口启动并展示 Dashboard，Live Subtitles 页面可切换；点击显示悬浮窗后独立透明窗口出现，内容为“尚无字幕 / 未连接”；Alt+L 锁定及解锁时主窗口按钮和 Overlay 文案同步；Alt+H 隐藏字幕；Alt+F4 关闭主窗口后窗口从列表消失，应用进程仍存活。

检查结束清理了本次测试进程。没有把程序退出清理当成托盘退出验收；未验证点击穿透底层应用、焦点保持、拖动/缩放、快捷键冲突、多屏 DPI 或安装卸载，因此仍保留以下人工门禁。

## 人工 Windows 11 验收清单

- [ ] 打开四个页面，确认显示“未配置 / 未连接”，开始/暂停/停止没有伪装成可用；无字幕和会话数据。
- [ ] 测试系统/浅色/深色主题，820×560 最小尺寸下滚动和控件可用。
- [ ] 关闭主窗口后进程仍驻留托盘；托盘和 Alt+D 可恢复窗口；托盘退出彻底结束进程。
- [ ] Alt+H 显示/隐藏 Overlay；在记事本输入时操作快捷键，确认 Overlay 显示不夺取键盘焦点。
- [ ] 拖动、右下角缩放、透明度、字体/字号/行距立即生效；重启后样式、主题、快捷键保留，Overlay 默认隐藏。
- [ ] Alt+L 锁定后，鼠标能点击下层应用；分别通过主窗口、托盘、Alt+L 解锁，并恢复拖动/缩放。
- [ ] 自定义快捷键生效，旧快捷键注销；重复/无效/其他应用占用时提示，原有配置可继续使用；退出后快捷键被释放。
- [ ] 主窗口与 Overlay 的显示、锁定、样式状态保持同步，连续操作不挂起。
- [ ] 多屏移动和 100%/125%/150% DPI，浏览器视频、无边框游戏及全屏应用；全屏独占遮挡属于系统限制。
- [ ] 正常退出后备份并破坏测试数据库再启动，确认保留损坏文件、显示恢复提示，桌面功能可用。
- [ ] 检查 app_data_dir 中仅有非敏感 app_settings，app_log_dir 日志正常轮换；无音频、密钥或云端会话记录。

这些条目是人工门禁，不能仅凭编译或单元测试宣称完成。窗口位置/大小目前不跨启动保存；安装包尚未签名。发布质量、性能指标与 60 分钟长稳验证不在 Phase 1 完成声明内。

## Phase 2 实施计划（尚未执行）

1. **A：先完成最小协议验证。** 对照最新 Qwen 3.8 官方事件文档实现地域/Host/Workspace/模型配置、Windows Credential Manager 密钥存取及不启动采集的测试连接；等待 `session.updated` 后用固定音频样本验证完整会话。将真实脱敏服务端 JSON 存入 `tests/fixtures/`，确认 source_language 路径和原文/译文关联 ID；未通过不得进入 B/C。
2. **B：系统声音链路。** WASAPI Loopback 设备枚举、共享模式采集及等待超时、声道转换/16 kHz 重采样/PCM16、RMS + Hangover、可取消任务和有界队列；覆盖静音、独占模式与拔插异常。音频本地测试不上传。
3. **C：字幕闭环。** 实现流式 append 和基于真实 fixture 的事件解析、乱序/重复幂等字幕状态机、双语/单语渲染；接通开始/暂停/停止和托盘快捷键，暂停立即停采停传，停止有界等待收尾并释放资源。进行真实英文视频→中文字幕实测，以及错误 Key/Host 和权限错误验证。

Phase 2 验收包括真实协议 fixture、重采样/静音门限/字幕状态机单测、全量构建及 Windows 实机云端测试；仍不提前实现 Phase 3 麦克风、热词和字幕历史。
