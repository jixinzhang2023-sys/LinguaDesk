# LinguaDesk
## Windows 实时语音翻译桌面应用
### 产品需求与技术开发规格书（PRD + Technical Design）

- 文档版本：1.3
- 项目代号：LinguaDesk
- 目标平台：Windows 11 x64
- 开发工具：OpenAI Codex
- 桌面框架：Tauri 2
- 前端：React + TypeScript
- 后端：Rust
- 核心云服务：阿里云百炼 Qwen-LiveTranslate-Realtime
- 默认模型：`qwen3.8-livetranslate-flash-realtime`
- 首选协议：WebSocket
- 产品范围：实时语音识别、实时语音翻译、双语字幕悬浮显示
- 明确排除：OCR、屏幕文字识别、划词翻译、独立文字翻译、多供应商接入

> 本文档是 LinguaDesk 当前开发的唯一产品和技术基线。旧版中关于腾讯云、其他云厂商、自定义翻译 API、OCR、划词翻译的设计不再适用。

---

# 1. 项目概述

## 1.1 产品定位

LinguaDesk 是一个运行于 Windows 11 的轻量级实时语音翻译工具。

它从 Windows 系统播放设备或麦克风采集音频，将音频流通过 WebSocket 发送至阿里云百炼 Qwen 实时语音翻译服务，接收原文识别和目标语言译文，并在桌面悬浮窗口中显示字幕。

典型用途：

- 观看 Netflix、YouTube、流媒体视频时显示中文字幕。
- 玩没有中文本地化的游戏时显示中文翻译。
- 参加 Teams、Zoom 等线上会议时辅助理解对方发言。
- 收听播客、课程、直播或其他外语音频。

LinguaDesk 不负责视频画面识别，不读取屏幕文字，不修改其他应用，不注入游戏进程。

## 1.2 产品原则

1. **聚焦语音翻译**：第一版只做好音频采集、实时语音翻译和字幕展示。
2. **单一云服务商**：第一版只接入阿里云百炼 Qwen，不实现腾讯云或其他 Provider。
3. **优先使用一体化实时翻译 API**：由 Qwen 服务完成语音理解、原文识别和目标语言翻译，客户端不再串联独立 ASR 和 MT 请求。
4. **桌面能力本地实现**：音频采集、设备选择、窗口管理、快捷键和字幕排版由 Windows 客户端实现。
5. **密钥安全**：长期 API Key 只保存在 Windows Credential Manager，不进入前端。
6. **隐私与成本默认保护**：默认不保存原始音频；只有用户主动开始实时翻译且检测到有效音频时才向云端发送音频。
7. **轻量常驻**：暂停或停止翻译后立即停止采集、释放音频资源并按需关闭或保活会话。
8. **先做真实链路**：不以静态模拟字幕或假数据冒充已接通云端服务。

---

# 2. 核心用户场景与功能范围

## 2.1 场景 A：电脑系统声音实时翻译

用户在电脑上播放外语视频、电影、游戏或直播。

工作流程：

1. 用户启动 LinguaDesk。
2. 选择“系统声音”作为音频来源。
3. 选择源语言模式（自动识别或指定语言）。
4. 选择目标语言，默认简体中文。
5. 点击开始。
6. 应用通过 WASAPI Loopback 捕获当前 Windows 播放设备的音频。
7. 经本地静音门限过滤无声片段后，将有效音频转换为 Qwen API 所需的 PCM 格式。
8. 通过 WebSocket 持续发送音频数据。
9. 接收原文识别增量和译文增量。
10. 在悬浮字幕窗口中实时显示。
11. 用户可**暂停**（立即停止音频采集与云端发送，保留当前字幕与历史）、**停止**（结束会话并释放资源）、**冻结/隐藏字幕**（纯 UI 行为，不影响后台翻译）。

验收要求：

- 不需要修改 Netflix、浏览器、游戏或播放器的音频输出设置。
- 能采集默认播放设备声音，支持手动选择其他播放设备。
- 字幕增量更新，不闪烁、不重复堆叠。
- 暂停或停止后不再向云端上传音频。

## 2.2 场景 B：麦克风实时翻译

用户在 Teams、Zoom、线下交流或课程中，希望翻译麦克风采集到的声音。

工作流程与系统声音模式一致，音频来源改为麦克风。

要求：

- 可以选择默认麦克风或指定麦克风，显示输入电平。
- 支持静音和设备切换。
- 麦克风权限或设备不可用时显示明确提示。
- 列入 Phase 3，在系统声音核心闭环稳定后实现。

## 2.3 场景 C：双语字幕

字幕显示模式：

