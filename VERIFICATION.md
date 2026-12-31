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
