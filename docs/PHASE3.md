# LinguaDesk 0.3.0 · Phase 3

## 使用

- 在 Live Subtitles 选择系统声音或麦克风，再选择 Windows 默认设备或指定设备。「仅测试电平」在本机打开所选设备。要向百炼发送麦克风音频，需单独确认麦克风发送说明。采集期间可按「麦克风静音」停传。
- 在 Settings 的「百炼热词」添加原词、译词和目标语言。启用且匹配本次目标语言的条目将通过 `session.translation.corpus.phrases` 随下一次连接发送。[百炼客户端事件](https://help.aliyun.com/zh/model-studio/live-translator-client-events)
- 在 History 开启「保存字幕到此设备」。保存默认关闭，开启后从下一次连接开始保存最终字幕。关闭保存立即停止当前连接写入。可按原文或译文搜索，复制单条或整段，删除单次会话或清除全部。
- SRT 使用百炼返回的音频流偏移，保留原文与译文。缺少起点或终点以及终点早于或等于起点的记录会跳过。每次云端连接单独保存，暂停后重新连接的时间轴也单独起算。过滤掉的静音不计入百炼音频流时间轴。[百炼服务端事件](https://help.aliyun.com/zh/model-studio/live-translator-server-events)

## 验证

| 命令或检查 | 结果 |
|---|---|
| `pnpm typecheck` | `tsc --noEmit` 通过 |
| `pnpm build` | Vite 转换 2224 个模块，构建通过 |
| `cargo fmt --check` | 退出码 0 |
| `cargo clippy --locked --all-targets -- -D warnings` | 退出码 0 |
| `cargo test --locked` | 11 passed，0 failed，5 ignored。包括 v1 设置迁移、按目标语言筛选热词、真实字幕事件入库、搜索、时间戳导出、关闭保存和清除历史 |
| `cargo test --locked --lib audio::tests -- --ignored` | 3 passed，0 failed，2.16 秒。默认麦克风静音时 PCM 为空、电平为零，停止后释放采集线程。系统声音的本机回环检查也通过 |
| `cargo test --locked --lib qwen::probe::live_glossary_sample -- --ignored --exact` | 使用北京工作空间与固定英语样本，最终译文含配置的「晨安问候」。1 passed，0 failed，5.63 秒 |
| `pnpm tauri build` | Windows x64 NSIS 0.3.0 安装包，5,767,387 字节。保留已知 GNU 链接器 manifest 合并警告 |

Rust 命令在 `src-tauri` 运行。热词真实测试读取 Windows 凭据管理器，需要设置 `LINGUADESK_PROBE_HOST`，发送固定英语样本，可能产生费用。

安装包 SHA-256 为 `6D98E96360DD82A02B5EA37765338DDAFA397CAF98EB61D514FDCB39A1DD6B83`。

实际对着选定麦克风讲话并检查云端字幕，以及在已安装的 Windows WebView2 中核对剪贴板和下载交互，仍待人工验收。