- 双语：原文在上，译文在下（默认）。
- 仅译文：只显示目标语言。
- 仅原文：只显示识别文本，便于测试识别质量。

字幕必须区分临时增量和最终文本。临时文本可以原位更新，但不能每收到一个增量就创建新的字幕段落。

## 2.4 功能优先级

| 模块 | 功能 | 优先级 | 所属阶段 |
|---|---|---|---|
| 桌面基础 | Tauri 主窗口、托盘、后台常驻、全局快捷键 | P0 | Phase 1 |
| 字幕窗口 | 独立悬浮窗、置顶、拖动、透明度、鼠标穿透 | P0 | Phase 1 |
| 配置安全 | 阿里云 API Key 安全保存、地域/Workspace/模型配置 | P0 | Phase 2 |
| 音频 | WASAPI 系统声音采集、重采样、静音门限 | P0 | Phase 2 |
| 云服务 | 阿里云百炼 Qwen 实时语音翻译 WebSocket | P0 | Phase 2 |
| 字幕 | 原文/译文流式更新、双语/单语切换 | P0 | Phase 2 |
| 音频 | 麦克风采集与输入电平 | P1 | Phase 3 |
| 字幕 | 字幕历史与 SRT 导出 | P1 | Phase 3 |
| 体验 | 热词/术语映射 | P1 | Phase 3 |
| 稳定性 | 断线有限重连、长会话轮换、设备拔插恢复 | P1 | Phase 4 |
| 发布 | 安装包、升级、卸载、60 分钟长稳验证 | P1 | Phase 4 |
| 体验 | 开机启动、使用量统计 | P2 | Phase 4 / 后续 |

---

# 3. 技术选型与系统架构

## 3.1 技术栈

| 层级 | 技术 | 用途 |
|---|---|---|
| 桌面框架 | Tauri 2 | Windows 桌面应用（多窗口与 `capabilities/` 权限管理） |
| 前端 | React + TypeScript | 主窗口和悬浮字幕 UI |
| 样式 | Tailwind CSS | UI 样式 |
| UI 组件 | shadcn/ui 或轻量自定义组件 | 表单、菜单、设置 |
| 后端 | Rust | 音频采集、WebSocket、系统集成 |
| 系统音频 | Windows WASAPI Loopback | 捕获电脑播放声音 |
| 麦克风 | Windows WASAPI Capture | 捕获麦克风声音 |
| 音频处理 | Rust 音频 Pipeline | 声道转换、重采样、静音门限、PCM16 编码 |
| 网络 | WebSocket over TLS | 连接阿里云百炼 |
| 数据库 | SQLite | 设置、字幕历史 |
| 密钥 | Windows Credential Manager | 安全保存 API Key |
| 日志 | tracing | 诊断和脱敏错误日志 |
| 安装 | Tauri bundler | Windows MSI/EXE 安装包 |

开发时使用当前稳定版依赖。Codex 必须查阅当前 Tauri 2、Rust crate 和阿里云官方文档，不得盲目复制旧版示例。

## 3.2 架构总览

```text
                         LinguaDesk
                              |
             +----------------+----------------+
             |                                 |
         React UI                         Rust Backend
             |                                 |
      +------+-------+          +--------------+--------------+
      |              |          |              |              |
   Main Window   Overlay UI  Audio Engine  Qwen Client    Storage
                                   |              |             |
                            WASAPI Loopback    WebSocket       SQLite
                            Microphone         TLS             |
                                   |              |       Credential
                            Audio Pipeline       |       Manager
                            (Resample + Gate)    |
                                   |              |
                                   +---- PCM ----+
                                                  |
                                       Alibaba Cloud Model Studio
                                                  |
                                    Qwen LiveTranslate Realtime
                                                  |
                                Source Transcript + Translation
                                                  |
                                         Subtitle Manager
                                                  |
                                    Tauri Event (emit_to)
                                                  |
                                         Floating Overlay
```

## 3.3 关键架构原则

- React 不直接连接 Qwen WebSocket。
- API Key 不进入前端状态、LocalStorage、IndexedDB 或普通配置文件。
- Rust 后端负责密钥读取、WebSocket 握手、音频传输和事件解析。
- 音频采集与网络传输必须异步运行，互不阻塞。
- UI 通过 Tauri Event（按窗口目标使用 `emit_to` 或统一状态广播）与受控 Command 接收状态和字幕事件；Tauri 2 窗口权限需在 `src-tauri/capabilities/` 中显式声明。
- 云端事件必须先转换为应用内部统一事件，再交给 UI。
- Qwen 模型版本和 API Host 必须配置化，不能散落硬编码在 UI 中。
- 第一版只实现 `AlibabaQwenLiveTranslateProvider`，不建立多厂商 Provider 管理系统。

