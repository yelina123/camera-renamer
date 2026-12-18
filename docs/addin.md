# PowerPoint 插件：安装、排错、说明

v2.3 起，插件默认形态是一个 **COM 加载项**：PowerPoint 功能区顶部多出常驻的
**「相机照片工具」选项卡**，里面有「导入当前演示文稿」和「打开工具」两个按钮。
不再需要从「开始 → 加载项」下拉里找，也不依赖 Office Web 加载项 / IE11 / 证书 / 后台服务。

> 旧版网页面板（任务窗格，`https://127.0.0.1:8766`）保留为备用入口，见文末。

---

## 一、装之前先确认

| 项目 | 要求 |
| :-- | :-- |
| Office | Windows 桌面版 PowerPoint 2016 / 2019 / 2021 / 365（含批量授权版） |
| 系统 | Windows 10 / 11 |
| 运行时 | 无额外依赖（加载项是原生 COM DLL，不需要 .NET / VSTO / WebView） |
| 相机 | 已插卡 / 连机，卡里有 `DCIM\100MEDIA` 这类目录 |

---

## 二、安装

1. 打开 `camera-renamer.exe` → 右上角「设置」→「PowerPoint 插件」。
2. 点 **安装插件到 PowerPoint**（已经装过时按钮显示「更新 / 修复插件」）。
3. **完全退出 PowerPoint**（任务管理器里确认 `POWERPNT.EXE` 没了），再打开任意演示文稿。
4. 功能区顶部出现 **相机照片工具** 选项卡，点「导入当前演示文稿」。

这一步只影响当前用户，**不需要管理员权限**，也不联网；
如果程序是以管理员身份运行的，会**同时写入一份本机登记（HKLM）**，这样管理员/高完整性环境也能加载：

| 动作 | 位置 | 为什么 |
| :-- | :-- | :-- |
| 释放插件 DLL | `%LOCALAPPDATA%\camera-renamer\addin\CameraRenamerAddIn64.dll` 与 `...32.dll` | 原生 COM DLL 各按位数编一份，直接内嵌在 exe 里，安装时释放 |
| 登记 COM 类 | `HKCU\Software\Classes\CLSID\{A3E5C0D4-7B61-4E8A-9F42-6D2B1C8E5A90}\InprocServer32`：64 位视图 → x64 DLL，32 位视图 → x86 DLL（管理员时同时写 `HKLM`） | 原生 COM 加载项标准登记，`InprocServer32` 默认值就是 DLL 绝对路径，`ThreadingModel=Both` |
| 登记加载项 | `HKCU\Software\Microsoft\Office\PowerPoint\Addins\CameraRenamer.AddIn`（**不带 16.0**），`LoadBehavior=3`（管理员时同样写一份到 `HKLM`）；同时删除旧版误写的 `16.0\PowerPoint\Addins\CameraRenamer.AddIn` | 让 PowerPoint 启动时自动加载。带版本号的 `16.0\PowerPoint\Addins` 是 PowerPoint 原生加载项（.ppa/.ppam）的位置，写进去会被当成「PowerPoint 加载项」、位置空白，COM 加载项列表里反而没有它 |
| 登记即点即用（C2R）虚拟注册表 | `HKLM\Software\Microsoft\Office\ClickToRun\REGISTRY\MACHINE\Software\Microsoft\Office\PowerPoint\Addins\CameraRenamer.AddIn`（以及 x86 的 WOW6432Node 变体）；虚拟 `Classes` 下的 CLSID 登记 | Office 365 / 2021 默认是 C2R 安装，Office 进程把 `HKLM\Software` 映射到 `ClickToRun\REGISTRY\MACHINE\Software`；只写普通注册表时「COM 加载项」对话框是空的（v2.3.3 修复） |
| 记录主程序路径 | `HKCU\Software\CameraRenamer\ExePath` + `addin\exe-path.txt` | 按钮被点击时找到 `camera-renamer.exe`；程序挪目录后启动一次会自动更新 |
| 撤掉旧版 Web 登记 | 删除 `Wef\Developer` 下的旧清单登记 | 避免「加载项」下拉里再冒出一个重复入口 |

> **为什么还要写 HKLM**：Windows 规定，完整性级别高于「中」的进程（管理员、UAC 关闭的系统、
> 右键「以管理员身份运行」的程序）会**忽略 `HKCU\Software\Classes` 下的 COM 登记**，只认 `HKLM`。
> 只写当前用户登记时，这几种环境里 PowerPoint 就加载不到选项卡（COM 激活报 `0x80070002`）。
> 普通权限安装写不了 HKLM 属于正常，此时当前用户登记在普通权限运行的 PowerPoint 里有效。
>
> **为什么不是 C# / .NET**：.NET 加载项要靠 `mscoree.dll` 做托管激活，依赖机器上的
> .NET Framework 版本，受上面的完整性级别规则影响也更麻烦；v2.3.2 起整份加载项改为原生 C
> 编译的 COM DLL，只依赖系统自带的 COM 组件，老 Win10 也不用装任何运行时。

