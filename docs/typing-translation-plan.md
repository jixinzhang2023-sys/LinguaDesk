# LinguaDesk 打字翻译开发方案

2026-12-16 · 方案 v0.1 · 基于 Windows 11 x64、LinguaDesk 1.2.0（`f95582b`）

**建议先验证桌面 Word 的中文输入与局部替换，同时把悬浮输入作为首版可独立交付的功能。** 用户按一次快捷键，仅本次聚焦的编辑区启用。最后一次文字上屏后，经过固定停顿才申请翻译。只改本次新写的内容，用户自己保存文档或发送邮件。

本文是功能提案。仓库的[原 PRD](../prd.md)把独立文字翻译排除在语音版范围外。立项后需明确新增这项能力及其单独授权，语音翻译仍可独立使用。本次只核对代码、安装版本和公开接口，未对真实编辑器或百炼账号做联调。

## 1. 首版能交付什么

| 使用环境 | 快捷键后的行为 | 可行性与交付条件 |
| --- | --- | --- |
| Windows 桌面 Word，普通正文、空段或段末追加 | 在原处继续打字，停顿后局部替换，光标留在译文末尾 | 有明确的区间读写接口。须通过输入法、范围、焦点、格式和撤销实测才开放 |
| 新版 Outlook 写信和回复 | 直接打开独立输入窗，停顿后出译文，复制后回邮件粘贴 | 悬浮输入可独立实现。首版不承诺在邮件正文中自动替换 |
| 经典 Outlook 独立撰写窗口 | 首版用输入窗。后续可对撰写正文单独适配 | 有 WordEditor 接口，需另测签名、引用区和草稿身份 |
| Word 表格、批注、复杂排版及其他普通应用 | 快捷键打开输入窗，原窗口不读取正文、不回写 | 不依赖外部编辑器的写入接口 |
| 密码、验证码、凭据、明确受保护或禁止外发的上下文 | 拒绝参与，显示简短原因 | 不提取内容、不发请求、不自动弹窗引导转录 |