---

# 4. 阿里云百炼 Qwen 接入规格

## 4.1 产品选择

第一版使用：

- 产品：阿里云百炼 Model Studio。
- API：Qwen-LiveTranslate-Realtime。
- 接入协议：WebSocket。
- 默认模型：`qwen3.8-livetranslate-flash-realtime`。
- 默认输入模态：仅音频（`["audio"]`）。
- 默认输出模态：仅文本（`["text"]`）。
- 默认目标语言：简体中文（`zh`）。

注意：本项目不将 Qwen LiveTranslate 与 Qwen Audio ASR、普通 Chat Completions 或其他 Omni Realtime 接口混用。

## 4.2 模型与版本策略

默认模型 ID：`qwen3.8-livetranslate-flash-realtime`

要求：

1. 模型 ID 放在 Provider 配置中，不在代码中到处硬编码。
2. 连接前检查模型配置非空；不可用或无权限时显示可读错误。
3. `qwen3.5` 与 `qwen3.8` 的配置及事件字段存在差异，第一版只针对 3.8 事件结构实现和测试，不允许仅改模型 ID 就假设跨版本协议兼容。

## 4.3 地域、API Host 与 WebSocket 地址

官方接入文档列出的地域与站点对应关系：

- **中国站（阿里云百炼，北京）**：`{WorkspaceId}.cn-beijing.maas.aliyuncs.com`（参考 `help.aliyun.cn`）
- **国际站（Alibaba Cloud Model Studio，新加坡）**：`{WorkspaceId}.ap-southeast-1.maas.aliyuncs.com`（参考 `www.alibabacloud.com`）

WebSocket 地址结构：

```text
wss://{API_HOST}/api-ws/v1/realtime?model=qwen3.8-livetranslate-flash-realtime
```

配置字段：

| 字段 | 必填 | 说明 |
|---|---|---|
| api_key | 是 | 百炼 API Key，仅存 Credential Manager |
| workspace_id / api_host | 按控制台要求 | 业务空间和对应 API Host |
| region | 是 | 例如 `cn-beijing` 或 `ap-southeast-1` |
| model_id | 是 | 默认 `qwen3.8-livetranslate-flash-realtime` |
| target_language | 是 | 默认 `zh` |
| source_language | 否 | 留空时使用模型自动识别 |
| output_mode | 是 | 第一版固定 `text` |
| input_sample_rate | 是 | 默认 `16000` Hz PCM16 |
| glossary | 否 | 源词到目标词的热词映射 |

实际 API Host、Workspace ID、模型开通状态必须以用户百炼控制台显示为准，不得根据 IP 或系统语言自动猜测地域。

## 4.4 鉴权

WebSocket 握手请求头：

```http
Authorization: Bearer <DASHSCOPE_API_KEY>
```

要求：

- 仅使用 TLS WebSocket（`wss://`），不将密钥拼入 URL Query String。
- API Key 由 Rust 后端在建立连接时从 Windows Credential Manager 读取。
- 不将密钥写入日志、错误信息、诊断包或 SQLite。
- 提供“测试连接”功能，但测试连接不得启动麦克风或系统声音采集。

## 4.5 WebSocket 会话生命周期与长会话轮换

按官方流程实现：

```text
Rust 建立 WSS 连接
        |
        v
收到 session.created
        |
        v
发送 session.update
        |
        v
收到 session.updated ──> 允许发送音频（期间维持 Ping/Pong 心跳）
        |
        v
持续发送 input_audio_buffer.append 与接收增量事件
        |
        +──> [接近单会话上限 / 长时间静音间隙] ──> 平滑轮换新会话
        |
        v
用户点击暂停或停止
        |
        v
发送 session.finish ──> 等待 session.finished（或超时）──> 关闭 WSS 并释放资源
```

关键约束：

1. 收到 `session.created` 不代表配置生效，必须等待 `session.updated` 后才发送音频。
2. **心跳保活**：当触发本地静音门限长时间未发送音频帧时，定时发送 WebSocket Ping（或按服务端空闲超时策略处理），避免连接被网关意外断开。
3. **长会话无感轮换**：`qwen3.8-livetranslate-flash-realtime` 存在单会话上下文窗口限制（公开规格约 53,248 tokens）。当累计时长或 `usage` 接近阈值且检测到语音停顿（`speech_stopped`）时，主动发送 `session.finish` 收尾并无缝开启新会话接管，确保 60 分钟以上连续翻译不中断；若收到上下文超限 `error`，也应自动重建新会话而非直接报错退出。
4. 用户暂停或停止时，优先发送 `session.finish` 并等待 `session.finished`（设置合理超时，如 2–3 秒）后关闭连接，避免丢失最后一句译文。

