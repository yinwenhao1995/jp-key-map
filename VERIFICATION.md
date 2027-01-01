# 验证记录

记录时间：2026-12-31（本机 `dynabook G83/HS`，Windows 11）。证据文件在 `D:\Program Files\JpKeyMap\logs\`（副本在 `deliverables\`）。

## 1. 驱动与设备枚举

| 项目 | 结果 | 证据 |
|---|---|---|
| Interception 驱动服务 | `keyboard`、`mouse` 均为 `RUNNING` | `logs\system-state-agent.txt`（15:05） |
| 设备 #1 | 内置 PS/2 键盘：`ACPI\VEN_MSFT&DEV_0001` / `ACPI\MSFT0001` / `*MSFT0001` | `detect-report.json` |
| 排除设备 | `#2 HID\FakerInput&Col01`（虚拟键盘）、`#3 HID\HID_DEVICE_SYSTEM_VHF` | `detect-report.txt` “已排除设备” |
| HWID 白名单 | 使用实测 UTF-16LE 字节串精确匹配 device #1 | `config\kanata.kbd` 的 `windows-interception-keyboard-hwids` |

## 2. 原始扫描码检测（Interception 后端）

- 工具：`JpKeyMap.exe --detect` 检测子进程（Rust，调用 `interception.dll`），仅计数 device #1。
- 运行：2026-12-31 09:21:03–09:21:27，运行 ID `20261231-092103-436`。
- 结果：5 个唯一按键，每键按下 3 次 / 释放 3 次，无重复键。

| 顺序 | 原始扫描码 | 键名 | 按下/释放 |
|---|---|---|---|
| 1 | `0x7D`（125） | `¥` | 3 / 3 |
| 2 | `0x73`（115） | `ro` | 3 / 3 |
| 3 | `0x7B`（123） | `muhenkan` | 3 / 3 |
| 4 | `0x79`（121） | `henkan` | 3 / 3 |
| 5 | `0x70`（112） | `katakana` | 3 / 3 |

> 检测报告中的 `F13…F17` 是早期默认目标标签；最终输出为 `Delete / RShift / Ctrl+LShift+Win / Win+V / Ctrl+V`（`config\config.json`、`config\kanata.kbd`，生成于 2026-12-31 14:58:04）。

## 3. 配置与单元测试

- `cargo test --message-format short`：**6 passed, 0 failed**（15:05 复跑；`catalog_is_consistent`、`custom_targets_and_combinations_generate_config`、`invalid_target_sets_are_rejected`、`legacy_single_target_config_is_migrated`、`canonical_order_puts_modifiers_first_and_releases_reverse`、`all_target_tokens_are_written_for_check`）。
- `kanata_wintercept.exe --check -c D:\Program Files\JpKeyMap\config\kanata.kbd`：exit=0，`using the Interception driver for keyboard IO`、`process unmapped keys: false`、`config file is valid`（`logs\kanata-check-final.out`，15:05）。
- 此前对单键/组合输出生成的 201 份配置逐一 `--check` 全部通过。

## 4. 实机界面与输入验证

环境：`D:\Program Files\JpKeyMap\JpKeyMap.exe`（发布版），以管理员启动；后台 `JpKeyMap.exe --op run-kanata`（SYSTEM，PID 17640）托管 `kanata_wintercept.exe`（PID 9144，15:05:22 由界面“保存并启用映射”重新生成配置并重启）。

### 测试 A：普通键与虚拟键盘不受影响 —— 通过

- 在“验证测试”页点击“开始采集”；向 Interception device #1 注入普通键 `A/Y/H/G/H/G`，向 device #2（FakerInput 虚拟键盘）注入 `B`。
- 观察结果（`logs\verify-events.jsonl`，14:54:36–14:54:37 `phase:"window"`）：普通键均以原始按键到达，detail 中目标输出按键事件为 0；界面判定“通过”（截图 `logs\jp-verify-A.png`）。
- 限制：本机没有物理 USB 外接键盘，外接路径由虚拟键盘 device #2 代替验证。

### 测试 B：5 个特殊键 → 当前自定义组合输出 —— 通过

在“验证测试”页开始采集后（14:54:47–14:54:51），向内置键盘 device #1 注入 5 个特殊扫描码，应用层钩子记录事件如下（`logs\verify-events.jsonl`，`phase:"window"`）：