本机检查到桌面 Word **16.0.20625.20206 x64** 和新版 Outlook **1.2026.1201.200**。常见路径未发现经典 Outlook，无法由安装信息判断日常使用的客户端或企业策略。微软的[新旧版功能对照](https://support.microsoft.com/en-us/outlook/getstarted/feature-comparison-between-new-outlook-and-classic-outlook)列明新版不支持 Outlook Object Model。不能把经典版方案套用到新版。

## 2. 日常使用

### 在 Word 接着写

1. 在设置中单独选择打字翻译的目标语言，例如英语。语音字幕可以继续译为中文。首次使用先在主窗口完成文字云处理确认，返回目标编辑区后再按快捷键，避免确认窗口改变原来的焦点。
2. 假设正文已有「项目进展：」，光标在段末。按一次可配置的快捷键，旁边出现不抢焦点的「打字翻译 · 英语」提示。启动前的文字留在原处，不进入翻译请求。
3. 输入「我明天会发修订稿。」。最后一次上屏后停顿 1.2 秒，提示切换为「翻译中」。收到完整译文并通过校验后，正文成为「项目进展：I’ll send the revised draft tomorrow.」。光标停在英文句末，可直接接着写。
4. 如果翻译期间把“明天”改成“周五”，旧请求失效。可确认修改仍在本段新增范围内时，按新文本重新计时。无法确认范围就保留当前文字、退出本次自动模式。
5. 再按一次快捷键、实际离开正文、切换文档或窗口即关闭。切回来不会自动恢复。一次成功替换后，以译文末端作为下一次的起点。按 Word 的 Ctrl+Z 应当只撤销本次替换，恢复的原文保持原样，重新启用后再翻译。

### 在新版 Outlook 写邮件

1. 在撰写邮件时按相同快捷键，光标直接落在独立输入窗的原文框。窗口包含目标语言、可编辑原文、译文预览、复制译文和关闭。邮件原文、主题、收件人、签名与往来历史均不导入。
2. 在输入窗写「能把会议改到周五吗？」。固定停顿后，下方显示 “Could we move the meeting to Friday?”。改写原文时旧译文立即失效，最新译文出来前不能误复制旧结果。
3. 点「复制并收起」后，在邮件的预期位置按 Ctrl+V。只在复制成功后收起，失败保留窗口和草稿。Esc 关闭并清空，输入法选词期间优先让输入法处理 Esc。切到其他程序时停止定时和请求，清空本次会话，不把内容带到下一封邮件。
4. 若尚未启用就已经写好了文字，可自行复制到输入窗。应用不自动读取剪贴板。复制操作会覆盖当前剪贴板，内容可能进入系统剪贴板历史。

### 交互参数

| 项目 | 首版建议 | 理由 |
| --- | --- | --- |
| 启用范围 | 一次只绑定一个编辑区。Word 绑定当前文档窗口内的正文，浮窗绑定自身 | 切换 Word 文档、进入功能区或其他编辑区时结束。输入法候选窗不应误判为切换文档 |
| 固定停顿 | 初始 1,200 毫秒，允许在 500–3,000 毫秒间调整，步长 100 毫秒 | 有无标点规则相同。从上屏时刻计时，实际看到译文还要加上网络、推理与回写时间 |
| 快捷键 | 新增「打字翻译」动作，默认留空，首次启用时选键。在 Office 内再测试一次 | 保留原有 Alt+S、Alt+H、Alt+L、Alt+D 和自定义暂停键。注册成功也可能覆盖[Office 内部快捷键](https://support.microsoft.com/en-us/accessibility/outlook/keyboard-shortcuts-for-outlook)，避开回车和发送快捷键 |
| 目标语言 | 先提供中、英、日、韩、法、德、西，首次主动选择并保存 | 与现有语言表一致，单独保存文字目标。源语言默认自动识别 |
| 输入单位 | 本次新增的单段纯文本，建议上限 500 个字符 | 停顿表示一次提交意图，无法确定语义上是否真的写完。多段、超长或含对象时不截断提交 |

固定停顿的代价是思考稍久也会触发。若只是短暂停笔，可在译文返回前继续输入。已替换的半句话用 Ctrl+Z 恢复，再调整停顿时长。悬浮窗始终保留原文，适合反复改写的长邮件。

## 3. 先验证最容易失败的环节

### 3.1 桌面 Word

先用本地固定译文和一次性测试文档做原型。验证失败就停在悬浮模式，避免先投入整套界面后才发现无法安全替换。

1. **找准编辑区。** 快捷键按下时获取前台进程实例、顶层窗口和当前焦点控件。验证确实是 Word 正文所在的编辑子窗口。按微软的 [AccessibleObjectFromWindow 对照表](https://learn.microsoft.com/en-us/windows/win32/api/oleacc/nf-oleacc-accessibleobjectfromwindow)，尝试从对应的 `_WwG` 子窗口经 `OBJID_NATIVEOM` 取得该 Word Window 的 `IDispatch`。再核对文档对象、窗口与正文区域。不要直接取全局活动文档、多实例中猜一个、启动新 Word 或调用退出命令。
2. **限定写入范围。** 只允许主文档正文、折叠光标、在普通段落末尾追加。记录原生光标位置 `start`、段落边界、文档与窗口身份。使用 [Word 的位置坐标](https://learn.microsoft.com/en-us/office/vba/api/word.selection.start)，根据当前光标 `end` 取 [Document.Range(start, end)](https://learn.microsoft.com/en-us/office/vba/api/word.document.range)。不以 Rust 字节数或可见字符数推算位置，不取整篇 `Document.Content.Text`，不包含段落标记。切到页眉、功能区、另一窗格或文档即作废。
3. **确认刚写了什么。** [WindowSelectionChange](https://learn.microsoft.com/en-us/office/vba/api/word.application.windowselectionchange) 只代表选区变化。原型在启用期间配合约 120 毫秒的局部检查，核对光标、段落边界、插入或删除带来的长度变化和候选范围快照，覆盖光标没动的等长改写。只在本次新增区内允许修订。纯光标移动不计为输入，移到范围外、跨段、选区不再折叠或不能解释的变化取消当前任务。不能证明新内容归属时退出自动模式。
4. **区分拼音和上屏文字。** 用 Windows UI Automation 的 [TextEdit 模式](https://learn.microsoft.com/en-us/windows/win32/winauto/textedit-control-pattern)探测组合输入和确认事件，结合 [GetActiveComposition](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtexteditpattern-getactivecomposition) 校验。输入法开始组词时立即使旧请求失效，候选停留多久都不触发。确认上屏后再读新增区，开始固定倒计时。接口缺失和明确无组合输入要区分。Word 与具体输入法是否可靠提供这些信号必须实测，信号不可靠的组合只开浮窗。
5. **二次校验后一次替换。** 发请求前和收到结果后都核验当前授权、会话、进程实例、窗口、文档、正文区域、选区、原文、输入法状态和版本号。仅在原文相同且光标仍在末端时设置对应的 [Range.Text](https://learn.microsoft.com/en-us/office/vba/api/word.range.text)。该属性是纯文本，不能承诺保留混合格式。读回校验并沿用 Word 返回的实际末端，验证光标位置。把本次修改用 [StartCustomRecord](https://learn.microsoft.com/en-us/office/vba/api/word.undorecord.startcustomrecord) 和 [EndCustomRecord](https://learn.microsoft.com/en-us/office/vba/api/word.undorecord.endcustomrecord) 包成一步撤销。仅包住本地修改，所有退出路径都结束记录，绝不跨网络等待。
6. **控制剩余风险。** 外部 COM 的“检查”和“写入”不是原子操作。二者紧邻执行，期间不等待网络或 UI。测试故意在最后一刻打字、撤销和换窗。写入超时或回读不一致时停止自动模式，提示核对正文，不盲重试、不自动撤销用户后续操作。若能重现覆盖新字的情况，该组合不发布自动写回，改用输入窗或单独评估 Word 内加载项。

首版排除只读、受保护、开启修订、协同编辑、内容控件、域、表格、超链接、批注、混合样式、跨段和嵌入对象。检查 [ReadOnly](https://learn.microsoft.com/en-us/office/vba/api/word.document.readonly)、[ProtectionType](https://learn.microsoft.com/en-us/office/vba/api/word.document.protectiontype)、[TrackRevisions](https://learn.microsoft.com/en-us/office/vba/api/word.document.trackrevisions) 等属性。不得修改保护或修订设置。对可正常编辑但格式不支持的内容，用浮窗。对明确禁止外发的文件，停止。

### 3.2 Outlook 的两条后续路径

**新版 Outlook** 先把即时弹窗做到好用。不要在用户已经写完邮件后才提示不兼容。微软的 [Office 加载项](https://learn.microsoft.com/en-us/office/dev/add-ins/outlook/outlook-add-ins-overview)可以为后续“选中正文后确认替换”提供入口。需另估账户与组织部署限制、插件到本地服务的受控通信、光标校验及权限。若采用此方案，用 [MessageCompose.getSelectedDataAsync](https://learn.microsoft.com/javascript/api/outlook/office.messagecompose) 确认来源为 body 且选区未变。微软说明 [body.setSelectedDataAsync](https://learn.microsoft.com/en-us/office/dev/add-ins/outlook/insert-data-in-the-body) 在没有放置正文光标时可能插到开头，移动光标也可能失败。仅凭这项 API 不能承诺持续捕获“刚刚输入的那一句”并可靠写回。不要轮询整封邮件来推测差异。

**经典 Outlook** 候选方案仅覆盖独立撰写窗口。先确认是当前可编辑草稿、焦点在正文，且 `IsWordMail` 和 `EditorType` 满足 [Inspector.WordEditor](https://learn.microsoft.com/en-us/office/vba/api/outlook.inspector.wordeditor) 的条件。随后复用 Word 区间校验，新增草稿身份、签名和引用区校验，不能识别边界就退回输入窗。内联回复和会议邀请另测。

### 3.3 失败应当如何表现

| 发生时机 | 行为 |
| --- | --- |
| 按快捷键就发现缺少可用接口 | 立即打开空白输入窗，由用户主动输入。保留原编辑器内容 |
| 已有本次授权的原文和译文，写入前发现无法回填，且用户仍在同一处 | 停止外部会话，向输入窗移交本次内容供复制，不再发第二个请求。用户正在输入时先给非激活提示，避免抢焦点 |
| 正在翻译时续写、删除或改目标语言 | 使旧请求失效，基于新版本重新计时。原文清空则不发请求 |
| 已经切走、文档关闭、锁屏或休眠 | 作废请求、清空临时数据并撤销监听。迟到的结果不弹窗、不写入。恢复后手动开启 |
| 网络失败、模型不可用或额度不足 | 原文保留，提示原因。支持手动重试，重试前重新核对当前范围，不在后台自动补发 |
| 外部写入结果不确定 | 停止，不再执行写操作。提示检查正文，必要时由用户操作原生撤销 |

全程不做系统级按键记录、不注入 Office 进程、不使用全选或模拟退格、不自动发送邮件。通用 [UIA TextPattern](https://learn.microsoft.com/en-us/dotnet/framework/ui-automation/ui-automation-textpattern-overview) 不能直接修改文本，[ValuePattern.SetValue](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationvaluepattern-setvalue) 也不提供任意富文本区间替换。它们不承担通用 Office 回写。

## 4. 如何接入现有工程

沿用 Tauri 2、React、TypeScript、Rust 和 SQLite。文字会话与音频会话独立运行，任何一边暂停、报错、触达用量上限都不直接改变另一边。

| 现有位置 | 改动 |
| --- | --- |
| [桌面状态](../src-tauri/src/core/state.rs)、[快捷键](../src-tauri/src/shortcuts/mod.rs) | 增加缺省为空的可选快捷键 `typing`。当前按数组索引分派，且可选暂停键为空时会被跳过。改成动作枚举与快捷键配对，避免打字键误触发暂停。保留重复检查和注册失败回滚 |
| [Rust 入口](../src-tauri/src/lib.rs)、[电源事件](../src-tauri/src/power.rs) | 注册独立 `TypingService` 和托盘停止入口。休眠、锁屏、退出都要作废会话。新增会话锁定通知，勿假设当前电源通知已覆盖锁屏 |
| 新增 `src-tauri/src/typing/` | `session.rs` 管理计时、取消和状态转换，`word.rs` 负责文档范围，`focus.rs` 负责前台身份及输入法，`composer.rs` 管理输入窗。先做可替换的假编辑器和假翻译服务 |
| [百炼模块](../src-tauri/src/qwen/mod.rs)、[凭据](../src-tauri/src/security/mod.rs)、[连接测试](../src-tauri/src/commands/cloud.rs) | 提取共用的地域与工作空间 Host 校验，保留语音模型约束。新增 `qwen/mt.rs` 异步 HTTPS 客户端和独立文字测试。复用 Windows 凭据 `LinguaDesk/Qwen` |
| [应用入口](../src/app/App.tsx)、[设置页](../src/features/settings/Settings.tsx) | 增加打字翻译设置和独立 `composer` 窗口。窗口按需创建、可置顶、可聚焦。复用字体和主题，保留字幕窗的锁定与鼠标穿透逻辑 |
| [授权清单](../src-tauri/build.rs)、[现有窗口权限](../src-tauri/capabilities/overlay.json) | 在构建清单和命令注册处同步加命令。单独配置 `composer.json`，只开放本次草稿、翻译、复制和关闭。设置与授权放主窗。前端无权传入任意 HWND、文档坐标、目的 URL 或模拟键盘动作 |
| [设置存储](../src-tauri/src/database/mod.rs)、[热词](../src-tauri/src/database/phase3.rs) | 用既有 `app_settings` 保存 `typing_preferences_v1` 与分开的文字授权。初版无须新增正文表。后续可按用户选择把命中的、已启用的目标语言热词转换为 Qwen-MT 术语对 |

**窗口隔离。** 目前 `App` 在分流前就会调用 [useDesktop](../src/hooks/useDesktop.ts)，Rust 也会把整个 `Snapshot` 广播给主窗和字幕窗。应在挂载该 Hook 之前把输入窗分流为独立组件。原文和译文不进入共享快照、通用通知或字幕历史。只有绑定当前会话的输入窗可以通过定向事件接收内容。Word 的正常原位翻译无需把正文发送到任何 WebView。

**线程与生命周期。** Word 自动化放在带消息循环的独立 STA 工作线程。所有 Office 对象留在该线程，只把必要的文本和版本信息交给异步任务。UIA 在独立 MTA 线程订阅及解除监听。不要在 Tauri 主线程或音频采集循环等待 Office。处理 Office 忙碌、调用被拒绝和控件失效，超时后废弃结果。超时本身不能中止已进入的 COM 写调用。参考微软的 [Office 线程模型](https://learn.microsoft.com/en-us/visualstudio/vsto/threading-support-in-office?view=visualstudio) 和 [UIA 线程模型](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-threading)。

### 会话规则

1. 快捷键创建唯一的 `sessionId`，记录目标身份与授权版本。初始范围为空，禁止把已有内容当作新输入。只在用户启用的这段时间观察该编辑区。
2. 每次输入变化递增 `revision`。输入法组合期暂停。浮窗使用 `compositionstart`、`compositionend` 与 [InputEvent.isComposing](https://developer.mozilla.org/en-US/docs/Web/API/InputEvent/isComposing) 去重处理最终上屏。固定时间到期只生成一份请求快照。
3. 每个会话至多保留一个有效请求和一个最新草稿。新版本取消旧任务，无论网络取消是否成功，旧结果都必须通过会话号、版本号和目标身份三重核对。写入前再核验真实原文与光标。即便两个版本文本相同也不接受过期结果。
4. 写入期间标记预期变更，只有与预期范围和译文都一致的事件才当作自身回写。成功后清空待译范围并推进起点。不得靠固定几百毫秒的全局忽略窗口过滤事件，否则会漏掉快速续写。
5. Word 将撤销或越界修改视为停止信号。浮窗修改原文时立即撤下旧译文。临时移交给输入窗时先销毁外部写入权限，输入窗不保留旧编辑器句柄。

### 文字翻译接口及数据

当前 [Qwen 模块](../src-tauri/src/qwen/mod.rs) 限定实时模型，握手声明音频输入。文字翻译按[百炼 Qwen-MT 文档](https://help.aliyun.com/zh/model-studio/machine-translation/)先选 `qwen-mt-flash`，用短句实测质量和完整响应时延后再考虑 `qwen-mt-lite`。原有语音连接测试无法证明文字模型权限。仅在用户点击测试后发送固定例句，提示可能产生用量。

请求基于[官方 API](https://help.aliyun.com/zh/model-studio/qwen-mt-api)，由 Rust 向 `https://{已校验的工作空间Host}/compatible-mode/v1/chat/completions` 发起 POST。禁用跨域重定向，密钥只放在后端授权头。请求示例省略密钥。

```json
{
  "model": "qwen-mt-flash",
  "messages": [
    { "role": "user", "content": "我明天会发修订稿。" }
  ],
  "translation_options": { "source_lang": "auto", "target_lang": "en" },
  "stream": false
}
```

- 只取完整成功响应的 `choices[0].message.content`。空值、截断、异常长度、非预期换行、段落控制字符或结构异常时禁止写入。首版整句回写，不逐字改动文档。建议请求超时 8 秒，超时保留原文。
- 401/403 引导检查授权，429 暂停并提示，5xx 与断网提示手动重试。记录返回的 `usage` 汇总及延迟，和语音预算分开。没有返回用量时标为未知。停止或取消不能撤回已上传的数据，也可能已经计费。
- 文字授权与音频分开，按工作空间和模式区分“输入窗内主动输入”与“读取 Word 新增区”。更换工作空间或撤销授权时立即停止。明确说明与本地保存无关，文字会发送至百炼。组织限制外发时不启用。
- 只发送本次待译文字，默认不带热词、上下文、文件名或收件人。拒绝密码及已识别的敏感字段，明显密钥、验证码等在本机拦截。检测不能保证识别所有敏感内容。不要把正文、译文、凭据、请求体、原始错误体写入 SQLite、日志或诊断包。
- 不读取或备份用户剪贴板。正文在 Office 中仍受其自身保存和同步行为影响。浮窗内容只存内存，关闭时清除，不进入字幕历史。

## 5. 实施顺序和估算

按一名熟悉该仓库和 Windows 自动化的开发者估算，初期覆盖本机 Office 版本和微软拼音。以下是工作量区间，未包含企业加载项发布、更多 Office 版本及输入法适配，也未包含微软或云服务权限审批。

| 阶段 | 预计人日 | 交付与继续条件 |
| --- | ---: | --- |
| A. 本地可行性验证 | 2–4 | 一次性 Word 测试文档、固定假译文、可调延迟。测正文定位、输入法候选、局部替换、撤销与切窗。输出按 Office 版本和输入法列出的通过情况 |
| B. 可单独使用的悬浮翻译 | 3–5 | 文字授权、目标语言、固定停顿、Qwen-MT、快捷键、复制与收起。新版 Outlook 在此阶段即可使用 |
| C. Word 自动替换 | 4–7 | 仅对 A 验证通过的环境启用。完成会话状态、版本校验、文档边界、错误恢复与不抢焦点提示 |
| D. 回归、安装与试用 | 2–4 | 检查权限、日志、老设置升级、快捷键、语音与文字并行、多屏 DPI、退出清理和 Windows 安装包 |

**合计约 11–20 人日。** 若跳过 A 直接做浮窗，B 加 D 约 5–9 人日。若先做 A 但验证不通过，保留 B 和 D，合计约 7–13 人日。新版 Outlook 原位自动替换和经典 Outlook 适配均单独立项，不计入上述估算。

### 可验收的测试

| 场景 | 预期 |
| --- | --- |
| 虚拟时钟设 1,200 毫秒，带标点、不带标点各一次 | 1,199 毫秒前不发请求，到期每次只发一个。期间继续输入就从最后上屏重新计时 |
| 拼音候选停留 5 秒、翻页、取消、最终确认 | 组词中零请求、零写入。确认后仅翻译上屏结果，重复事件不能重复计费调用 |
| Word 原有段落、连续追加两句、删除重打、中文夹英文与 emoji | 只发送已确认的新增区。前文和上次译文不变。光标位于新译文末端，无循环翻译 |
| 先后两次修改，服务端逆序返回。再测原文改掉后改回 | 只有最新版本可以写回。失焦、取消和关闭后即使文本相同也不能写回 |
| 两个 Word 实例内容相同，切换文档、功能区、页眉和输入框 | 旧任务失效，返回后保持关闭。不得更改其他窗口或文档 |
| 写入紧邻用户按键、Ctrl+Z、COM 忙碌、取消与超时 | 没有覆盖用户新字。成功替换后按一次 Ctrl+Z 恢复原文且不会再触发。结果不确定时不重试 |
| 新版 Outlook 新邮件与回复，带签名和引用历史 | 直接弹出空输入窗，邮件内容不读不改。测试仅用草稿，验证复制与手动粘贴，从不调用发送 |
| 断网、限流、权限不足、空响应、格式异常、禁用文字授权 | 保留原文，没有非预期重发。禁用授权后零新请求。检查日志、SQLite、诊断包与字幕窗不含测试标记 |
| 从 1.2.0 升级，语音开启且暂停键分别留空和已绑定 | 既有设置可读取。打字键不切换语音状态，字幕、用量、热词与悬浮输入互不串用 |

阶段 A 建议至少做 100 次本地延迟和切窗交错回放，再用实际微软拼音、双文档和不同格式人工测试。出现一次错文档写入、覆盖新输入、上传既有正文、选词期间上传或无法可靠撤销，就关闭对应组合的自动写回。测试通过不代表对所有版本作保证。后续用无敏感信息的固定短句在授权的百炼工作空间分别记录等待时长、请求耗时、回写耗时和成功率，按中位数与 P95 判断体验。

开发时运行 `pnpm typecheck`、`pnpm build`，在 `src-tauri` 运行 `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings` 和 `cargo test --locked`。自动测试默认使用假服务，实机测试使用临时文档和测试草稿。关闭打字功能时应解除对应快捷键和监听，语音版继续工作。