## 4.6 会话配置

```json
{
  "type": "session.update",
  "session": {
    "input_modalities": ["audio"],
    "output_modalities": ["text"],
    "audio": {
      "input": {
        "format": {
          "type": "pcm",
          "sample_rate": 16000
        },
        "turn_detection": {
          "type": "speaker_detection",
          "threshold": 0.5
        }
      }
    },
    "translation": {
      "language": "zh",
      "corpus": {
        "phrases": {
          "Conditional Access": "条件访问"
        }
      }
    }
  }
}
```

说明：

- `output_modalities: ["text"]` 仅返回文字字幕，不请求译音，不启用声音克隆，不发送视频帧，不调用 Omni 的 `response.create` 流程。
- 用户手动指定 `source_language` 时对应的精确 JSON 字段路径，必须在 Phase 2 最小验证阶段对照最新官方客户端事件文档实测确认后再固化，不得猜测。

## 4.7 音频发送事件

```json
{
  "type": "input_audio_buffer.append",
  "audio": "<BASE64_PCM_AUDIO>"
}
```

要求：

- `audio` 为 Base64 编码的 16 kHz / 单声道 / PCM16 字节。
- 分块流式发送，每个数据块附带时间戳和内部序号，使用有界队列。
- 禁止把原始音频数据或 Base64 写入普通日志。

## 4.8 必须处理的服务端事件

针对 `qwen3.8-livetranslate-flash-realtime`，至少处理：

| 事件 | 用途 | 应用动作 |
|---|---|---|
| `session.created` | 服务端创建会话 | 保存 session ID |
| `session.updated` | 会话配置生效 | 允许发送音频 |
| `error` | API 错误 | 映射为用户可读错误或触发轮换/重连 |
| `input_audio_buffer.speech_started` | 检测到语音开始 | 创建/标记字幕片段 |
| `input_audio_buffer.speech_stopped` | 检测到语音结束 | 标记语音段结束（可作为会话轮换安全点） |
| `conversation.item.input_audio_transcription.delta` | 原文增量 | 追加到对应原文片段 |
| `conversation.item.input_audio_transcription.completed` | 原文最终结果 | 固化原文 |
| `response.text.delta` | 译文增量（文本输出模式） | 追加到对应译文片段 |
| `response.text.done` | 译文最终结果 | 固化译文 |
| `session.finished` | 会话结束 | 完成收尾 |

实现注意：

- 原文与译文可能异步乱序到达，需在 **Phase 2 最小握手验证** 时抓取并保存真实的脱敏事件 JSON 样本至 `tests/fixtures/`，明确 `item_id`、`response_id`、`speaker_id` 等关联字段后再编写字幕状态机。
- `delta` 为增量追加，不得覆盖已接收内容；`completed` / `done` 用于校正并固化临时文本。

---

# 5. 音频采集与处理

## 5.1 音频来源

第一版提供两种独立输入模式（不同时混音）：

1. 系统声音（Phase 2）：WASAPI Loopback。
2. 麦克风（Phase 3）：WASAPI Capture。

## 5.2 系统声音采集（WASAPI Loopback）

要求：

- 默认选择 Windows 默认播放设备，支持手动切换，不修改系统默认播放设备，无需虚拟声卡。
- 支持常见 44.1 kHz / 48 kHz 及 float32/PCM/立体声设备原生格式。
- **无音频流超时兜底**：部分 Windows 音频驱动在系统完全静音时不触发 WASAPI 数据就绪事件，采集循环必须设置合理的等待超时与状态心跳，防止线程阻塞或无法响应停止信号。
- **设备异常与独占模式处理**：支持设备拔出/切换后的错误恢复；若设备被其他应用以“WASAPI 独占模式”占用导致共享模式 Loopback 失败，需返回明确错误提示。

## 5.3 麦克风采集（Phase 3）

- 选择默认或指定麦克风，实时显示输入电平，支持本地静音。
- 设备拔出后提示并停止发送；未点击开始前绝不在后台打开麦克风。

## 5.4 音频格式转换与静音门限

处理链路：

```text
WASAPI Capture
      |
      v
Device Native Format
      |
      v
Channel Conversion / Downmix (Mono)
      |
      v
Resampling (to 16 kHz)
      |
      v
Silence Gate (RMS 门限 + 300–500ms Hangover)
      |
      +── [持续静音] ──> 停止推送，UI 显示“等待音频输入”
      |
      v [有效音频]
PCM16 Encoding ──> Bounded Audio Queue ──> Base64 + WSS
```

