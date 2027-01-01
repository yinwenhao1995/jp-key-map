# JpKeyMap（日文键盘映射）

面向 Windows 的桌面工具（Rust + Tauri），通过 **Interception 驱动 + Kanata（wintercept 后端）**，只对 dynabook G83/HS **内置键盘**（`ACPI\MSFT0001`）的 5 个特殊按键做可自定义映射，让日文键盘在中文 Windows 下更顺手。

- 主程序：`JpKeyMap.exe`（窗口标题“日文键盘映射”，自带应用图标）
- 绿色便携：程序、配置、日志都保存在 `JpKeyMap.exe` 所在目录下，整个文件夹可移动。
- 关闭设置窗口会先检查开机自动映射计划任务（默认 `JpKeyMap-Kanata`，可在界面自定义名称）是否设置成功并弹出结果；确认后仅结束设置界面进程（释放 WebView 内存），映射继续由后台守护进程 + Kanata 运行。开机自动映射由计划任务托管。
- 程序清单要求管理员权限（`requireAdministrator`）：无论双击还是开始菜单启动，都会弹出 UAC；这样界面始终能查询并显示真实的计划任务状态。
- 开机时只有计划任务启动后台映射（无窗口、无托盘图标）；需要修改或查看状态时再打开程序。
- 后台不启动任何网页服务器。

## 下载与使用（发布包）

从 GitHub Releases 下载 `JpKeyMap-v1.0.3-win64.zip`，解压到任意目录（例如 `D:\Program Files\JpKeyMap`），目录结构：

```
JpKeyMap\
├─ JpKeyMap.exe            主程序
├─ bin\                    kanata_wintercept.exe、interception.dll
├─ Interception\           Interception 驱动命令行安装器与许可
├─ config\                 默认配置（config.json、kanata.kbd）
├─ rollback.cmd / .ps1     一键回滚（卸载驱动、恢复原始键盘）
└─ README.md
```

1. 双击 `JpKeyMap.exe`（或在开始菜单打开“日文键盘映射”）；程序会弹出 UAC，请点“是”（后续驱动安装、计划任务等操作也以管理员身份执行）。
2. 首次使用在「状态与安装」页安装 Interception 驱动，按提示重启（若驱动未安装）。
3. 在「按键检测」页按提示逐个按下 5 个特殊键（每键 3 次）完成原始扫描码采集。
4. 在「检测映射」页为 5 个键选择输出按键（单键或 1–8 键组合），点击“保存并启用映射”。
5. 在「验证测试」页可做测试 A（普通键/虚拟键盘不受影响）与测试 B（5 个特殊键输出正确）。
6. 在「状态与安装」页的“设置开机自动映射任务”卡片中可自定义计划任务名称（支持中文、英文字母、数字、空格及 `- _ . ( )`，最长 64 个字符；默认 `JpKeyMap-Kanata`），点击【设置开机映射任务】/【重新设置 / 启动映射】保存到 `config\settings.json` 并注册 SYSTEM 计划任务，开机后台静默拉起映射。页面顶部状态条显示“开机映射任务已设置”，卡片显示“已设置成功”及任务名与运行状态；关闭窗口前还会再次确认计划任务已启用且正在运行。修改名称会先注册新任务，再停掉旧映射并删除旧任务，最后通过新任务重新启动映射。

> 发布包内置的是**默认原生映射**（用户手册风格的 5 个独立输出键），不包含任何个人自定义组合键配置。

### 默认映射（发布包内置）

| 序号 | 实测扫描码 | 键名 | 默认输出 |
|---|---|---|---|
| 1 | `0x7D`（125） | `¥`（KEY_YEN） | `Delete`（删除） |
| 2 | `0x73`（115） | `ro`（KEY_RO） | `RShift`（右 Shift） |
| 3 | `0x7B`（123） | `muhenkan`（無変換） | `LAlt`（左 Alt） |
| 4 | `0x79`（121） | `henkan`（変換） | `RAlt`（右 Alt） |
| 5 | `0x70`（112） | `katakana`（カタカナ） | `RWin`（右 Win） |

每个特殊键都可自定义为单键或组合输出（如 `Ctrl+Shift+Esc`、`Ctrl+V` 等），组合输出按“修饰键优先按下、反向顺序释放”生成，按下/释放成对出现。

## 界面页签

