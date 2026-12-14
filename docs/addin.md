# PowerPoint 插件：安装、排错、接口

插件让 PowerPoint 的「开始」选项卡多出一个按钮：**相机照片工具 → 导入到相机**。
点它，当前幻灯片逐页导出成 JPG，接续相机已有编号写进存储卡。

> 面板页面、图标、接口全部编在 `camera-renamer.exe` 里，由本机 `https://127.0.0.1:8766` 派发：
> 装好之后**完全离线可用**，不访问 GitHub，也不上传任何图片。

---

## 一、装之前先确认

| 项目 | 要求 |
| :-- | :-- |
| Office | **Microsoft 365 / Office 2021 及以上**：逐页导出（PowerPointApi 1.8，`slide.getImageAsBase64`）<br>**Office 2016 / 2019**：自动改走 `getFileAsync` + 本机 PowerPoint 转换，按钮和流程一样 |
| 系统 | Windows 10 / 11，桌面版 PowerPoint |
| 程序 | 装过 `camera-renamer.exe` 并点过一次「安装插件」（它会写开机启动，登录后后台服务自动待命） |
| 相机 | 已插卡 / 连机，卡里有 `DCIM\100MEDIA` 这类目录 |

两条路都跑在本机，断网也能用（`office.js` 和 PowerPoint 宿主脚本也由 `127.0.0.1:8766` 派发）。
也可以跳过插件，直接在程序里选文件，或把 pptx 拖到程序 / 桌面快捷方式上，走本机 PowerPoint COM 导出。

> **Office 2019 的坑**：批量授权版的 WebView 固定是 IE11（Trident），只认 ES5。
> 面板脚本因此全部按 ES5 写（无 `async`/`await`、无 `fetch`、无 CSS 变量），CI 用 `acorn --ecma5` 卡住。
> 另外它没有 PowerPointApi 1.8，所以点「开始导入」会先 `getFileAsync` 取当前 pptx，
> 再交给本机 PowerPoint COM 导出（失败退 LibreOffice + pdftoppm）。

---

## 二、安装

1. 打开 `camera-renamer.exe` → 右上角「设置」→「PowerPoint 插件」。
2. 确认 **本地服务** 显示「后台服务运行中」（`https://127.0.0.1:8766`）。
3. 点 **安装插件到 PowerPoint**。

这一步做了五件事，都只影响当前用户，**不需要管理员权限**：

