# LinguaDesk

LinguaDesk 是 Windows 11 桌面语音与打字翻译应用。它通过阿里云百炼 Qwen 处理系统声音、指定应用的声音或麦克风输入，在独立悬浮窗中显示实时双语字幕。[1.3.0 正式版](docs/release-1.3.0.md)增加了独立的文字输入窗，修复了连续发言时双语字幕被遮挡的问题。项目基线见 [prd.md](prd.md)，版本变更见 [Changelog](CHANGELOG.md)。

## 开发阶段

| 阶段 | 已实现 | 交付与验证 |
| --- | --- | --- |
| Phase 1 · 桌面基础 | 主窗口、主题、系统托盘、全局快捷键、可置顶和穿透的字幕悬浮窗，以及 SQLite 桌面设置 | [Phase 1 交付记录](docs/PHASE1-REPORT.md) |
| Phase 2 · 实时翻译 | Windows 凭据管理器保存百炼 Key，WASAPI 系统声音采集，Qwen 3.8 实时翻译、双语字幕和会话控制 | [Phase 2 开发与验证记录](docs/PHASE2.md) |
| Phase 3 · 麦克风、热词与历史 | 麦克风选源、电平测试和静音，按目标语言管理热词，本地字幕历史、搜索与 SRT 导出 | [Phase 3 交付记录](docs/PHASE3.md) |
| Phase 4 · 稳定性与打包 | 有限重连、会话自动轮换、真实 Token 用量、默认设备切换恢复、休眠暂停、首次音频处理确认，以及 NSIS EXE 和 MSI 打包 | [Phase 4 发布前验收](docs/PHASE4.md) |

