<div align="center">

<img src="docs/images/banner.png" width="100%" alt="相机照片工具">

# 相机照片工具

**把照片导进相机，不该是一件手工活。**

拖一个文件夹到程序图标上，它自己排序、接续编号、写进存储卡 —— 全程只点一次「确认」。
现在，PowerPoint 里点一下「导入到相机」也一样。

[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D4?logo=windows&logoColor=white)](https://github.com/yelina123/camera-renamer/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/UI-egui%2Feframe-0f9faa)](https://github.com/emilk/egui)
[![Release](https://img.shields.io/github/v/release/yelina123/camera-renamer?color=0f9faa&label=release)](https://github.com/yelina123/camera-renamer/releases)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

[下载 Windows 版](https://github.com/yelina123/camera-renamer/releases/latest) · [功能](#功能) · [PPT 插件](#powerpoint-插件) · [快速开始](#快速开始) · [常见问题](#常见问题)

</div>

---

## v2.0：用 Rust 重写了一遍

上一版是 Python + PySide6 的单文件程序，能跑，但带着 100 MB 的 Qt 运行时，打包慢、启动慢、拖拽启动时还要先等解释器。

这一版整体重写：

| | v1.6（Python） | v2.0（Rust） |
| :-- | :-- | :-- |
| 运行环境 | 需要 PyInstaller 打包的 Qt 运行时 | **单个 exe**，无依赖 |
| 界面 | PySide6 + Fluent Widgets | egui / eframe，手写 Windows 11 风格 |
| 逻辑复用 | 全塞在 1400 行的 `main.py` 里 | 拆成 4 个 crate，GUI / 命令行 / 插件共用一套逻辑 |
| 测试 | 3 个脚本，靠 `QT_QPA_PLATFORM=offscreen` | `cargo test`，纯逻辑无需显示器 |
| 新增 | —— | **PowerPoint 插件**：编辑界面里点「导入到相机」 |

旧的 Python 版本完整保留在 [`legacy/`](legacy/) 里，随时可以对照。

## 它解决什么问题

相机不认「好看」的文件名，只认自己那套递增编号。于是每次导图都要重复一遍手工流程：先翻卡看最后一张是几号，再按顺序改名，再一个个复制进去，错一个号后面全乱。

这个工具把这段流程压成一件事：

- **自动认出相机** —— 扫到 `X:\DCIM\100MEDIA` 就读出最后一号，前缀、位数、扩展名一并填好
- **排序不会犯傻** —— `幻灯片 2` 老老实实排在 `幻灯片 10` 前面
- **一个动作到底** —— 从拖入文件到写进卡片，不再有中间「另存一份再自己拷」的环节
- **幻灯片也算照片** —— PPT 每一页导成 JPG，接着相机的号往下排

## 功能

| 能力 | 说明 |
| :-- | :-- |
| 🖱️ **拖拽启动** | 把整个照片文件夹拖到 `camera-renamer.exe` 图标上，自动跑完排序 → 改名 → 导入，只弹一次确认框 |
| 📊 **PowerPoint 插件** | PowerPoint「开始」选项卡里多一个「导入到相机」，点一下就把当前幻灯片写进卡 |
| 🔢 **自然排序** | 按数字大小而非字典序：`幻灯片 1 → 2 → 3 → 10 → 11`；也可按修改时间、文件大小排序 |
| 🏷️ **命名规则** | 前缀（`DSC_`、`100_` 直接写进去）、起始号、终止号、补零位数、固定后缀、强制扩展名 |
| 🔍 **从示例文件识别** | 挑一张相机里已有的照片，自动反解出前缀、位数和起始号 |
| 📷 **相机识别** | 自动定位 `DCIM/100MEDIA`、`100CANON`、`100MSDCF` 等目录，读出最后一号并接续 |
| 💾 **三种输出** | 复制到新目录（默认，原文件不动）/ 原地重命名 / 直接导入相机 |
| 🔄 **批量替换内容** | 保留旧文件名、只换内容；左右两栏各自排序后一一对应 |
| ⚙️ **设置记忆** | 前缀、目录、备份开关、窗口大小自动保存，和 v1.x 的设置文件**互相兼容** |
| ⌨️ **键盘切页** | `1`–`7` 直接跳到对应页面 |

## 一键导入

日常最省事的用法。

1. 插上相机存储卡
2. 在文件资源管理器里，把装照片的**整个文件夹**拖到 `camera-renamer.exe` 图标上松手
3. 程序启动后直接读卡、排序、接编号，弹出唯一一个确认框
4. 点「确认导入」，写完卡片自己退出

<p align="center">
<img src="docs/images/quick-confirm.png" width="620" alt="导入确认框">
</p>

确认框里会写清楚：目标目录、相机里已有多少张、首尾文件名、同名文件怎么处理、编号是否会溢出位数。

**两条退路**，都不会让你卡住：

- 没插相机 / 没识别到卡 → 提示一句，自动打开主界面，文件已经加好，可以手工调规则
- 在确认框点「取消」 → 同样回主界面，文件已就位

卡里已有同名文件时**跳过不覆盖**；整个过程是**复制**，源文件原地不动。

## PowerPoint 插件

演示文稿在电脑上，照片只能靠截图；现在直接点按钮就行。

<p align="center">
<img src="docs/images/taskpane.png" width="340" alt="PPT 插件面板">
</p>

### 用起来是这样

1. **安装一次**：打开程序 → 「PPT 导入」→「安装插件到 PowerPoint」。
   程序会做两件事，都只动当前用户、不需要管理员：把插件清单放进 Office 的侧载目录；把本地自签名证书装进「受信任的根证书颁发机构」。
2. **重启 PowerPoint**，「开始」选项卡右侧出现 **相机照片工具 → 导入到相机**。
3. 点它，右侧弹出面板：显示识别到的卡、已有多少张、下一张会叫什么。
4. 选范围（全部 / 仅选中）、图片宽度（1280 / 1920 / 2560）、同名处理，点 **开始导入**。
5. 逐页进度条走完，卡里就多了一串 `IMG_0149.JPG`、`IMG_0150.JPG`……

### 它是怎么工作的

```
PowerPoint（面板）                      本地服务（camera-renamer.exe）
──────────────────                     ──────────────────────────────
slide.getImageAsBase64()   ──PNG──▶    https://127.0.0.1:8766
  （PowerPointApi 1.8）                   ├─ 转 JPG（透明底铺白，质量 92）
                                          ├─ 按相机规则接续编号
                                          └─ 写进 DCIM\100MEDIA，fsync 落盘
```

- **为什么不直接写文件**：Office 加载项跑在沙箱里，碰不到磁盘；所以走本地服务，页面和 API 同一个 https 源，不触发混合内容限制。
- **为什么自己不解析 pptx**：`getImageAsBase64()` 是 PowerPoint 自己渲染的，字体、动画初始状态、SmartArt 全都对；第三方渲染器做不到这一点。
- **老版本 Office 的退路**：没有 PowerPointApi 1.8（Office 2016/2019 早期版本）时，面板会给提示；用 **「PPT 导入」→ 选择 pptx** 或命令行 `ccr import-ppt`，由桌面程序调用本机 PowerPoint 导出（失败再退到 LibreOffice）。

安装细节、证书、端口、侧载没生效怎么查，见 [`docs/addin.md`](docs/addin.md)。

## 界面

<table>
<tr>
<td width="50%"><img src="docs/images/home.png" alt="主页"><br><sub>主页：两件事一目了然，下面是相机状态</sub></td>
<td width="50%"><img src="docs/images/files.png" alt="文件列表"><br><sub>文件列表：自然排序 + 实时预览新名字</sub></td>
</tr>
<tr>
<td><img src="docs/images/rules.png" alt="命名规则"><br><sub>命名规则：前缀、起止号、补零、扩展名</sub></td>
<td><img src="docs/images/output-camera.png" alt="输出设置"><br><sub>输出：识别相机后自动接续编号</sub></td>
</tr>
<tr>
<td><img src="docs/images/replace.png" alt="批量替换"><br><sub>批量替换：旧名保留，内容换新</sub></td>
<td><img src="docs/images/ppt.png" alt="PPT 导入"><br><sub>PPT 导入：服务状态、装插件、单独导一个文件</sub></td>
</tr>
</table>

## 快速开始

### 直接下载

到 [Releases](https://github.com/yelina123/camera-renamer/releases/latest) 下 `camera-renamer-windows-x64.zip`，解压后双击 `camera-renamer.exe`。不需要装任何东西，整个目录可以随便挪。

### 从源码构建

```bash
git clone https://github.com/yelina123/camera-renamer
cd camera-renamer
cargo build --release
# 产物：target/release/camera-renamer.exe（界面）、ccr.exe（命令行）
```

需要 Rust 1.82 或更高。Windows 上不需要额外依赖；Linux 构建 GUI 需要 `libx11`、`libgl`。

### 命令行

`ccr.exe` 和界面共用同一份逻辑，适合脚本和批处理：

```bash
ccr scan                                   # 列出识别到的相机与下一张编号
ccr import "D:\照片\婚礼" --yes             # 一键导入（等同拖拽启动）
ccr rename "D:\照片" --prefix DSC_ --start 129 --digits 4 --out "E:\DCIM\100MEDIA"
ccr rename "D:\照片" --prefix 100_ --start 1 --digits 4 --camera
ccr import-ppt 汇报.pptx --width 1920       # pptx → JPG → 接续编号写卡
ccr import-ppt 汇报.pptx --out "D:\导出"    # 只想导成图片
ccr serve --https 8766 --http 8765          # 只跑本地服务（给插件用）
ccr addin manifest                          # 导出插件清单，手动侧载
```

## 细节说明

### 相机目录规则

程序按这套约定找卡，兼容绝大多数卡片机和微单：

```text
E:\DCIM\100MEDIA\100_0128.jpeg
│    │    │      │   └── 扩展名（沿用相机已有的）
│    │    │      └────── 编号（自动接续）
│    │    └───────────── 前缀（100_ / DSC_ / _MG_ …）
│    └────────────────── 目录名（3 位数字 + 字母：100MEDIA / 100CANON / 100MSDCF / 100APPLE）
└──────────────────────── 盘符
```

一张卡上有多个 `DCIM` 子目录时，取「最近改动 + 文件最多」的那个。

### 支持的格式

`jpg` `jpeg` `jpe` `png` `heic` `heif` `tif` `tiff` `bmp` `gif` `webp`
`cr2` `cr3` `nef` `arw` `dng` `raf` `orf` `rw2` `pef` `srw`

拖拽启动时只收图片，其它文件跳过并在提示里标明数量。
PPT 导入只写 JPEG —— 卡里如果是 `100_0128.CR2` 这种命名，会自动改用 `.jpg`，不会出现「扩展名是 raw、内容是 JPEG」的假文件。

### 目标重名怎么办

| 策略 | 行为 |
| :-- | :-- |
| 跳过（默认） | 已存在的目标文件不动，只写缺失的 |
| 覆盖 | 直接替换目标文件 |
| 中止并报错 | 一发现重名就停下，一个都不写 |

### 窗口与设置

设置存在 `~/.camera_renamer_settings.json`（Windows 是 `%USERPROFILE%`），字段与 v1.x 完全一致，老用户升级后前缀、目录、备份开关都还在。删掉它就等于恢复默认。

## 项目结构

```text
camera-renamer/
├── crates/
│   ├── core/       # 纯逻辑：自然排序、相机识别、命名规则、导入/替换、设置
│   ├── ppt/        # pptx → 图片（PowerPoint COM / LibreOffice 兜底）
│   ├── service/    # 本地服务：插件页面 + 导入 API（https 8766 / http 8765）
│   └── app/        # 界面（egui）+ 命令行（ccr）
├── addin/          # PowerPoint 加载项：manifest、任务窗格（HTML/CSS/JS）、图标
├── assets/fonts/    # 内嵌 OPPO Sans
├── docs/images/    # README 用图
└── legacy/         # v1.6 的 Python 实现，留作对照
```

分层的好处很直接：`camera-renamer.exe`、`ccr.exe`、PPT 插件服务调的是**同一份** `ccr-core`，所以三条入口生成的编号、冲突处理、排序结果一模一样，不会出现「界面能导、命令行导错」这种事。

## 测试

```bash
cargo test            # 全部：自然排序、相机识别、导入/覆盖/中止、原地改名的两阶段、替换与备份、设置兼容、图片转码
cargo test -p ccr-core
```

相机识别相关的测试会用环境变量 `CAMERA_TEST_ROOT` 指向一个临时目录来模拟一张卡，不需要真插卡：

```bash
CAMERA_TEST_ROOT=/tmp/fakecam cargo run --bin ccr -- scan
```

## 常见问题

<details>
<summary><b>插了卡还是提示「未检测到相机」？</b></summary>

先确认卡里已有 `DCIM` 目录，且子目录名是「3 位数字 + 字母」（`100MEDIA`、`100CANON`…）。相机第一次插电脑、或者卡是空的，可能还没有这个结构 —— 先用相机拍两张，或用相机格式化一次。
</details>

<details>
<summary><b>会不会把相机里原有的照片弄乱？</b></summary>

不会。程序只往卡里**新增**文件，不改也不删已有照片；默认遇到同名文件直接跳过。源文件同样是复制，不移动。
</details>

<details>
<summary><b>编号超过位数了怎么办？</b></summary>

确认框和面板都会提前警告。相机一般只认固定位数（`100_9999` 之后会绕回或拒绝），建议换一个 `10x` 目录，或调整前缀。
</details>

<details>
<summary><b>PowerPoint 里没看到「相机照片工具」按钮？</b></summary>

顺序检查：① 程序是否在运行（面板提示「本地服务没有响应」就是没开）；② 是否**完全退出**过 PowerPoint（托盘里也要退）；③ 文件 → 选项 → 信任中心 → 信任中心设置 → 受信任的加载项目录，确认 `%LOCALAPPDATA%\Microsoft\Office\16.0\Wef` 已信任。详见 [docs/addin.md](docs/addin.md)。
</details>

<details>
<summary><b>面板说「本地服务没有响应」？</b></summary>

`camera-renamer.exe` 没开，或者 8766 端口被别的程序占了。程序里「PPT 导入」页能看到端口和错误原因，也可以在设置里换端口后重启服务、重装一次插件清单。
</details>

<details>
<summary><b>支持 macOS / Linux 吗？</b></summary>

界面和逻辑是跨平台的，Linux 上也能跑（`cargo run`）。但盘符枚举只对 Windows 做了适配，mac/Linux 走 `/Volumes`、`/media`；PowerPoint 插件只有 Windows 桌面版支持。暂不承诺。
</details>

## 更新日志

- **v2.0** —— 用 Rust 重写（egui 界面 + 4 个 crate 分层）；新增 PowerPoint 插件（开始选项卡「导入到相机」）与 `ccr import-ppt`；单文件 exe；键盘 1–7 切页
- **v1.6** —— 文件夹拖到图标即可一键「排序 → 改名 → 导入相机」；新增 `test_quick.py`
- **v1.5** —— 名称自然排序修复；相机识别 + 直接导入；每页滚动区、固定底栏、最小窗口 640×420
- **v1.4** —— 去掉独立分隔符，改为写入前缀；新增「从示例文件识别」
- **v1.3** —— 设置持久化到用户目录
- **v1.2** —— 新增「批量替换内容」页
- **v1.1** —— 输出模式、冲突策略、原地重命名两阶段改名
- **v1.0** —— 文件列表、命名规则、复制到新目录

## 致谢

- 界面基于 [egui](https://github.com/emilk/egui) / [eframe](https://github.com/emilk/egui/tree/master/crates/eframe)
- 本地服务基于 [tiny_http](https://github.com/tiny-http/tiny-http) + [rustls](https://github.com/rustls/rustls)
- 图片转码基于 [image](https://github.com/image-rs/image)
- 字体为 [OPPO Sans 4.0](https://open.oppomobile.com/)，免费商用，版权归 OPPO 广东移动通信有限公司所有
- v1.x 的界面思路来自 [PySide6-Fluent-Widgets](https://github.com/zhiyiYo/PyQt-Fluent-Widgets)

## 许可

[MIT](LICENSE) © yelina123