| 动作 | 位置 | 为什么 |
| :-- | :-- | :-- |
| 登记加载项 | `HKCU\Software\Microsoft\Office\16.0\Wef\Developer` 下，值名 = 清单里的 `<Id>`，值 = 清单路径 | **Office 只认这里的登记**。只把 xml 放进 Wef 目录不会加载 |
| 存放清单 | `%LOCALAPPDATA%\camera-renamer\addin\manifest.xml` | 上面那条登记指向这个文件。**故意不放在 `Wef` 里**：那是 Office 的缓存目录，会被清理重建，清了就成了「登记还在、文件没了」 |
| 信任本地证书 | 「当前用户 → 受信任的根证书颁发机构」 | 插件页面跑在 `https://127.0.0.1:8766`，自签名证书不信任就会被拦 |
| 注册 `ccr://` 协议 | `HKCU\Software\Classes\ccr` | 万一后台服务没起，点链接可以用它把 `--background` 拉起来 |
| 写开机启动 | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\CameraRenamer` | 登录后就让后台服务待命，面板随时打开都有人应答 |

> 为什么要开机启动：面板本身是从 `127.0.0.1:8766` 加载的。如果服务没跑，页面还没加载出来，
> 就没有任何 JavaScript 能去拉起它——这是纯离线方案的硬约束。后台进程只挂一个 HTTP 线程，
> 实测常驻约 6 MB、CPU 基本为 0；不想要就在同一页取消勾选「随 Windows 启动后台服务」。

4. **完全退出 PowerPoint**（包括托盘图标里的后台进程），再打开任意演示文稿。
5. 「开始」选项卡右侧出现名为 **相机照片工具** 的组，里面是 **导入到相机**。

### 装好了但 PowerPoint 里没有按钮？

先在程序里点 **诊断**（设置 → PowerPoint 插件）。它会把这几项直接摆在界面上：

| 项 | 正常值 | 异常意味着 |
| :-- | :-- | :-- |
| 侧载登记 | 有 → `...\camera-renamer\addin\manifest.xml` | 没有：登记没写进去，重装一次 |
| 清单文件 | 存在 | 不存在：Office 把缓存清了，点「清缓存并重装」 |
| Wef 缓存 | 有本加载项的子目录 | 没有子目录：**Office 根本没解析这份清单** |
| 侧载策略 | 无限制 | 被组策略禁止：`BlockSideloadedAddIns`，需要管理员改策略 |

两条最有效的自救：

1. **清缓存并重装**（同一页的链接）。Office 会把「这个加载项加载失败」记进缓存，
   一旦记错，改清单、重启多少次都不生效。这一步删掉 `%LOCALAPPDATA%\Microsoft\Office\16.0\Wef`
   （纯缓存，Office 会重建），再重新登记。
2. 手动勾一次同样的开关：文件 → 选项 → 信任中心 → 信任中心设置 → **受信任的加载项目录** →
   「下次启动 Office 时清除所有已启动的 Web 加载项缓存」→ 确定，然后重启 Office。

还要确认 PowerPoint 真的退干净了（任务管理器里 `POWERPNT.EXE` 没了），关窗口不算。

### 排除法：加载项到底被读到了没有

打开 PowerPoint → **插入 → 我的加载项**。列表里如果能看到「相机照片工具」，说明清单被读到了，
只是**功能区命令没被这个版本接受**（Office 2013 及更早、或精简版 Office 会砍掉 `VersionOverrides`）。
这种情况点它仍然能打开面板，只是没有「开始」选项卡里那个按钮。

- 列表里也看不到 → 就是登记 / 缓存 / 策略的问题，按上面的「诊断」逐项排。
- **WPS** 用的是另一套加载项体系，不认 Office 的清单，装了也不会出现。

### 手动安装（自动安装失败时）

```powershell
# 1. 取清单（端口以实际为准；证书没被信任的话加 -k）
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\camera-renamer\addin" | Out-Null
curl.exe -k -o "$env:LOCALAPPDATA\camera-renamer\addin\manifest.xml" https://127.0.0.1:8766/manifest.xml

# 2. 在侧载表登记（值名 = 清单里的 <Id>，值 = 清单完整路径）
reg add "HKCU\Software\Microsoft\Office\16.0\Wef\Developer" `
  /v e69d1d50-db33-422b-8c17-4068e4178220 `
  /t REG_SZ /d "$env:LOCALAPPDATA\camera-renamer\addin\manifest.xml" /f

# 3. 信任本地证书
certutil -user -addstore Root "$env:USERPROFILE\.camera_renamer\cert.pem"

# 4. 完全退出 PowerPoint 再打开
```

也可以直接点面板里的 **打开插件页面**，在浏览器里先看一遍：
`https://127.0.0.1:8766/taskpane.html`（浏览器会警告证书，继续访问即可）。

---

## 三、用起来

面板里三件事：

- **相机**：显示 `E:\DCIM\100MEDIA`、已有多少张、下一张叫什么；溢出位数会标红。
- **导入设置**：范围（全部 / 仅选中）、图片宽度（1280 / 1920 / 2560）、卡上同名时跳过还是覆盖。
- **开始导入**：逐页进度，最后给出写入张数、首尾文件名、卡上新的「下一张」。

规则固定为「接续相机编号」：前缀、位数、扩展名都沿用卡里最后一张，扩展名统一成 `.jpg` / `.jpeg`。
想改前缀或起始号，请用主程序的「重命名」页 —— 那里能预览每一个新名字。

---

## 四、排错

<details>
<summary><b>面板显示「本地服务没有响应」</b></summary>

`camera-renamer.exe` 没开，或 8766 端口被占。

正常情况下不用管：开机启动会让服务一直在。如果你是手动停掉的服务，打开一次 `camera-renamer.exe`，
在「设置 → PowerPoint 插件」点「启动后台服务」即可；关掉窗口不影响它。

```powershell
# 看端口
netstat -ano | findstr 8766
# 直接问服务
curl.exe http://127.0.0.1:8765/api/health
```

程序「设置 → PowerPoint 插件」会写出具体错误；也可以在那里换端口 → 保存并重启服务 → 重装一次清单。
</details>

<details>
<summary><b>Office 里没有这个按钮</b></summary>

按顺序排查：