Phase 4 已通过使用固定音频样本的 60 分钟真实云端测试。干净 Windows 环境安装、升级路径和实际音源的完整桌面链路仍有实机验收项，详见 [Phase 4 发布前验收](docs/PHASE4.md#发布前人工门禁)。

## 使用

使用[打字翻译与独立输入窗](docs/release-1.3.0.md)时，在「打字翻译」页设置文字工作空间授权、目标语言、停顿时间、草稿保留和自动粘贴。全局快捷键默认留空。可在悬浮窗右上角单独调整背景不透明度。切换窗口默认保留草稿，按 Enter 立即翻译，Ctrl+Enter 复制并收起，Esc 清空退出。以下是语音字幕的使用方法。

1. 在 Settings 配置百炼连接，按需添加热词。
2. 在 Live Subtitles 选择系统声音、指定应用或麦克风。首次开始翻译前，阅读并确认音频处理说明。
3. 如需保留最终字幕，在 History 开启本机保存。已保存的字幕可以搜索、复制、删除或导出为 SRT。

字幕悬浮窗在双语模式下分别显示最新的原文和译文，每种语言最多显示三行。窗口缩小时自动减少行数。长段全文仍可在主窗口查看。

连接意外中断后最多退避重连三次，接近云端单连接的时长或用量阈值时自动轮换。重连期间的音频不会积压补发，字幕可能缺失。系统休眠或唤醒后需要手动继续。

在 Live Subtitles 可保存每场翻译的时长和 Token 上限，设为 0 即关闭对应上限。暂停期间不计时，继续、重连和轮换都沿用本场已用时长和用量。Token 使用量来自百炼的 `response.done`，达到 80% 时提示，到达任一上限时结束翻译。Token 上限按百炼已返回的用量执行，收尾的最终用量可能超过设定值。

已授权的会话可以从托盘开始、暂停、继续或停止。Alt+S 用于开始或停止，已暂停时按下会结束会话。需要用键盘暂停或继续时，可在 Settings 绑定单独的快捷键。

### 只采集指定应用的声音

1. 打开目标应用，在 Live Subtitles 点击「更改音频设置」，选择「系统声音 · 指定应用」。按程序名和 PID 选中目标并保存。找不到后台播放器时，先让它播放声音，再点击「刷新应用」。
2. 点击「仅测试电平」。让另一款应用持续播放，暂停目标应用时电平应回落，恢复播放后电平应再次变化。电平测试只在本机运行。
3. 停止测试，点击「开始」，核对授权弹窗里的应用和百炼工作空间。指定应用的授权与全部系统声音的授权分开。

Windows 按所选进程及其子进程采集，浏览器可能包含多个标签页。关闭窗口后程序可能仍在后台运行。目标进程退出后采集结束，不会切到全部系统声音或麦克风。应用重启后需重新选择并确认上传。

## 开发

需要 Node.js 22.12+、pnpm、Rust stable MSVC、Visual Studio C++ Build Tools / Windows SDK 和 WebView2 Runtime。

```powershell
pnpm install
pnpm tauri dev
```

`pnpm dev` 仅启动前端服务器。系统功能必须通过 Tauri 运行，普通浏览器不模拟后端状态。

```powershell
pnpm typecheck
pnpm build
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..
pnpm tauri build
```

`pnpm tauri build` 生成常规开发构建。Windows 自签名发行使用下面的命令。NSIS 默认按当前用户安装，MSI 的机器级安装需要管理员权限。

## Windows 自签名发行

```powershell
# 首次在开发者电脑初始化。再次运行会确认原证书仍可用。
pnpm release:windows:init-signing
# 每次发行执行
pnpm release:windows
```

初始化将 RSA 3072 位、有效期五年、代码签名用途的自签名证书保存在当前 Windows 账户的 `CurrentUser\My`。私钥不可导出。`scripts/windows/LinguaDesk-Publisher.cer` 由初始化生成，签名脚本用它确定发行者指纹。该证书文件保存在签名机本地。要沿用原发行者身份，请在保留原证书和私钥的 Windows 账户上打包。如果原私钥丢失或证书过期，应明确安排证书更换并通知收件人重新核对和导入。

发行构建使用根目录 `LinguaDesk-icon.ico` 并调用 Tauri 打包。Tauri 在嵌入安装包时调用签名钩子，使用 Windows Authenticode SHA-256 签署应用及安装产物。构建核对主程序、EXE 和 MSI 的签名后，将文件、公开 CER、证书安装及卸载 BAT、中文说明和 SHA-256 清单放入 `release/LinguaDesk-<版本>-windows-x64/`。已有同版本目录时先将其移走，以免覆盖。普通开发构建无须提前生成证书。

后续版本同步更新 Tauri 配置、`package.json`、`Cargo.toml` 和 `Cargo.lock` 的版本，继续运行发行命令，即可复用原证书。当前签名未加时间戳。完成构建后，应通过可信渠道单独提供证书 SHA-256 和 `SHA256SUMS.txt` 的哈希。向机器受信任根导入证书会影响该机器的所有用户。收件人可自主确认或撤销，不需要调整 Windows 防护设置。

长时云端检查需要已保存的 Windows 凭据与 `LINGUADESK_PROBE_HOST`：在 `src-tauri` 执行 `cargo test --locked --lib session::tests::cloud_soak_60_minutes -- --ignored --exact --nocapture`。它发送仓库内的固定合成英语 PCM，持续约一小时并产生云端用量，不读取麦克风或系统声音。请勿把此测试等同于完整桌面应用的音频端到端验收。报告写入 `docs/phase4-soak.json`。

## 桌面权限与本地数据

主窗口通过 Tauri 的受控命令管理设置、音频会话和字幕历史。悬浮窗权限限于读取状态、订阅事件以及拖动或缩放自身。应用命令权限由 `build.rs` 在构建时生成。

百炼 Key 保存在 Windows 凭据管理器。应用设置和启用后保存的字幕历史存储于本机 SQLite。日志由 Tauri 的应用日志目录管理。

透明度控制背景，保留文字可读性。每次启动 Overlay 默认隐藏，恢复锁定与样式偏好。窗口位置/大小当前不跨启动保存。全屏独占游戏可能遮挡置顶窗口，不能保证覆盖；多屏和 DPI 仍需真机测试。

## 目录

```text
src/
  app/                    主窗口路由与 Overlay 入口
  components/             共享字幕设置组件
  features/
    dashboard/            总览
    live-subtitles/       音频、会话、隐私确认与真实用量
    history/              字幕历史与 SRT 导出
    settings/             百炼凭据、热词、主题与快捷键
  hooks/                  状态订阅和错误处理
  stores/                 类型化 IPC 操作
  types/                  前后端共享数据契约
  styles/                 Tailwind 与主题样式
src-tauri/
  capabilities/           主窗口/悬浮窗权限
  permissions/            构建生成的应用命令 ACL
  migrations/             设置与 Phase 3 历史/热词迁移
  icons/                  Windows 应用图标
  src/
    main.rs, lib.rs        应用入口、生命周期、托盘
    commands/             受控 IPC
    core/                 错误类型、状态结构
    database/             SQLite 与迁移
    shortcuts/            解析、注册与事件分派
    audio/, qwen/, subtitles/, security/  采集、百炼协议、字幕、凭据
    live.rs, session.rs    桌面联动、有限重连与会话轮换
    power.rs, history.rs   Windows 休眠通知与字幕历史
tests/
  unit/, integration/, fixtures/        固定样本与真实脱敏事件（Rust 单测随模块）
docs/                     阶段验收报告、结构化测试结果和文件清单
```

## 依赖

依赖版本锁定在 `pnpm-lock.yaml` 与 `src-tauri/Cargo.lock`。React / TypeScript / Vite 用于前端；Tailwind 用于样式；lucide-react 用于图标；Tauri 2 API/CLI 用于桌面通信和构建。Rust 使用 Tauri 托盘与官方 global-shortcut 插件、serde/serde_json、thiserror、tracing、rusqlite bundled、wasapi、tokio、tokio-tungstenite、base64 与 zeroize。Windows 凭据和休眠通知使用 windows-sys。Phase 4 未新增第三方 crate，仅为 windows-sys 启用电源通知及测试进程内存采样所需功能。