内部统一结构：

```rust
pub struct AudioChunk {
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub pcm_data: Vec<u8>,
}
```

要求：

- 采集回调不得执行网络请求；重采样和编码不得阻塞 UI 线程。
- 使用有界通道（bounded channel），过载时按策略丢弃最旧音频或安全停止并提示，禁止延迟无限累积。
- 暂停/停止时立即取消任务并释放 WASAPI 资源。

## 5.5 音频质量诊断

主窗口显示当前音频来源、设备、输入电平、采样率、采集状态、WebSocket 状态及最近一次错误，并提供纯本地的“音频测试”（仅显示电平，不上传）。

---

# 6. 字幕系统与悬浮窗口

## 6.1 字幕数据结构

```rust
pub struct SubtitleSegment {
    pub id: String,
    pub provider_item_id: Option<String>,
    pub speaker_id: Option<String>,
    pub source_text: String,
    pub translated_text: String,
    pub source_language: Option<String>,
    pub target_language: String,
    pub status: SubtitleStatus,
    pub start_time_ms: Option<u64>,
    pub end_time_ms: Option<u64>,
    pub created_at: i64,
}

pub enum SubtitleStatus {
    Listening,
    Partial,
    Final,
    Failed,
}
```

服务端未提供可靠时间戳或说话人 ID 时保持 `None`，不得编造。

## 6.2 事件关联

- 使用服务端消息项 ID 建立字幕片段索引，支持译文先于原文到达时的占位创建。
- 收到最终事件后标记 `Final`，重复事件幂等处理。
- UI 列表以 `segment.id` 为 key 原位更新，避免整段重建闪烁。

## 6.3 字幕展示控制

- 模式：双语（默认，原文在上、译文在下）/ 仅译文 / 仅原文。
- **冻结显示（UI 行为）**：仅暂停界面文字滚动，不影响或需明确区别于主控的“暂停翻译”。
- 清空当前字幕、显示/隐藏悬浮窗。

## 6.4 Live Subtitle Overlay

独立无边框悬浮窗口：

- 默认置顶、**不抢键盘焦点**。
- 支持拖动、调整大小、透明度、字体/字号/行距设置。
- **窗口锁定与鼠标穿透**：开启“锁定窗口”时自动启用鼠标点击穿透（`set_ignore_cursor_events(true)`），避免看视频或玩游戏时误触挡住底层操作；可通过托盘菜单、主窗口或全局快捷键解锁。
- 支持多显示器与 Windows DPI 缩放。
- 全屏独占模式游戏若被系统层遮挡属于 Windows 限制，需在文档中说明，不得宣称必然覆盖。

## 6.5 字幕历史（Phase 3）

- 按会话保存字幕，支持搜索、复制单条/整段、导出 SRT、删除单次或全部历史，支持关闭自动保存。

---

# 7. UI/UX 设计

## 7.1 设计定位

现代 Windows 11 原生视觉风格（Fluent Design、圆角、浅色/深色模式），操作聚焦“开始翻译”和“字幕显示”。

## 7.2 主窗口

建议默认尺寸：`1000–1100 px` × `680–760 px`（最小 `820 × 560 px`）。

侧边栏仅包含：Dashboard、Live Subtitles、History、Settings（严禁出现 OCR、Translate、多供应商入口）。

## 7.3 Dashboard

显示大型“开始实时翻译”按钮、当前音频来源与设备、当前 Qwen 模型与连接状态、源/目标语言、最近一次会话、API 配置引导。

## 7.4 Live Subtitles 页面

包含音频来源（系统声音/麦克风）、设备选择、输入电平、源/目标语言、**开始 / 暂停（停采停传） / 停止（结束会话）**、WebSocket 状态、双语/单语切换、悬浮窗开关与锁定开关、清空字幕、当前会话时长。

## 7.5 Settings 页面

分组：Alibaba Cloud（地域、API Host、Workspace、API Key、模型）、Language、Audio（含静音门限开关/灵敏度）、Subtitles、Shortcuts、Privacy、General。

## 7.6 系统托盘

显示运行状态，支持打开主窗口、开始/暂停/停止翻译、显示/隐藏与锁定/解锁悬浮窗、退出应用（退出前必须停止音频、结束会话并释放资源）。

---

# 8. 快捷键与后台行为

默认快捷键建议：

