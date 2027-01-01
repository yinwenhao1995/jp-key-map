# 回滚说明

目标：停止前端/后台进程与计划任务、卸载 Interception 内核驱动、恢复安装前注册表备份，并在重启后确认内置键盘恢复原始行为。

## 方式 A：一键脚本（推荐）

1. 双击 `D:\Program Files\JpKeyMap\rollback.cmd`（或右键“以管理员身份运行”）。
2. UAC 弹窗点击“是”。
3. 脚本 `D:\Program Files\JpKeyMap\rollback.ps1` 依次执行，过程写入 `D:\Program Files\JpKeyMap\logs\rollback.log`：
   - 从 `config\settings.json` 的 `taskName` 字段读取当前自定义任务名（如果存在），连同默认任务名 `JpKeyMap-Kanata` 及历史任务名 `G83JisRemap-Kanata`、`G83键盘映射`、`G83Remap-Kanata` 一起停止并删除；
   - 结束 `JpKeyMap.exe`（含界面与 SYSTEM supervisor）、`kanata_wintercept.exe` 以及旧名 `G83JisRemap.exe` 进程；
   - 执行 `D:\Program Files\JpKeyMap\Interception\command line installer\install-interception.exe /uninstall`；
   - 用 `reg import` 恢复安装前备份：
     - `backup\KeyboardClass-20261224-151144.reg`
     - `backup\MouseClass-20261224-151144.reg`
     - `backup\KeyboardLayout-20261224-151144.reg`
   - 若 UpperFilters 仍含 `keyboard`/`mouse`，强制回退为 Windows 默认值 `kbdclass`/`mouclass`；
   - 若服务键 `HKLM\SYSTEM\CurrentControlSet\Services\keyboard`、`...\mouse` 仍存在，用 `sc delete` 删除；
   - 打印服务状态、UpperFilters 与驱动文件是否存在。
4. 脚本结束会提示**重启**。自动重启可执行：

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File D:\Program Files\JpKeyMap\rollback.ps1 -AutoReboot
   ```

   （会 5 秒后重启；去掉 `-AutoReboot` 则手动重启。）
5. 重启后按“确认恢复”检查。

> 该脚本已通过 PowerShell 语法解析；注册表备份位于 `D:\Program Files\JpKeyMap\backup\`，旧版脚本归档为 `backup\rollback-legacy-20261224.ps1`。为避免撤销当前已验证可用的映射，本次未在实机执行完整卸载流程；首次真正需要回滚时按上述步骤运行并查看 `rollback.log`。

## 方式 B：手动步骤（管理员 PowerShell）

```powershell
# 1. 删除计划任务（存在则删）；包含 config\settings.json 中的自定义任务名
$taskNames = @('JpKeyMap-Kanata', 'G83JisRemap-Kanata', ('G83' + [char]0x952E + [char]0x76D8 + [char]0x6620 + [char]0x5C04), 'G83Remap-Kanata')
$settingsFile = 'D:\Program Files\JpKeyMap\config\settings.json'
if (Test-Path -LiteralPath $settingsFile) {
    $st = Get-Content -LiteralPath $settingsFile -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($st.taskName) { $taskNames = @([string]$st.taskName) + $taskNames }
}
foreach ($n in ($taskNames | Select-Object -Unique)) {
    Stop-ScheduledTask -TaskName $n -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $n -Confirm:$false -ErrorAction SilentlyContinue
    schtasks.exe /Delete /TN $n /F 2>$null | Out-Null
}

# 2. 结束所有界面、supervisor、Kanata 及旧版进程
Get-Process -Name JpKeyMap, G83JisRemap, kanata_wintercept -ErrorAction SilentlyContinue | Stop-Process -Force

# 3. 卸载 Interception 驱动
& 'D:\Program Files\JpKeyMap\Interception\command line installer\install-interception.exe' /uninstall

# 4. 恢复安装前注册表
reg import 'D:\Program Files\JpKeyMap\backup\KeyboardClass-20261224-151144.reg'
reg import 'D:\Program Files\JpKeyMap\backup\MouseClass-20261224-151144.reg'
reg import 'D:\Program Files\JpKeyMap\backup\KeyboardLayout-20261224-151144.reg'

# 5. 兜底检查/清理（仅当上方恢复未生效时）
$kbKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e96b-e325-11ce-bfc1-08002be10318}'
$msKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e96f-e325-11ce-bfc1-08002be10318}'
(Get-ItemProperty $kbKey).UpperFilters -join ','
(Get-ItemProperty $msKey).UpperFilters -join ','
if (((Get-ItemProperty $kbKey).UpperFilters -join ',') -match 'keyboard') { Set-ItemProperty $kbKey -Name UpperFilters -Value @('kbdclass') }
if (((Get-ItemProperty $msKey).UpperFilters -join ',') -match 'mouse')    { Set-ItemProperty $msKey -Name UpperFilters -Value @('mouclass') }
sc.exe delete keyboard
sc.exe delete mouse
```

然后重启。

## 确认恢复（重启后）

```powershell
# 驱动服务应为 NOT_INSTALLED（1060）或不再 RUNNING；驱动文件通常已移除
sc.exe query keyboard
sc.exe query mouse
Test-Path 'C:\Windows\System32\drivers\keyboard.sys'
Test-Path 'C:\Windows\System32\drivers\mouse.sys'

# UpperFilters 预期为 kbdclass / mouclass
(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e96b-e325-11ce-bfc1-08002be10318}').UpperFilters -join ','
(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e96f-e325-11ce-bfc1-08002be10318}').UpperFilters -join ','

# 计划任务不存在（含 settings.json 中曾设置的自定义任务名）；无相关进程
$settingsFile = 'D:\Program Files\JpKeyMap\config\settings.json'
if (Test-Path -LiteralPath $settingsFile) {
    $st = Get-Content -LiteralPath $settingsFile -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($st.taskName) { Get-ScheduledTask -TaskName ([string]$st.taskName) -ErrorAction SilentlyContinue }
}
Get-ScheduledTask -TaskName 'JpKeyMap-Kanata' -ErrorAction SilentlyContinue
Get-Process -Name JpKeyMap, G83JisRemap, kanata_wintercept -ErrorAction SilentlyContinue
```

行为确认：重启后按 5 个特殊键应恢复为原始按键功能（不再输出 Delete / RShift / Ctrl+LShift+Win / Win+V / Ctrl+V 等映射结果）；普通键与鼠标输入正常。

## 可选清理

回滚成功后，`D:\Program Files\JpKeyMap\` 下仍保留程序、配置、备份与日志（不自动删除，便于复查或以后重新启用）；旧目录 `C:\ProgramData\G83Remap\` 也仍保留旧版文件作为备份。确认无需保留后可手动删除；注册表备份 `backup\` 建议至少保留到重启确认恢复之后。
