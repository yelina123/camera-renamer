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
| 运行时 | .NET Framework 4.x（Win10/11 自带，不用另装） |
| 相机 | 已插卡 / 连机，卡里有 `DCIM\100MEDIA` 这类目录 |

---

## 二、安装

1. 打开 `camera-renamer.exe` → 右上角「设置」→「PowerPoint 插件」。
2. 点 **安装插件到 PowerPoint**（已经装过时按钮显示「更新 / 修复插件」）。
3. **完全退出 PowerPoint**（任务管理器里确认 `POWERPNT.EXE` 没了），再打开任意演示文稿。
4. 功能区顶部出现 **相机照片工具** 选项卡，点「导入当前演示文稿」。

这一步只影响当前用户，**不需要管理员权限**，也不联网：

| 动作 | 位置 | 为什么 |
| :-- | :-- | :-- |
| 释放插件 DLL | `%LOCALAPPDATA%\camera-renamer\addin\CameraRenamer.AddIn.dll` | DLL 已内嵌在 exe 里，安装时释放；AnyCPU，32/64 位 Office 都能载入 |
| 登记 COM 类 | `HKCU\Software\Classes\CLSID\{A3E5C0D4-7B61-4E8A-9F42-6D2B1C8E5A90}\InprocServer32`（64/32 位视图都写） | `.NET` COM 加载项的标准登记，指向 `mscoree.dll` + DLL 路径 |
| 登记加载项 | `HKCU\Software\Microsoft\Office\PowerPoint\Addins\CameraRenamer.AddIn` 与 `...\16.0\...`，`LoadBehavior=3` | 让 PowerPoint 启动时自动加载 |
| 记录主程序路径 | `HKCU\Software\CameraRenamer\ExePath` + `addin\exe-path.txt` | 按钮被点击时找到 `camera-renamer.exe`；程序挪目录后启动一次会自动更新 |
| 撤掉旧版 Web 登记 | 删除 `Wef\Developer` 下的旧清单登记 | 避免「加载项」下拉里再冒出一个重复入口 |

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
| COM 文件 | `...\addin\CameraRenamer.AddIn.dll`（存在） | 不存在：被清理了，重新安装 |
| COM LoadBehavior | `0x3`（3 为自动加载） | 不是 3：被禁用或登记没写成功，重新安装 |
| Office | `16.0.xxxxx（x64/x86）` | 确认使用的是桌面版 PowerPoint |

常见问题：

- **完全退出 PowerPoint 再开**：只关窗口不算，托盘/后台的 `POWERPNT.EXE` 也要退出。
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