| 快捷键 | 功能 |
|---|---|
| `Alt + S` | 开始/停止实时翻译 |
| `Alt + H` | 显示/隐藏字幕 |
| `Alt + L` | 锁定/解锁悬浮窗（鼠标穿透） |
| `Alt + D` | 打开主窗口 |
| `Escape` | 关闭当前设置弹窗（不停止翻译） |

要求：支持自定义、启动冲突检测与退出注销；未配置 API Key 时不得静默启动云端会话；电脑从睡眠恢复后不得在未提示的情况下自动恢复上传音频。

---

# 9. 数据库设计

使用 SQLite，仅保存非敏感配置与用户允许保存的字幕记录。

- **Phase 1 建表**：`app_settings`（`key`, `value`, `updated_at`）。API Key 严禁入库。
- **Phase 3 增量迁移**：
  - `subtitle_sessions`（`id`, `audio_source`, `source_language`, `target_language`, `model_id`, `region`, `started_at`, `ended_at`, `duration_ms`）
  - `subtitle_segments`（`id`, `session_id`, `provider_item_id`, `source_text`, `translated_text`, `speaker_id`, `start_time_ms`, `end_time_ms`, `status`, `created_at`）
  - `glossary_terms`（`id`, `source_term`, `translated_term`, `source_language`, `target_language`, `enabled`）

数据隐私要求：使用版本化 migration；关闭历史记录时不落库字幕；数据库损坏时允许重建，不得导致应用无法启动。

---

# 10. 安全、隐私与错误处理

## 10.1 API Key 安全

使用 Windows Credential Manager，严禁写入 `tauri.conf.json`、`.env`、前端状态、SQLite、日志、诊断包或 URL 参数。

## 10.2 音频隐私

未点击开始前不采集、不建连；暂停或停止后立即释放；默认不保存原始音频；首次启用实时翻译时显示数据处理说明并由用户确认。

## 10.3 错误映射

| 内部错误 | 用户提示 |
|---|---|
| `MissingApiKey` | 请先配置阿里云百炼 API Key |
| `InvalidApiKey` | API Key 无效或无权限，请检查百炼控制台 |
| `WorkspaceNotFound` | Workspace ID 或 API Host 不正确 |
| `ModelUnavailable` | 当前模型未开通或当前地域不可用 |
| `QuotaExceeded` | 服务额度不足或账户欠费 |
| `RateLimited` | 请求频率过高，请稍后重试 |
| `NetworkUnavailable` | 网络不可用，请检查网络连接 |
| `WebSocketHandshakeFailed` | WebSocket 握手失败，请检查地域、地址和密钥 |
| `SessionConfigRejected` | Qwen 会话配置不被当前模型支持 |
| `SessionContextExceeded` | 会话达到上限，正在自动开启新会话 |
| `AudioDeviceUnavailable` | 音频设备不可用 |
| `AudioDeviceExclusiveMode` | 音频设备正被其他应用独占，请关闭独占模式后重试 |
| `AudioFormatUnsupported` | 音频格式转换失败或当前格式不受支持 |
| `ConnectionLost` | 实时翻译连接已断开 |
| `Unknown` | 操作失败，请查看诊断日志 |

## 10.4 重连策略

- WebSocket 意外断开后停止向旧连接发送数据，显示断线状态。
- 提供有限次数（如最多 3 次）指数退避重连，重连后建立新会话，并提示重连期间字幕可能缺失；用户点击暂停或停止时立即取消重连任务。

---

# 11. 性能与质量目标

| 指标 | 目标 |
|---|---|
| 主窗口冷启动 | 尽量低于 3 秒 |
| 后台空闲 CPU / 内存 | 平均低于 2% / 目标低于 150 MB |
| UI 响应 | 不受网络和音频处理阻塞 |
| 音频缓冲 | 有界，不允许延迟无限增长 |
| 长时间运行 | 至少进行 60 分钟连续测试（含长会话自动轮换） |

端到端延迟不作固定承诺，需在真实测试中记录 P50/P95 延迟。

---

# 12. 精简开发阶段与交付计划（4 Phases）

采用 **4 阶段** 交付。每个 Phase 区分 **Codex 自动门禁**（编译、Lint、单测）与 **人工实机门禁**（Windows 11 真机 GUI/音频/云端联调）。

## Phase 1：项目骨架与桌面外壳（原 Phase 0 + 1）

**任务**：
- 初始化 Tauri 2 + React + TypeScript + Rust 项目，配置 Tailwind、`tracing` 日志、统一错误类型与 SQLite `app_settings` 初始迁移。
- 实现现代 Windows 11 风格主窗口（Dashboard、Live Subtitles、History、Settings 框架）。
- 实现系统托盘、后台常驻、可配置全局快捷键。
- 实现独立 Subtitle Overlay 悬浮窗（置顶、不抢焦点、拖动、透明度、鼠标穿透锁定）与前后端事件通信（`capabilities/` 权限配置）。