1. `%LOCALAPPDATA%\Microsoft\Office\16.0\Wef\camera-renamer-addin.xml` 是否存在；
2. 文件 → 选项 → 信任中心 → 信任中心设置 → **受信任的加载项目录**，确认这个目录已勾选；
3. 文件 → 选项 → 加载项 → 管理「COM 加载项」/「Office 加载项」里是否被禁用；
4. 彻底退出 Office（任务管理器里 `POWERPNT.EXE` 也要结束）后重开。

还是不行就看日志：`%LOCALAPPDATA%\Microsoft\Office\16.0\Wef\` 下通常会有加载失败的记录。
</details>

<details>
<summary><b>按钮在，但点了没反应 / 白屏</b></summary>

多半是证书没被信任 —— WebView2 会因为证书错误拒绝加载页面。
重新点一次「安装插件到 PowerPoint」，或手动执行第 3 步的 `certutil`。装完必须重启 PowerPoint。
</details>

<details>
<summary><b>Office 2019 / 更老的版本怎么工作？</b></summary>

面板打开后如果顶部出现「当前 Office 版本改用桌面引擎导出」，说明缺少 PowerPointApi 1.8，
此时点「开始导入」走的是：`getFileAsync` 取当前 pptx → 本机 PowerPoint COM 转图片 → 写卡。
转换期间本机 PowerPoint 会短暂被调用（若你正开着 PowerPoint，只会关闭临时文稿，不会关你的窗口）。
若本机没有桌面 PowerPoint，会退到 LibreOffice + pdftoppm。

如果面板只显示标题和一个灰点，多半是脚本没跑起来：底部版本号不会出来。
现在的面板脚本已兼容 IE11；若仍遇到，把离线提示里的「引擎」字样发给维护者。
</details>

<details>
<summary><b>导入到一半失败了</b></summary>

已经写进卡的那部分不回滚，原文件不受影响。重试时卡上已有的同名文件会被「跳过」，
不会重复占用编号；也可以先把卡里那几张删掉再重来。
</details>

---

## 五、接口（想自己接脚本的话）

服务有两个监听：`https://127.0.0.1:8766`（插件页面 + API，同源）和 `http://127.0.0.1:8765`（同一套 API 的明文克隆）。
全部 JSON，CORS 全开。

| 方法 | 路径 | 作用 |
| :-- | :-- | :-- |
| GET | `/api/health` | 版本、识别到的相机数量 |
| GET | `/api/cameras` | 相机列表：靶目录、前缀、位数、已有张数、下一张名字 |
| POST | `/api/sessions` | 开一次导入会话。`{mode:"camera"\|"folder", dir, conflict:0\|1\|2, expected}` |
| POST | `/api/sessions/{id}/slides` | 传一页：`{index:0, data:"<base64 PNG 或 JPEG>"}`，服务端转 JPG |
| POST | `/api/sessions/{id}/pptx` | 旧版 Office 通道：`{data:"<base64 pptx>", width}`，后台转换，轮询 `GET /api/sessions/{id}` 的 `converting/error/received` |
| POST | `/api/sessions/{id}/commit` | 落盘，返回 `imported / skipped / failed / first / last` |
| DELETE | `/api/sessions/{id}` | 丢弃会话，清理临时文件 |

一个最小的例子（PowerShell）：

```powershell
$s = Invoke-RestMethod -Method Post http://127.0.0.1:8765/api/sessions `
      -ContentType application/json -Body '{"mode":"camera","expected":1}'
$b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes("D:\slide1.png"))
Invoke-RestMethod -Method Post "http://127.0.0.1:8765/api/sessions/$($s.session)/slides" `
      -ContentType application/json -Body (@{index=0; data=$b64} | ConvertTo-Json)
Invoke-RestMethod -Method Post "http://127.0.0.1:8765/api/sessions/$($s.session)/commit"
```

会话闲置一小时会自动清理，临时文件跟着删掉。

---

## 六、安全边界

- 服务只监听 `127.0.0.1`，不对外网开放；别的机器连不上。
- 会话是一次性的：提交或取消后临时文件立刻删除；没提交的一小时后自动清。
- 只写不删：提交时按「跳过 / 覆盖」策略写入，从不删除卡里已有文件。
- 插件申请的是 `ReadWriteDocument`（读幻灯片），写卡这件事全部由本地程序完成。