点击「导入当前演示文稿」时：

1. 加载项通过 PowerPoint COM 接口取当前演示文稿，`SaveCopyAs` 到临时目录（**包含未保存的修改**，不动原文件）。
2. 启动 `camera-renamer.exe "<临时pptx>"`，复用已有的 PPT 导入流程：
   本机 PowerPoint COM 后台转 JPG（不弹编辑窗口）→ 接续相机编号 → 写卡。
3. 主程序窗口显示进度和结果；临时文件会在下次导入时清理一天前的旧文件。

---

## 三、排错

先在「设置 → PowerPoint 插件」点 **诊断**，重点看这几行：

| 项 | 正常值 | 异常意味着 |
| :-- | :-- | :-- |
| COM 插件 | 已安装（功能区独立选项卡） | 未安装：点「安装插件到 PowerPoint」 |
| COM 文件 64 / 32 | `...\addin\CameraRenamerAddIn64.dll`、`...32.dll`（都存在） | 不存在：被清理了，重新安装 |
| COM LoadBehavior | `0x3`（3 为自动加载） | 不是 3：被禁用或登记没写成功，重新安装；`0x2` 表示 PowerPoint 曾把它禁用，可在「文件 → 选项 → 加载项 → 禁用项」启用 |
| COM 本机登记 | 有（HKLM） | 没有且 PowerPoint 以管理员身份运行 / 系统关了 UAC：必须用管理员身份点一次安装/修复 |
| C2R 虚拟登记 | 有（ClickToRun\REGISTRY\MACHINE） | 没有且 Office 是即点即用（365/2021）：PowerPoint 不会列出加载项；以管理员身份重装一次 |
| 禁用/崩溃记录 | 无 | 有：PowerPoint 曾把加载项判为失败并隐藏；重装会自动清除 |
| COM 激活自检 | 成功 | 失败（如 `0x80070002`）：系统读不到 COM 登记，重装一次；仍失败把这一行发出来 |
| PowerPoint 进程 | 未运行 | 正在运行：安装/重装不会立即生效，先完全退出再重开 |
| 当前进程 | 普通用户 / 高完整性（管理员） | 高完整性下只认 HKLM；普通权限安装后请用普通权限运行 PowerPoint |
| Office | `16.0.xxxxx（x64/x86）` | 确认使用的是桌面版 PowerPoint |

常见问题：

- **选项卡没出现，且诊断里「COM 本机登记：没有」**：检查 PowerPoint 是不是以管理员身份运行的（或系统关闭了 UAC）。这种环境下 Windows 会忽略当前用户（HKCU）的 COM 登记，需要用管理员身份打开程序，在设置里点一次「更新 / 修复插件」，把本机登记（HKLM）写上，再重启 PowerPoint。
- **完全退出 PowerPoint 再开**：只关窗口不算，托盘/后台的 `POWERPNT.EXE` 也要退出（任务管理器里确认）。
- **COM 激活自检失败**：说明登记没被系统读到。重新点一次「更新 / 修复插件」；如果程序是以管理员身份运行的，确认安装结果显示「当前用户 + 本机 HKLM」。
- **安装/更新时提示 DLL 被占用**：PowerPoint 还开着，完全退出后再点一次。
- **组策略禁用所有加载项**：COM 加载项同样会被拦，需要管理员调整信任中心策略。
- **插件崩了/想停用**：设置页点「卸载插件」，会删掉本用户的登记和 DLL；重装即可恢复。
- **程序目录挪动过**：启动一次主程序就会更新路径；如果只开 PowerPoint，会提示找不到 `camera-renamer.exe`。
- **旧版网页面板还留着**：在「设置 → PowerPoint 插件」的「旧版网页面板 · 本地服务」卡片里处理。

---

## 四、旧版网页面板（备用）

只有在需要网页版 / 旧式任务窗格的环境才用：

- 安装：`ccr addin install`，或在设置页「旧版网页面板」卡片点「安装旧版网页面板（备用）」。
- 它会把清单写到 `%LOCALAPPDATA%\camera-renamer\addin\manifest.xml`，
  在 `HKCU\Software\Microsoft\Office\16.0\Wef\Developer` 登记，信任本地 HTTPS 证书，并启用后台服务开机启动。
- 面板页面与接口由 `https://127.0.0.1:8766` 派发（完全离线）；Office 2019 批量授权版的 WebView 是 IE11，
  面板脚本按 ES5 编写，CI 用 `acorn --ecma5` 检查。
- 接口仍可用：`POST /api/sessions` → `/slides` ×N → `/commit`，或旧版 `POST /api/sessions/{id}/pptx` 走本机转换。
- 手动导出清单：`ccr addin manifest`。

> 注意：装 COM 插件时会自动撤掉旧版 Web 登记；如果两套都要，最后再执行一次 `ccr addin install` 即可。