**验收**：
- Codex 自动门禁：`pnpm install`、`pnpm typecheck`、`pnpm build`、`cargo fmt --check`、`cargo clippy`、`cargo test` 通过。
- 人工实机门禁：关闭主窗口留在托盘，悬浮窗置顶/拖动/鼠标穿透正常，未接云服务时明确显示“未配置/未连接”。

## Phase 2：核心翻译闭环——Qwen + WASAPI + 实时字幕（原 Phase 2 + 3 + 4）

**实施顺序约束**：必须先完成子步骤 A 的最小协议验证，再接入子步骤 B/C。

- **子步骤 A（最小协议验证）**：实现阿里云配置页、Credential Manager 存取 API Key、“测试连接”与 WSS 握手；发送 `session.update` 并等待 `session.updated`，用固定样本跑通一次完整对话并将**真实服务端脱敏 JSON** 存入 `tests/fixtures/`，核实 `source_language` 与原文/译文关联字段。
- **子步骤 B（系统音频采集）**：实现 WASAPI Loopback、设备枚举、格式转换与 16 kHz 重采样、静音门限（RMS + Hangover）、有界音频队列及独占模式/拔插异常处理。
- **子步骤 C（实时字幕联动）**：实现 `input_audio_buffer.append`、增量事件解析与 `SubtitleSegment` 状态机、双语/仅译文/仅原文模式、多显示器与 DPI 适配、快捷键与托盘联动控制（开始/暂停/停止）及日志脱敏。

**验收**：
- Codex 自动门禁：协议 JSON 解析单测（基于真实 fixture）、重采样/静音门限单测、字幕状态机单测及全量构建通过。
- 人工实机门禁：播放英文视频可稳定显示实时中文双语字幕，暂停/停止后立即停止发送音频，错误 Key/Host 有清晰提示。

## Phase 3：场景扩展——麦克风、热词与字幕历史（原 Phase 5）

**任务**：
- 实现麦克风设备选择、WASAPI Capture、输入电平显示与本地静音。
- 实现术语表（`glossary_terms` 迁移）与 Qwen `translation.corpus.phrases` 映射。
- 实现字幕历史（`subtitle_sessions` / `subtitle_segments` 迁移）、搜索、复制、SRT 导出（仅使用可靠时间轴，不伪造时间）及隐私清除/关闭保存。

**验收**：
- 麦克风模式可正常识别并翻译，热词生效，关闭历史保存时不落库，SRT 导出格式正确。

## Phase 4：稳定性加固与 Windows 发布（原 Phase 6 + 7）

**任务**：
- 完善断线有限退避重连、长会话接近上限时的平滑轮换机制。
- 完善音频设备切换恢复、系统休眠唤醒处理与日志脱敏复核。
- 完成首次使用隐私确认弹窗、真实 `usage` 统计展示。
- 配置 Windows MSI/EXE 安装包、应用图标与版本号，完成 60 分钟长稳测试与安装/升级/卸载验证。

**验收**：
- 60 分钟连续翻译无内存/队列泄漏（含会话轮换），安装包可在干净 Windows 11 x64 环境正常安装、运行与卸载。

---

# 13. 测试计划

## 13.1 音频与硬件覆盖

测试默认扬声器、USB/蓝牙耳机、HDMI 音频、44.1/48 kHz 采样率、设备热拔插、独占模式冲突与系统静音门限行为。

## 13.2 Qwen API 与长稳测试

测试凭证/地域/模型错误、限流、欠费、断线重连、60 分钟连续播放下的长会话平滑轮换，以及使用固定外语样本集回归评估延迟（P50/P95）与错序/丢字率。

## 13.3 桌面与系统兼容

测试 Edge/Chrome、Teams/Zoom、窗口化/无边框游戏、全屏应用提示、多显示器、100%/125%/150% DPI、系统睡眠恢复与托盘退出清理。

---

# 14. 项目目录建议

```text
LinguaDesk/
├── README.md
├── PRD.md
├── CHANGELOG.md
├── package.json
├── pnpm-lock.yaml
├── tsconfig.json
├── vite.config.ts
├── src/
│   ├── app/
│   ├── components/
│   ├── features/
│   │   ├── dashboard/
│   │   ├── live-subtitles/
│   │   ├── history/
│   │   └── settings/
│   ├── hooks/
│   ├── stores/
│   ├── types/
│   └── styles/
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── capabilities/
│   ├── migrations/
│   └── src/
│       ├── main.rs
│       ├── lib.rs
│       ├── commands/
│       ├── audio/
│       ├── qwen/
│       ├── subtitles/
│       ├── security/
│       ├── database/
│       ├── shortcuts/
│       └── core/
└── tests/
    ├── unit/
    ├── integration/
    └── fixtures/
```