- **状态与安装**：驱动状态、安装 Interception、设置开机自动映射任务（任务名可自定义 / 移除 / 启动映射）、启动/停止映射、完整回滚。
- **按键检测**：仅读取内置键盘（Interception device #1）原始扫描码，结果写入 `logs\detect-report.txt` / `.json`。
- **检测映射**：为已检测按键选择输出（屏幕键盘选择 + 待确认捕获）。
- **验证测试**：测试 A（普通键与虚拟键盘不触发目标输出）、测试 B（5 个特殊键输出与当前配置一致，按下/释放计数成对）。
- **日志**：运行日志与最近操作结果。

## 文件与目录（便携结构）

| 内容 | 相对 `JpKeyMap.exe` 所在目录 |
|---|---|
| 主程序 | `JpKeyMap.exe` |
| 映射配置（当前生效） | `config\config.json` |
| Kanata 配置（程序生成） | `config\kanata.kbd` |
| 界面设置（自定义任务名） | `config\settings.json`（`taskName` 字段；不存在或为空时默认 `JpKeyMap-Kanata`） |
| Kanata 运行时 | `bin\kanata_wintercept.exe`、`bin\interception.dll` |
| Interception 驱动/安装器 | `Interception\` |
| 注册表备份 | `backup\`（本机运行后生成/保留） |
| 日志与验证证据 | `logs\` |
| 一键回滚 | `rollback.cmd`（内部调用 `rollback.ps1`） |
| 开机自动映射计划任务 | 名称来自 `config\settings.json`（默认 `JpKeyMap-Kanata`）：SYSTEM、系统启动时触发，动作 `<程序目录>\JpKeyMap.exe --op run-kanata` |

## 构建与测试

依赖：Rust（stable）、Node.js/npm、Tauri v2 前端依赖已随工程提供。

```powershell
cargo test --message-format short
cargo build --release --message-format short   # 产物 target\release\JpKeyMap.exe
```

- `cargo test`：8 项单元测试（映射目录一致性、组合键生成/校验、旧配置迁移、释放顺序、`settings.json` 解析与任务名校验等）。
- Tauri 前端资源由 `ui\` 提供，已内嵌进 `JpKeyMap.exe`（发布版不开放远程调试端口）。

## 工作机制

- 界面层 `ui/` 为纯 HTML/CSS/JS，通过 Tauri `invoke` 调用 Rust 命令。
- 管理员操作（驱动安装、写计划任务、启动/停止 elevated Kanata、回滚）由程序以 `Start-Process -Verb RunAs` 触发 UAC 执行，结果写入 `logs\last-op.json` 与 `logs\ops.log`。
- 开机自动映射计划任务运行 `JpKeyMap.exe --op run-kanata`（SYSTEM），由 supervisor 拉起 `bin\kanata_wintercept.exe -c config\kanata.kbd`；计划任务名称由 `config\settings.json` 的 `taskName` 指定（默认 `JpKeyMap-Kanata`）。
- `kanata.kbd` 通过 `windows-interception-keyboard-hwids` 精确限定内置键盘 HWID 字节串；`process-unmapped-keys no` 仅映射 `defsrc` 中的 5 个键，其余按键原样透传；外接 USB 键盘、虚拟键盘（FakerInput 等）不在白名单中，不受影响。

## 回滚 / 卸载

见 `ROLLBACK.md`。一键方式：双击程序目录下的 `rollback.cmd`（UAC 点是），脚本会停止 `JpKeyMap`/Kanata、读取 `config\settings.json` 中的自定义任务名并连同默认 `JpKeyMap-Kanata` 及历史任务名一起删除、卸载 Interception 驱动、恢复安装前注册表备份（如存在）并兜底清理 `UpperFilters`，随后提示重启。

## 已知限制

- Interception 属内核过滤驱动：睡眠/休眠、反复插拔可能造成输入异常；异常时停止映射并重启恢复。
- 仅对 dynabook G83/HS 内置键盘（`ACPI\MSFT0001` / `ACPI\VEN_MSFT&DEV_0001` / `*MSFT0001`）生效；其它机型需自行检测扫描码与 HWID。
- 物理 USB 外接键盘路径本机无硬件可测，开发验证时以虚拟键盘 device #2 替代验证。
- 回滚脚本语法通过、未在开发机实际执行完整卸载（以免撤销已验证可用的映射）；首次真正回滚请查看 `rollback.log`。

## 许可与第三方组件

- 本项目代码采用 MIT License，见 `LICENSE`。
- 发布包内含/依赖第三方组件：**Interception**（LGPL 3.0 / 商业许可，许可证文本见 `Interception\licenses\`）与 **Kanata**（LGPL-2.1，源码见其官方仓库）。详见 `THIRD_PARTY_NOTICES.md`。