| 特殊键扫描码 | 输出事件序列 | 结果 |
|---|---|---|
| `0x7D` | `Delete` 按下 → 松开 | 通过 |
| `0x73` | `RShift` 按下 → 松开 | 通过 |
| `0x7B` | `Ctrl↓ → LShift↓ → Win↓ → Win↑ → LShift↑ → Ctrl↑`（连续两次） | 通过 |
| `0x79` | `Win↓ → V↓ → V↑ → Win↑` | 通过 |
| `0x70` | `Ctrl↓ → V↓ → V↑ → Ctrl↑` | 通过 |

- 每个目标键按下/松开成对；组合键按“修饰键优先、反向释放”顺序输出；窗口内无多余目标输出。
- 说明：`Win` 上报为 `VK 0xE8 / scan 0x00` 为 Kanata/Windows 对左 Win 键的组合键事件表示法。

### 最终发布版实测

- 2026-12-31 15:03 部署最终发布版（`JpKeyMap.exe`，7,315,968 字节，15:02 构建，已移除远程调试端口）。源码最后修改为 14:28–14:29，与 14:47 构建（上述 A/B 测试使用的二进制）逻辑一致；最终版差异仅为 `tauri.conf.json` 去掉调试端口相关改动。
- 以普通方式启动最终版：界面正常显示“日文键盘映射”及 5 个页签；状态显示驱动运行中、映射运行中（Kanata PID 9188）、开机自启“已启用”，上次操作成功（`logs\final-window.png`）。
- `curl http://127.0.0.1:9229/json` 返回 `Could not connect`（exit 7），确认成品不再开放 WebView 调试端口。
- 最终版界面内执行“保存并启用映射”成功：15:05:22 `ops.log` 记录配置保存到 `config\kanata.kbd` 并启动映射（Kanata PID 9144），任务 `JpKeyMap-Kanata` 同步保持运行；15:06 再次 `--check` 配置有效。
- 最终版关闭界面后后台 supervisor 与 Kanata 保持运行（关闭测试实例 PID 9036 后，`JpKeyMap.exe` SYSTEM 进程与 `kanata_wintercept.exe` 仍在运行；当前为 PID 17640 / 9144）。

## 5. 开机自启与计划任务

- `schtasks /Query` 结果（`logs\system-state-agent.txt`，15:06）：
  - 任务名 `JpKeyMap-Kanata`，状态“正在运行”，上次运行 2026/12/31 15:03:08，上次结果 `267009`（正在运行），计划类型“系统启动时”，以 `SYSTEM` 运行；
  - 动作：`D:\Program Files\JpKeyMap\JpKeyMap.exe --op run-kanata`，起始目录 `D:\Program Files\JpKeyMap`；
  - 旧任务 `G83JisRemap-Kanata` 查询返回“系统找不到指定的文件”，旧进程 `G83JisRemap.exe` 无运行实例。
- 日志：`logs\kanata-supervisor.log` 记录 15:03:08 supervisor 启动并拉起 kanata PID 9188；`logs\ops.log` 记录 15:03:09 `autostart-on` 成功并通过计划任务启动后台守护与映射。
- **重启持久化**：此前旧版本曾实际重启一次，重启后旧任务成功自动拉起映射；迁移为 `JpKeyMap-Kanata` 后，已通过计划任务手动触发验证其动作、工作目录与 SYSTEM 权限均正常，但**尚未对新任务名再做一次完整的关机重启自动拉起验证**（任务触发器仍为“系统启动时”，配置结构与已验证版本一致）。

## 6. 回滚脚本