---

# 15. Codex 开发规则

1. 将本文件作为当前项目唯一需求基线，严格按 4 个 Phase 顺序推进，不得跳阶段或提前实现排除功能（OCR、划词、文字翻译、其他云厂商）。
2. 每完成一个 Phase 必须运行代码格式化、Lint、单测与构建；**区分自动验证结果与需人工在 Windows 11 真机验证的清单**，严禁声称未经真机实测的 UI/音频/云端功能已完成。
3. 必须使用 Qwen LiveTranslate 3.8 专属 WebSocket 协议，编码前核对官方最新文档；Phase 2 须先抓取真实服务端返回 JSON 存入 `tests/fixtures/`，不得用模拟数据冒充真实服务。
4. API Key 仅由 Rust 后端从 Windows Credential Manager 读取；禁止将 Key、原始音频或敏感内容写入日志与数据库。
5. 所有网络和音频任务必须可取消，音频队列必须有界，异常必须映射为用户可读错误。

每个 Phase 交付时必须报告：修改文件清单、完成功能、新增依赖及原因、自动检查命令与真实输出、已知限制，以及需要人工真机验证的清单。

---

# 16. 官方技术文档

实现前必须重新核对官方最新版本（注意区分国际站新加坡地域与国内站北京地域文档）：

1. **Qwen Realtime API 概述（国际站）**：https://www.alibabacloud.com/help/zh/model-studio/realtime-api-overview
2. **Qwen LiveTranslate-Realtime WebSocket 接入（国际站）**：https://www.alibabacloud.com/help/zh/model-studio/livetranslate-realtime-websocket-access
3. **Qwen LiveTranslate-Realtime WebSocket 接入（国内站）**：https://help.aliyun.cn/zh/model-studio/livetranslate-realtime-websocket-access
4. **Qwen LiveTranslate 客户端事件**：https://help.aliyun.cn/zh/model-studio/live-translator-client-events
5. **Qwen LiveTranslate 服务端事件**：https://help.aliyun.cn/zh/model-studio/live-translator-server-events
6. **Tauri 2**：https://v2.tauri.app/
7. **Tauri Global Shortcut Plugin**：https://v2.tauri.app/plugin/global-shortcut/
8. **Microsoft WASAPI**：https://learn.microsoft.com/windows/win32/coreaudio/wasapi

---

# 17. 给 Codex 的启动指令（Phase 1）

> 请完整阅读项目根目录的 `PRD.md`（v1.3），将其作为 LinguaDesk 当前唯一需求基线。
>
> 本次只执行 **Phase 1（项目骨架与桌面外壳）**：
> 1. 检查当前工作目录和现有代码，不覆盖已有项目文件。
> 2. 初始化 Tauri 2 + React + TypeScript + Rust 项目，建立第 14 节目录结构。
> 3. 配置统一错误处理、`tracing` 日志及 SQLite `app_settings` 初始迁移。
> 4. 实现现代 Windows 11 风格主窗口与 Dashboard、Live Subtitles、History、Settings 页面框架。
> 5. 实现系统托盘后台常驻与可配置全局快捷键。
> 6. 实现独立悬浮字幕窗口，支持置顶、不抢焦点、拖动、透明度调节及锁定时的鼠标穿透（`set_ignore_cursor_events`），并配置 `capabilities/` 权限与前后端事件通信。
> 7. 不要提前实现 Qwen API、音频采集、OCR、文字翻译或其他供应商，不要使用假字幕伪装实时翻译。
>
> 完成后执行 `pnpm typecheck`、`pnpm build`、`cargo fmt --check`、`cargo clippy`、`cargo test`（若在 Windows 环境请执行 Tauri 构建），并报告项目结构、修改文件清单、自动检查真实输出、人工真机验收清单及 Phase 2 实施计划。

---

# 18. 最终交付标准

LinguaDesk 第一版正式交付必须满足：Windows 11 x64 正常运行，支持托盘常驻、全局快捷键、悬浮窗置顶与鼠标穿透；能通过 WASAPI 采集系统声音（及 Phase 3 麦克风）并经静音门限过滤后通过 WSS 发送至阿里云百炼 Qwen LiveTranslate；能稳定显示双语实时字幕、支持长会话轮换与断线重连；API Key 安全保存在 Credential Manager；支持 Windows MSI/EXE 安装包分发。