- `D:\Program Files\JpKeyMap\rollback.ps1` 已覆盖 `JpKeyMap-Kanata` 及历史任务名、`JpKeyMap.exe`/`G83JisRemap.exe`/Kanata 进程、Interception 卸载、注册表备份恢复与服务键清理；PowerShell 语法解析通过。
- 注册表安装前备份已完整复制到 `D:\Program Files\JpKeyMap\backup\`（KeyboardClass / MouseClass / KeyboardLayout，2026-12-24 15:11）。
- 为避免撤销当前可用映射，未在实机执行完整卸载回滚。

## 尚未验证/未覆盖

1. 迁移后的 `JpKeyMap-Kanata` 任务在真正关机重启后的自动拉起（触发器与动作已分别验证）。
2. 物理 USB 外接键盘（本机无该硬件；仅以虚拟键盘路径替代）。
3. 回滚脚本完整实机执行（语法通过，未实际卸载驱动）。
4. 长时间连续使用下 Interception 驱动的稳定性（仅做短时功能验证）。


## 7. 迁移、打包与发布验证（2026-12-31）

### 迁移到 D 盘
- 已通过管理员脚本停止 `JpKeyMap-Kanata` 任务与 `JpKeyMap.exe`/`kanata_wintercept.exe`，将安装目录整体从 `C:\ProgramData\JpKeyMap` 移至 `D:\Program Files\JpKeyMap`（旧路径已不存在）。
- 替换为新的便携路径构建 `JpKeyMap.exe`（7,327,232 字节，15:17 构建；程序目录由 `current_exe()` 推导）。
- 计划任务 `JpKeyMap-Kanata` 仅更新动作路径为 `D:\Program Files\JpKeyMap\JpKeyMap.exe --op run-kanata`、起始目录 `D:\Program Files\JpKeyMap`；仍为 SYSTEM、最高权限、系统启动触发器；`Start-ScheduledTask` 启动成功，运行中 PID 596（supervisor）/ 4716（kanata），进程路径均在 `D:\Program Files\JpKeyMap`。
- 开始菜单快捷方式已创建：`C:\ProgramData\Microsoft\Windows\Start Menu\Programs\日文键盘映射.lnk` → `D:\Program Files\JpKeyMap\JpKeyMap.exe`。
- 保留的原安装配置 `config\config.json` 未改：当前输出为 `Ctrl+LAlt+A / RShift / Ctrl+LShift+Win / Win+V / Ctrl+V`（updatedAt 2026-12-31 15:05:17.452）。
- 从新路径启动 UI 冒烟通过（窗口标题“日文键盘映射”）。

### 发布包（默认原生配置）
- 文件：`JpKeyMap-v1.0.0-win64.zip`（3,546,521 字节，27 条目）。
- 内置 `config\config.json` + `config\kanata.kbd` 使用默认输出：`Delete / RShift / LAlt / RAlt / RWin`（updatedAt 2026-12-31 17:00:00.000）。
- 包内 Kanata 校验：`bin\kanata_wintercept.exe --check -c config\kanata.kbd` → exit 0，`config file is valid`。
- 回滚脚本改为相对脚本目录定位程序/备份/日志；PowerShell 语法解析通过。


## 8. 托盘图标修复（2027-01-01，v1.0.1）

- 现象：旧版窗口关闭即退出 UI，且未创建托盘图标；开机计划任务只启动后台映射（无 UI/托盘），因此托盘中看不到图标。
- 修改：`src/main.rs` 增加 Tauri TrayIcon（`jpkeymap-tray`，图标 `icons/icon32.png`，菜单“打开日文键盘映射 / 退出设置界面（后台映射继续运行）”）；关闭窗口改为隐藏到托盘；左键托盘图标恢复窗口；托盘/界面退出按钮才结束设置界面进程。后台映射仍由 SYSTEM 计划任务独立运行。
- 实测（2026-01-01 01:38）：从 `D:\Program Files\JpKeyMap\JpKeyMap.exe` 启动 UI，页脚显示“关闭窗口会最小化到系统托盘”；关闭窗口后 UI 进程存活（pid 10664）且 Tauri 主窗口隐藏；Windows 托盘溢出区（显示隐藏的图标）中可见“日文键盘映射”托盘图标（UIA 枚举到 Button），说明托盘图标已创建。
- 说明：Windows 11 默认把新托盘图标放入溢出区（^）；可将其拖到任务栏托盘区常驻显示。
- 版本：v1.0.1（重新构建 `JpKeyMap.exe` 并部署到 `D:\Program Files\JpKeyMap`，SYSTEM 监督进程与 Kanata 已重启运行）。

## 9. 开机自启状态在界面体现（2027-01-01，v1.0.3）

- 需求：开机自启计划任务是否设置成功，必须直接体现在软件页面中。
- 改动：
  - `build.rs` 嵌入 Windows 应用清单 `requestedExecutionLevel level="requireAdministrator"`（保留 Common Controls v6 依赖）；双击/开始菜单启动时自动请求管理员权限，界面始终能查询 SYSTEM 计划任务并显示真实状态。
  - `ui/app.js`：顶部状态条显示“开机自启任务已设置”；状态页“开机自动启动”卡片显示绿色“已设置成功”与“已设置成功：重启后映射自动生效”；非管理员兜底分支改为“待管理员确认 / 开机自启待管理员确认”，不再误报“开机自启关闭”。
- 构建：`cargo build --release` 成功；`target\release\JpKeyMap.exe` 7,130,624 字节（2027-01-01 02:09），二进制内已含 `requireAdministrator` 清单；已部署到 `D:\Program Files\JpKeyMap\JpKeyMap.exe`，原 1.0.2 备份为 `backup\JpKeyMap-before-1.0.3.exe`。
- 部署与后台：管理员脚本停止旧 UI/守护/Kanata，复制新 `JpKeyMap.exe`，启动计划任务 `JpKeyMap-Kanata`；新 supervisor 为 `JpKeyMap.exe` PID 17896，Kanata PID 12724，任务状态 Running。
- 实测（UIA 文本采集，管理员窗口）：
  - 以普通 `Start-Process`（未显式 `-Verb RunAs`）启动新 exe，窗口仍为管理员（“当前为管理员”），说明清单提权生效。
  - 顶部状态条：“开机自启任务已设置”；卡片“开机自动启动”：“已设置成功”“已设置成功：重启后映射自动生效”；上次操作结果“成功：已注册计划任务 JpKeyMap-Kanata；映射与后台守护已在运行”。
  - 点击“关闭设置界面”后检查弹窗显示：“已启用 · 运行中”“计划任务 JpKeyMap-Kanata 已设置成功（SYSTEM 后台守护运行中）”“计划任务设置成功：关闭窗口后映射继续由后台守护进程与 Kanata 运行，重启电脑后也会自动生效。”，确认按钮为“关闭窗口”。
  - 确认关闭 UI 后，supervisor PID 17896 与 Kanata PID 12724 仍在运行。
- 备注：`Start-Process` 启动后计划任务与映射未受影响；非管理员路径因清单提权已不会出现在正常启动场景中。

## 10. 开机自动映射任务改为可自定义任务名（2027-01-01）

- 需求：删除“开机自动启动”卡片，改为“设置开机自动映射任务”，计划任务名称可在界面中自定义并保存；状态页与关闭前检查弹窗明确显示任务设置结果与当前任务名。
- 改动：
  - 新增 `src/settings.rs`：读写程序目录 `config\settings.json` 的 `taskName` 字段（缺省或为空时回退默认值 `JpKeyMap-Kanata`）；`validate_task_name` 允许中文、英文字母、数字、空格及 `- _ . ( )`，最长 64 个字符，拒绝空名、`.`/`..`/以点结尾、非法字符及历史任务名（`G83JisRemap-Kanata` 等）。
  - `src/system.rs`、`src/ops.rs`、`src/commands.rs`、`src/model.rs`、`src/main.rs`：计划任务注册、状态查询、关闭检查、移除、启动/停止、应用映射与回滚全部改为读取配置任务名；新增 `set_mapping_task` / `remove_mapping_task` 命令；改名流程先注册新任务并保存配置，再停旧映射并删除旧任务，最后通过新任务拉起重启；计划任务启动等待上限由 12 秒延长到 90 秒，并新增 `logs\supervisor.pid` 快路径以加速停止守护；同名且健康时直接返回成功、不打断映射。
  - `ui/app.js`、`ui/styles.css`、`ui/index.html`：状态页新增“设置开机自动映射任务”卡片（任务名输入框、实时校验提示、设置/重新设置按钮、移除按钮、状态徽章与当前任务状态）；顶部状态条显示“开机映射任务已设置”；关闭弹窗、回滚确认、映射页文案均动态读取当前任务名。
  - `deliverables/scripts/rollback.ps1` 与安装目录 `D:\Program Files\JpKeyMap\rollback.ps1`：回滚时读取 `config\settings.json` 中的自定义任务名，连同默认 `JpKeyMap-Kanata` 与历史任务名一并清理。
- 构建与部署：
  - `cargo test --release`：8 passed, 0 failed（`logs\cargo-test-elev.log`，2027-01-01 09:41:12；含 `settings.rs` 解析与任务名校验测试）。
  - `cargo build --release` 成功；`target\release\JpKeyMap.exe` 与部署到 `D:\Program Files\JpKeyMap\JpKeyMap.exe` 的二进制均为 7,221,248 字节，SHA-256 一致：`ea3edf185bc0022a9dd25e30ca0e4854d2cb4b885d78bad4ee9240037daf680a`。
  - 两个回滚脚本 PowerShell 语法解析通过，SHA-256 一致：`FA0E1928BD642F987600B534D50EC636AA6DFA2338845C80B6F684DD0515B195`。
- 界面实测（UIA，管理员窗口，2027-01-01 09:41–09:44）：
  - 状态页初始显示：顶部“映射运行中 · PID 22620”“开机映射任务已设置”；卡片“设置开机自动映射任务”“已设置成功”“计划任务「日文键盘映射-开机任务」已创建并启用……（当前状态：Running）”；输入框回填当前任务名。
  - 非法名称校验：输入 `bad\name` 提示“任务名称包含不支持的字符「\」。仅支持中文、英文字母、数字、空格及 - _ . ( )”，【设置开机映射任务】按钮禁用；输入空值提示“任务名称不能为空”并禁用；输入 `abc.` 提示“任务名称不能为 . 或 ..，也不能以点（.）结尾”并禁用。
  - 中文自定义任务名：将任务名改为 `JpKeyMap 改名测试` 并点击【设置开机映射任务】，约 18.6 秒完成；页面横幅与“上次操作结果”显示“已注册开机自动映射任务 JpKeyMap 改名测试；已通过计划任务启动后台守护与映射（Kanata PID 24940）”；`config\settings.json` 写入新任务名；旧任务 `日文键盘映射-开机任务` 查询返回“系统找不到指定的文件”；新任务存在且界面显示当前状态 Running；旧 supervisor 结束，新 supervisor 拉起新 Kanata PID 24940。
  - 恢复默认任务名：将任务名改为 `JpKeyMap-Kanata` 并点击【设置开机映射任务】，约 19.4 秒完成；横幅与“上次操作结果”显示“已注册开机自动映射任务 JpKeyMap-Kanata；已通过计划任务启动后台守护与映射（Kanata PID 4848）”；`config\settings.json` 写回 `JpKeyMap-Kanata`；旧自定义任务 `JpKeyMap 改名测试` 已不存在；卡片显示“已设置成功 / 当前状态：Running”，顶部显示“开机映射任务已设置”。
  - 关闭前检查：点击【关闭设置界面】后弹窗显示“关闭设置界面？”“计划任务：计划任务「JpKeyMap-Kanata」已设置成功（SYSTEM 后台守护运行中）”“后台映射：Kanata PID 4848”“计划任务设置成功：关闭窗口后映射继续由后台守护进程与 Kanata 运行，重启电脑后也会自动生效。”，确认按钮为“关闭窗口”；点击“关闭窗口”后设置界面进程 PID 12024 退出，supervisor PID 12896 与 Kanata PID 4848 继续运行。
- 未做/待人工确认：
  - 本次未重新执行完整关机重启后的自动拉起验证（任务结构仍为 SYSTEM + 系统启动触发器，改名后已通过手动触发验证）。
  - 未在实机执行完整回滚流程（避免撤销当前可用映射）。
  - 本次实测时尚未打包和发布新的 Release 压缩包；2027-01-01 10:09 主人确认后已生成并校验 `JpKeyMap-v1.0.3-win64.zip`（见第 11 节）。

## 11. 发布压缩包打包与校验（2027-01-01）

- 产物：`C:\Users\yinwe\Documents\默认项目\g83-jis-remap-rust\JpKeyMap-v1.0.3-win64.zip`（3,651,705 字节，SHA-256 `2d62b44b44c537fa35ef8b492fa79abef683b95ba154674ae114d4988f4fe0ad`）。
- 内容：27 个文件，根目录 `JpKeyMap\`，含主程序 `JpKeyMap.exe`、`bin\`（Kanata、interception.dll）、`Interception\`、`config\`（默认 `config.json` 与 `kanata.kbd`）、`rollback.cmd`、`rollback.ps1`、`README.md`、`LICENSE`、`THIRD_PARTY_NOTICES.md`。
- 主程序与实测部署版一致：`JpKeyMap.exe` SHA-256 `ea3edf185bc0022a9dd25e30ca0e4854d2cb4b885d78bad4ee9240037daf680a`（与 `D:\Program Files\JpKeyMap\JpKeyMap.exe` 逐字节一致）。
- 默认映射（发布包不使用本机用户配置）：`Delete / RShift / LAlt / RAlt / RWin`（扫描码 `0x7D / 0x73 / 0x7B / 0x79 / 0x70`）；`config.json` 与 `kanata.kbd` 与 v1.0.0 发布包默认配置逐字节一致；压缩包内无 `settings.json`、`logs`、`backup` 等个人数据。
- 校验结果：
  - `zipfile.testzip()` 返回 None（无损坏条目）。
  - 解压到临时目录后运行 `bin\kanata_wintercept.exe --check -c config\kanata.kbd`：exit 0，`config file is valid`。
  - `rollback.ps1` PowerShell 语法解析 0 错误；`rollback.cmd` 使用 `%~dp0rollback.ps1` 相对路径，不含旧 `ProgramData` 绝对路径（旧 `deliverables/scripts/rollback.cmd` 已同步修正）。
  - `deliverables/config` 已恢复为上述默认配置，`deliverables/docs/README.md` 与项目 `README.md` 同步（下载文件名更新为 `JpKeyMap-v1.0.3-win64.zip`）。
- 待确认：是否上传到 GitHub Releases `v1.0.3` 并同步源码到 GitHub（当前远端仍为 v1.0.1；上传属于对外发布操作，等待主人确认）。
